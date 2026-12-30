//! Sonde MCP d'un serveur stdio.

use super::*;

/// Lit au plus `MAX_PROBE_READ` octets jusqu'à `\n` sans jamais allouer une
/// ligne géante en mémoire AVANT troncature (audit 2026-10-25 — `read_until`
/// nu lisait les 300 Mo en RAM avant de rendre la main).
pub(super) fn read_bounded_line<R: std::io::BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<usize> {
    read_bounded_line_max(reader, buf, MAX_PROBE_READ)
}

/// Plafond d'une ligne JSON-RPC sur le stdout d'un serveur MCP stdio. Un
/// `tools/list` riche tient sur UNE ligne et dépasse couramment 2 Mo
/// (rea-agents : 229 outils = 3,5 Mo) : au-delà du plafond la réponse était
/// tronquée, le JSON illisible, et le serveur passait `UP` avec 0 outil.
pub(super) const MAX_STDIO_LINE: usize = 32 * 1024 * 1024;

/// Comme `read_bounded_line`, avec un plafond explicite. Si la ligne dépasse
/// `max`, le reste est consommé jusqu'au `\n` (sans être conservé) pour que la
/// ligne suivante reparte au bon endroit — sinon la queue tronquée devenait
/// une « ligne » parasite.
pub(super) fn read_bounded_line_max<R: std::io::BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> std::io::Result<usize> {
    buf.clear();
    let mut n = reader
        .by_ref()
        .take((max as u64) + 1)
        .read_until(b'\n', buf)?;
    if buf.len() > max {
        buf.truncate(max);
        if buf.last() != Some(&b'\n') {
            // vide le reste de la ligne par blocs bornés
            let mut sink = Vec::with_capacity(64 * 1024);
            loop {
                sink.clear();
                let k = reader
                    .by_ref()
                    .take(64 * 1024)
                    .read_until(b'\n', &mut sink)?;
                n += k;
                if k == 0 || sink.last() == Some(&b'\n') {
                    break;
                }
            }
        }
    }
    Ok(n)
}

/// Lignes stderr conservées par process stdio (diagnostic de démarrage).
pub(super) const STDERR_TAIL_LINES: usize = 16;
/// Longueur max du résumé stderr ajouté à un message d'erreur.
pub(super) const STDERR_SUMMARY_MAX: usize = 300;

/// Résumé lisible des dernières lignes stderr : ignore le bruit npm
/// (« npm warn … ») et garde les 2 dernières lignes utiles, tronquées.
pub(super) fn stderr_summary(tail: &std::collections::VecDeque<String>) -> String {
    let utiles: Vec<&str> = tail
        .iter()
        .map(|l| l.as_str())
        .filter(|l| {
            let b = l.to_ascii_lowercase();
            !(b.starts_with("npm warn") || b.starts_with("npm notice"))
        })
        .collect();
    // Crash Node/Python : la ligne « …Error: … » ou « …Exception: … » est la
    // seule parlante (la pile et « Node.js vXX » qui suivent n'apprennent rien).
    let s = match utiles
        .iter()
        .rev()
        .find(|l| l.contains("Error:") || l.contains("Exception:"))
    {
        Some(l) => l.to_string(),
        None => utiles[utiles.len().saturating_sub(2)..].join(" | "),
    };
    if s.chars().count() > STDERR_SUMMARY_MAX {
        let mut t: String = s.chars().take(STDERR_SUMMARY_MAX).collect();
        t.push('…');
        t
    } else {
        s
    }
}

