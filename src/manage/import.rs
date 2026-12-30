// Import « collez n'importe quoi » : parsing des configs mcpServers/mcp_servers (porté de mcp-doc.ts).
// (split v0.7.20 : manage.rs reste la racine — API stable via réexport)
use super::*;

pub fn parse_servers_doc(raw: &str) -> Result<Vec<(String, Value)>, String> {
    let parsed: Value = serde_json::from_str(raw).map_err(|e| format!("JSON invalide: {}", e))?;
    let obj = parsed.as_object().ok_or("attendu un objet JSON")?;
    let map = obj
        .get("mcpServers")
        .or_else(|| obj.get("mcp_servers"))
        .and_then(|w| w.as_object())
        .unwrap_or(obj); // map brute
    Ok(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

pub(super) fn entry_to_server(id: String, name: &str, entry: &Value) -> Option<Server> {
    let command = entry.get("command").and_then(|x| x.as_str());
    let url = entry.get("url").and_then(|x| x.as_str());
    let args: Vec<String> = entry
        .get("args")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|i| i.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    // env du bloc mcpServers (`"env": {"CLÉ": "valeur"}`) : atteint le process
    // lancé via StartCmd.env → spawn_process/probe_stdio (lot 3, audit 03
    // constat 5 — la clé d'API ne doit plus être jetée à l'import).
    let env: Vec<(String, String)> = env_from_json(entry);
    if let Some(cmd) = command {
        let workdir = entry.get("cwd").and_then(|x| x.as_str()).map(String::from);
        return Some(Server {
            start_cmd: Some(StartCmd {
                program: cmd.to_string(),
                args: args.clone(),
                workdir: workdir.clone(),
                env: env.clone(),
            }),
            id,
            label: name.to_string(),
            transport: Transport::Stdio {
                program: cmd.to_string(),
                args,
                workdir,
                env,
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Down,
            pid: None,
            bound_host: None,
            server_name: None,
            version: None,
            protocol: None,
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            via_ssh: false,
            tools: vec![],
            latency_ms: None,
            last_seen_ts: None,
            last_error: None,
            auto_restart: true,
            favorite: false,
            tools_disabled: vec![],
        });
    }
    if let Some(u) = url {
        let (host, port, path, tls) = parse_url_parts(u)?;
        let headers = headers_from_json(entry);
        return Some(Server {
            start_cmd: None,
            id,
            label: name.to_string(),
            transport: Transport::Http {
                host: Some(host),
                port,
                path,
                tls,
                headers,
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Down,
            pid: None,
            bound_host: None,
            server_name: None,
            version: None,
            protocol: None,
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            via_ssh: false,
            tools: vec![],
            latency_ms: None,
            last_seen_ts: None,
            last_error: None,
            auto_restart: true,
            favorite: false,
            tools_disabled: vec![],
        });
    }
    None
}

pub(super) fn parse_url_parts(u: &str) -> Option<(String, u16, String, bool)> {
    let u = u.trim();
    let (rest, default_port, tls) = if let Some(r) = u.strip_prefix("http://") {
        (r, 80u16, false)
    } else {
        let r = u.strip_prefix("https://")?;
        if !crate::auth::net::tls_compiled() {
            return None;
        }
        (r, 443u16, true)
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/mcp".to_string()),
    };
    let (host, port) = if let Some(after_open) = hostport.strip_prefix('[') {
        let (h, after_close) = after_open.split_once(']')?;
        if h.is_empty() {
            return None;
        }
        let port = if let Some(p_str) = after_close.strip_prefix(':') {
            p_str.parse::<u16>().ok()?
        } else if after_close.is_empty() {
            default_port
        } else {
            return None;
        };
        (h.to_string(), port)
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                (h.to_string(), p.parse().ok()?)
            }
            _ => (hostport.to_string(), default_port),
        }
    };
    if host.is_empty() || port == 0 {
        return None;
    }
    Some((host, port, path, tls))
}

fn sanitize_import_id(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "serveur".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Porté de mcp-import.ts : collez n'importe quoi — snippet mcp.json, commande
/// npx/uvx/docker, ligne `claude mcp add`, ou simple URL → serveurs ajoutés.
pub fn import_mcp_text(state: &Arc<AppState>, raw: &str) -> Value {
    let text = raw.trim();
    if text.is_empty() {
        return json!({"ok": false, "error": "texte vide"});
    }

    // 1. JSON (mcp.json)
    if text.starts_with('{') {
        match parse_servers_doc(text) {
            Ok(entries) if !entries.is_empty() => {
                let mut added_ids: Vec<String> = Vec::new();
                let mut skipped: Vec<Value> = Vec::new();
                for (name, entry) in entries {
                    let id = format!("store-{}", sanitize_import_id(&name));
                    let mut servers = lockv(&state.servers);
                    if servers.iter().any(|s| s.id == id) {
                        continue;
                    }
                    if let Some(srv) = entry_to_server(id.clone(), &name, &entry) {
                        let label = srv.label.clone();
                        servers.push(srv);
                        drop(servers);
                        add_log(
                            state,
                            "info",
                            &format!("[boutique] import JSON : {}", label),
                        );
                        added_ids.push(id);
                    } else {
                        let est_https = entry
                            .get("url")
                            .and_then(|u| u.as_str())
                            .map(|u| u.trim().starts_with("https://"))
                            .unwrap_or(false);
                        let motif = if est_https && !crate::auth::net::tls_compiled() {
                            "TLS non supporté : binaire compilé sans la feature tls".to_string()
                        } else if est_https {
                            "URL https:// invalide (hôte ou port manquant)".to_string()
                        } else {
                            "entrée non reconnue (ni commande stdio, ni URL http:// ou https://)"
                                .to_string()
                        };
                        add_log(
                            state,
                            "warn",
                            &format!("[boutique] import JSON : {} écarté ({})", name, motif),
                        );
                        skipped.push(json!({"name": name, "reason": motif}));
                        drop(servers);
                    }
                }
                let added = added_ids.len();
                if added > 0 {
                    save_config(state);
                    #[cfg(not(test))]
                    cycle_via_pool(state, &added_ids);
                }
                return json!({"ok": true, "added": added, "source": "json", "skipped": skipped});
            }
            Ok(_) => { /* json vide → continuer sur les autres pistes */ }
            Err(e) => return json!({"ok": false, "error": e}),
        }
    }

    // 2. `claude mcp add [--transport ...] [--scope ...] [-e K=V] <name> [--] <cmd|url> [args...]`
    let toks = split_command_line(text);
    if let Some((name, entry)) = parse_claude_mcp_add(&toks) {
        return push_imported(state, sanitize_import_id(&name), &entry);
    }

    // 3. URL directe → serveur HTTP / HTTPS
    if text.starts_with("https://") && !crate::auth::net::tls_compiled() {
        return json!({"ok": false, "error": "TLS non supporté : binaire compilé sans la feature tls"});
    }
    if text.starts_with("http://") || text.starts_with("https://") {
        if let Some((host, port, path, tls)) = parse_url_parts(text) {
            let raw_name =
                if crate::is_loopback_bind(&host) || host.eq_ignore_ascii_case("localhost") {
                    if port == 27124 && path.starts_with("/mcp") {
                        "obsidian".to_string()
                    } else {
                        "local".to_string()
                    }
                } else {
                    name_from_url(&host)
                };
            let name = sanitize_import_id(&raw_name);
            let base_id = format!("store-{}", name);
            let mut servers = lockv(&state.servers);
            let already_same_endpoint = servers.iter().any(|s| {
                matches!(
                    &s.transport,
                    Transport::Http { host: Some(h), port: p, path: pa, tls: t, .. }
                    if h == &host && *p == port && pa == &path && *t == tls
                )
            });
            let id = if servers.iter().any(|s| s.id == base_id) {
                format!("store-{}-{}", name, port)
            } else {
                base_id
            };
            if !already_same_endpoint && !servers.iter().any(|s| s.id == id) {
                servers.push(Server {
                    start_cmd: None,
                    id: id.clone(),
                    label: name.clone(),
                    transport: Transport::Http {
                        host: Some(host),
                        port,
                        path,
                        tls,
                        headers: Vec::new(),
                    },
                    origin: Origin::Manual,
                    enabled: true,
                    state: SState::Down,
                    pid: None,
                    bound_host: None,
                    server_name: None,
                    version: None,
                    protocol: None,
                    sse: false,
                    sse_endpoint: false,
                    ws: false,
                    lang: None,
                    framework: None,
                    in_container: false,
                    container_name: None,
                    via_ssh: false,
                    tools: vec![],
                    latency_ms: None,
                    last_seen_ts: None,
                    last_error: None,
                    auto_restart: true,
                    favorite: false,
                    tools_disabled: vec![],
                });
                drop(servers);
                save_config(state);
                #[cfg(not(test))]
                cycle_via_pool(state, std::slice::from_ref(&id));
                add_log(state, "info", &format!("[boutique] import URL : {}", name));
                return json!({"ok": true, "added": 1, "id": id, "source": "url"});
            }
            return json!({"ok": true, "added": 0, "source": "url", "note": "déjà présent"});
        }
    }

    // 4. Commande npx/uvx/docker → serveur stdio
    if let Some(first) = toks.first() {
        if ["npx", "uvx", "uv", "docker", "node", "python", "python3"].contains(&first.as_str()) {
            // premier token qui n'est pas une option (-y, --yes…) = le package
            let spec = toks
                .iter()
                .skip(1)
                .find(|t| !t.starts_with('-'))
                .map_or("", String::as_str);
            let name = if spec.is_empty() {
                "serveur-importe".to_string()
            } else {
                cleanup_name(spec)
            };
            let name = format!("{}-{}", name, now_compact());
            return push_imported(state, name, &json!({"command": first, "args": &toks[1..]}));
        }
    }

    json!({"ok": false, "error": "rien de reconnu : collez un mcp.json, une commande npx/uvx, une URL, ou `claude mcp add ...`"})
}

/// Découpe une ligne de commande collée : guillemets simples ou doubles, `\"`
/// littéral, fin de ligne `\` des exemples de documentation. Une barre oblique
/// inverse isolée reste telle quelle (chemins Windows). Même règle que
/// `splitArgs` dans l'interface.
pub(super) fn split_command_line(line: &str) -> Vec<String> {
    let line = line.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut open = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'"') && quote != Some('\'') {
            chars.next();
            cur.push('"');
            open = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            open = true;
        } else if c.is_whitespace() {
            if open {
                out.push(std::mem::take(&mut cur));
            }
            open = false;
        } else {
            cur.push(c);
            open = true;
        }
    }
    if open {
        out.push(cur);
    }
    out
}

/// `claude mcp add …` → nom et entrée au format `mcpServers`. `None` si la ligne
/// n'est pas de cette forme ou s'il manque le nom ou la cible.
fn parse_claude_mcp_add(toks: &[String]) -> Option<(String, Value)> {
    if toks.len() < 3 || toks[0] != "claude" || toks[1] != "mcp" || toks[2] != "add" {
        return None;
    }
    let mut positional: Vec<String> = Vec::new();
    let mut env = serde_json::Map::new();
    let mut headers = serde_json::Map::new();
    let mut http = false;
    let mut it = toks[3..].iter().peekable();
    while let Some(tok) = it.next() {
        if tok == "--" {
            positional.extend(it.cloned());
            break;
        }
        // `--option=valeur` vaut `--option valeur`
        let (flag, inline) = match tok.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (tok.as_str(), None),
        };
        match flag {
            "-e" | "--env" => {
                let mut next = inline.or_else(|| it.next().cloned());
                // l'option accepte plusieurs CLÉ=valeur à la suite
                while let Some((k, v)) = next.as_deref().and_then(|kv| kv.split_once('=')) {
                    env.insert(k.to_string(), json!(v));
                    next = it
                        .next_if(|t| !t.starts_with('-') && t.contains('='))
                        .cloned();
                    if next.is_none() {
                        break;
                    }
                }
            }
            "-H" | "--header" => {
                if let Some(h) = inline.or_else(|| it.next().cloned()) {
                    if let Some((k, v)) = h.split_once(':') {
                        headers.insert(k.trim().to_string(), json!(v.trim()));
                    }
                }
            }
            "-t" | "--transport" => {
                let v = inline.or_else(|| it.next().cloned()).unwrap_or_default();
                http = v != "stdio";
            }
            "-s" | "--scope" => {
                if inline.is_none() {
                    it.next();
                }
            }
            // une option inconnue appartient à la commande dès que celle-ci est connue
            f if f.starts_with('-') && positional.len() < 2 => {}
            _ => positional.push(tok.clone()),
        }
    }
    if positional.len() < 2 {
        return None;
    }
    let name = positional.remove(0);
    let target = positional.remove(0);
    let entry = if http || target.starts_with("http://") || target.starts_with("https://") {
        json!({"url": target, "headers": headers})
    } else {
        json!({"command": target, "args": positional, "env": env})
    };
    Some((name, entry))
}

/// Ajoute une entrée au format `mcpServers` sous `store-<name>`.
pub(super) fn push_imported(state: &Arc<AppState>, name: String, entry: &Value) -> Value {
    let id = format!("store-{}", name);
    let Some(server) = entry_to_server(id.clone(), &name, entry) else {
        return json!({"ok": false, "error": "URL invalide, ou https:// sans la prise en charge TLS"});
    };
    {
        let mut servers = lockv(&state.servers);
        if servers.iter().any(|s| s.id == id) {
            return json!({"ok": true, "added": 0, "note": "déjà présent"});
        }
        servers.push(server);
    }
    save_config(state);
    add_log(
        state,
        "info",
        &format!("[boutique] import commande : {}", name),
    );
    json!({"ok": true, "added": 1, "source": "commande"})
}

/// Porté de mcp-import.ts nameFromUrl : "mcp.linear.app" → "linear"
/// (dégage api/mcp/www, garde la marque).
pub(super) fn name_from_url(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    let mut it: Vec<&str> = labels.to_vec();
    while it.len() > 1 && ["api", "mcp", "www"].contains(&it[0]) {
        it.remove(0);
    }
    it.first()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "server".to_string())
}