/// Probe/handshake MCP stdio (JSON délimité par nouvelles lignes sur stdin/stdout).
/// keep_alive=true → ne tue pas le process, renvoie un StdioHandle.
/// Interpole `${VAR}` dans les arguments d'un serveur stdio à partir de ses
/// variables d'environnement configurées (ex. `at-browseract` qui passe
/// `Authorization: Bearer ${BROWSERACT_API_KEY}`) — jamais journalisé `[B-03]`.
pub(super) fn interpolate_env_args(args: &[String], env: &[(String, String)]) -> Vec<String> {
    if env.is_empty() {
        return args.to_vec();
    }
    args.iter()
        .map(|arg| {
            if !arg.contains("${") {
                return arg.clone();
            }
            // Une seule passe : une valeur qui contient `${AUTRE}` reste du texte.
            let mut out = String::with_capacity(arg.len());
            let mut reste = arg.as_str();
            while let Some(debut) = reste.find("${") {
                out.push_str(&reste[..debut]);
                reste = &reste[debut..];
                let connue = reste.find('}').and_then(|fin| {
                    let (_, v) = env.iter().find(|(k, _)| *k == reste[2..fin])?;
                    Some((fin, v))
                });
                let avance = match connue {
                    Some((fin, v)) => {
                        out.push_str(v);
                        fin + 1
                    }
                    None => {
                        out.push_str("${");
                        2
                    }
                };
                reste = &reste[avance..];
            }
            out.push_str(reste);
            out
        })
        .collect()
}

pub fn probe_stdio(
    program: &str,
    args: &[String],
    workdir: Option<&str>,
    timeout_ms: u64,
    keep_alive: bool,
    env: &[(String, String)],
) -> Result<(McpProbe, Option<StdioHandle>), String> {
    let t0 = Instant::now();
    let expanded_args = interpolate_env_args(args, env);
    let (launch_program, launch_args) = resolve_stdio_command(program, &expanded_args);
    let mut cmd = Command::new(&launch_program);
    cmd.args(&launch_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Hygiène par défaut sur les sous-processus stdio (UTF-8 Python sous Windows,
    // stdout Python non bufferisé, suppression du bruit couleur/notifier npm) —
    // chaque variable explicitement fournie par l'utilisateur reste prioritaire.
    for (k, v) in [
        ("PYTHONUTF8", "1"),
        ("PYTHONUNBUFFERED", "1"),
        ("NO_COLOR", "1"),
        ("NPM_CONFIG_UPDATE_NOTIFIER", "false"),
        ("NPM_CONFIG_FUND", "false"),
        ("NPM_CONFIG_AUDIT", "false"),
        ("npm_config_yes", "true"),
    ] {
        if !env.iter().any(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
            cmd.env(k, v);
        }
    }
    // env additionnel du transport stdio (import mcpServers, lot 3) : les
    // valeurs ne vivent que dans le process enfant — jamais journalisées.
    cmd.envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    if let Some(wd) = workdir {
        cmd.current_dir(wd);
    }
    let mut child = cmd.spawn().map_err(|e| spawn_error_msg(program, &e))?;
    let pid = child.id();
    // Dès le lancement : un moteur tué pendant le handshake ne laisse pas d'orphelin.
    #[cfg(windows)]
    assign_child_to_job(pid);
    let mut stdin = child.stdin.take().ok_or("stdin indisponible")?;
    let stdout = child.stdout.take().ok_or("stdout indisponible")?;
    // stderr : vidé en continu (sinon un enfant bavard bloquerait sur un pipe
    // plein) et seules les dernières lignes sont gardées, bornées, pour
    // expliquer un échec de démarrage (« Credentials not found… ») au lieu
    // d'un faux « timeout ».
    let stderr_tail = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<
        String,
    >::new()));
    if let Some(se) = child.stderr.take() {
        let tail = stderr_tail.clone();
        std::thread::spawn(move || {
            let mut reader = std::io::BufReader::new(se);
            let mut buf: Vec<u8> = Vec::new();
            while let Ok(n) = read_bounded_line(&mut reader, &mut buf) {
                if n == 0 {
                    break;
                }
                let l = String::from_utf8_lossy(&buf).trim().to_string();
                if l.is_empty() {
                    continue;
                }
                if let Ok(mut t) = tail.lock() {
                    if t.len() >= STDERR_TAIL_LINES {
                        t.pop_front();
                    }
                    t.push_back(l);
                }
            }
        });
    }

    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let trunc_tail = stderr_tail.clone();
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(stdout);
        // ROBUSTESSE (audit 2026-10-25) : `BufRead::lines()` et `read_until` nu
        // allouent la ligne ENTIÈRE en mémoire, sans plafond — un serveur stdio
        // qui écrit 300 Mo sur une seule ligne (sans \n) ferait exploser la RAM
        // du moteur. `read_bounded_line_max` borne la lecture via `Read::take`
        // AVANT allocation (plafond MAX_STDIO_LINE, assez large pour un
        // `tools/list` de plusieurs centaines d'outils).
        let mut buf: Vec<u8> = Vec::new();
        loop {
            match read_bounded_line_max(&mut reader, &mut buf, MAX_STDIO_LINE) {
                Ok(0) => break, // EOF
                Ok(n) => {
                    if n > MAX_STDIO_LINE {
                        // jamais silencieux : la cause apparaît dans le diagnostic
                        if let Ok(mut t) = trunc_tail.lock() {
                            if t.len() >= STDERR_TAIL_LINES {
                                t.pop_front();
                            }
                            t.push_back(format!(
                                "Error: réponse JSON-RPC de {} octets > plafond {} Mo, ignorée",
                                n,
                                MAX_STDIO_LINE / (1024 * 1024)
                            ));
                        }
                        continue;
                    }
                    let l = String::from_utf8_lossy(&buf).to_string();
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let init = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05", "capabilities": {},
            "clientInfo": {"name": "mcp-control", "version": env!("CARGO_PKG_VERSION")}
        }
    });
    if let Err(e) = writeln!(stdin, "{}", init) {
        kill_tree(pid);
        let _ = child.wait();
        return Err(format!("write init: {}", e));
    }
    let _ = stdin.flush();

    let mut deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut got_init = false;
    let mut tools_req_id: u64 = 2;
    const MAX_TOOLS_PAGES: u64 = 10;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut protocol: Option<String> = None;
    let mut tools: Vec<ToolInfo> = Vec::new();
    let mut init_err: Option<String> = None;
    // stdout fermé avant la réponse : le process s'est arrêté (pas un timeout)
    let mut stdout_closed = false;

    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let wait = deadline - now;
        match rx.recv_timeout(wait) {
            Ok(line) => {
                let t = line.trim().trim_start_matches('\u{feff}');
                if !t.starts_with('{') {
                    continue;
                } // logs/bruits
                let v: Value = match serde_json::from_str(t) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if v.get("method").is_some() {
                    continue;
                }
                if rpc_id_matches(v.get("id"), 1) && !got_init {
                    if let Some(err) = v.get("error") {
                        init_err = Some(format!("initialize rejeté: {}", err));
                        break;
                    }
                    let res = v.get("result").cloned().unwrap_or(Value::Null);
                    if let Some(si) = res.get("serverInfo") {
                        name = si.get("name").and_then(|x| x.as_str()).map(String::from);
                        version = si.get("version").and_then(|x| x.as_str()).map(String::from);
                    }
                    protocol = res
                        .get("protocolVersion")
                        .and_then(|x| x.as_str())
                        .map(String::from);
                    got_init = true;
                    // Fenêtre dédiée à `tools/list` pour qu'une installation à froid lente
                    // sur `initialize` ne prive pas l'inventaire des outils de budget.
                    deadline = Instant::now() + Duration::from_millis(20_000);
                    let _ = writeln!(
                        stdin,
                        "{}",
                        json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
                    );
                    let _ = writeln!(
                        stdin,
                        "{}",
                        json!({"jsonrpc": "2.0", "id": tools_req_id, "method": "tools/list", "params": {}})
                    );
                    let _ = stdin.flush();
                } else if got_init && rpc_id_matches(v.get("id"), tools_req_id) {
                    let mut next_cursor: Option<String> = None;
                    if let Some(res) = v.get("result") {
                        if let Some(arr) = res.get("tools").and_then(|x| x.as_array()) {
                            for t in arr {
                                tools.push(parse_tool_info(t));
                            }
                        }
                        next_cursor = res
                            .get("nextCursor")
                            .and_then(|x| x.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                    }
                    if let Some(cursor) = next_cursor {
                        if tools_req_id < 2 + MAX_TOOLS_PAGES - 1 {
                            tools_req_id += 1;
                            deadline = Instant::now() + Duration::from_millis(15_000);
                            let _ = writeln!(
                                stdin,
                                "{}",
                                json!({
                                    "jsonrpc": "2.0",
                                    "id": tools_req_id,
                                    "method": "tools/list",
                                    "params": { "cursor": cursor }
                                })
                            );
                            let _ = stdin.flush();
                            continue;
                        }
                    }
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                stdout_closed = true;
                break;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
        }
    }

    let latency = t0.elapsed().as_millis() as u64;
    // stdout fermé après `initialize` : le process est mort pendant
    // `tools/list`, ce n'est pas un serveur UP à zéro outil.
    if init_err.is_some() || !got_init || stdout_closed {
        // code de sortie si le process est déjà mort (laisser au lecteur
        // stderr quelques ms pour vider les dernières lignes)
        let mut exit = None;
        if stdout_closed {
            let fin = Instant::now() + Duration::from_millis(500);
            while Instant::now() < fin {
                if let Ok(Some(st)) = child.try_wait() {
                    exit = Some(st);
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if exit.is_none() {
            kill_tree(pid);
            let _ = child.wait();
        }
        let detail = stderr_tail
            .lock()
            .map(|t| stderr_summary(&t))
            .unwrap_or_default();
        let msg = init_err.unwrap_or_else(|| {
            let base = if got_init {
                format!("{} s'est arrêté avant de répondre à tools/list", program)
            } else if stdout_closed {
                match exit.and_then(|st| st.code()) {
                    Some(c) => format!(
                        "{} s'est arrêté (code {}) avant de répondre à initialize",
                        program, c
                    ),
                    None => format!("{} s'est arrêté avant de répondre à initialize", program),
                }
            } else {
                format!(
                    "timeout {}: pas de réponse initialize en {} ms",
                    program, timeout_ms
                )
            };
            if detail.is_empty() {
                base
            } else {
                format!("{} — {}", base, detail)
            }
        });
        return Err(msg);
    }
    // Framework d'un serveur stdio : nom annoncé ou paquet lancé (npx/uvx).
    let lang = detect_lang_stdio(program, args);
    let args_join = args.join(" ").to_ascii_lowercase();
    let fw = crate::frameworks::detect(
        name.as_deref(),
        protocol.as_deref(),
        false,
        false,
        false,
        lang.as_deref(),
    )
    .or_else(|| crate::frameworks::detect_by_name(&args_join));
    let framework = fw.map(|f| f.id.to_string());
    let lang = lang.or_else(|| fw.map(|f| f.lang.to_string()));
    let (in_container, container_name) = detect_container_cmd(program, args);
    if keep_alive {
        Ok((
            McpProbe {
                mcp_up: true,
                port_open: true,
                locked: false,
                pid: Some(pid),
                host: None,
                name,
                version,
                protocol,
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang,
                framework,
                in_container,
                container_name,
                tools,
                metadata_reused: false,
                latency_ms: latency,
                error: None,
            },
            Some(handle_de_child(
                child,
                Some(StdioRpc {
                    stdin: Box::new(stdin),
                    rx,
                    next_id: 100,
                }),
            )),
        ))
    } else {
        kill_tree(pid);
        let _ = child.wait();
        Ok((
            McpProbe {
                mcp_up: true,
                port_open: true,
                locked: false,
                pid: Some(pid),
                host: None,
                name,
                version,
                protocol,
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang,
                framework,
                in_container,
                container_name,
                tools,
                metadata_reused: false,
                latency_ms: latency,
                error: None,
            },
            None,
        ))
    }
}
