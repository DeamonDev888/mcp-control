//! Opérations distantes : process d'un port, remplacement de binaire, appels d'outils.

use super::*;

/// Détails d'un processus distant écoutant sur un port TCP donné (inspecté via SSH).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemotePortProcess {
    pub pid: u32,
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

/// Découpe un buffer `/proc/<pid>/cmdline` (séparé par `\0`) en arguments (sans argv[0]).
pub(crate) fn parse_proc_cmdline_args(raw: &[u8]) -> Vec<String> {
    let mut parts = raw
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).to_string());
    let _argv0 = parts.next();
    parts.collect()
}

/// Décode un flux hexadécimal (ex. `od -An -tx1` ou `xxd -p`) en octets bruts.
pub(crate) fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    #[allow(clippy::chunks_exact_to_as_chunks)]
    // `as_chunks` exige une Rust plus récente que le MSRV
    for pair in clean.chunks_exact(2) {
        if let Ok(s) = std::str::from_utf8(pair) {
            if let Ok(b) = u8::from_str_radix(s, 16) {
                out.push(b);
            }
        }
    }
    out
}

/// Inspecte le processus distant qui écoute sur `port` via SSH : PID, chemin de
/// l'exécutable, arguments de lancement et dossier de travail.
pub fn ssh_inspect_port_process(
    target: &SshTarget<'_>,
    os_hint: Option<&str>,
    port: u16,
) -> Result<RemotePortProcess, String> {
    let listeners = ssh_port_listeners(target, os_hint, port);
    let Some((pid, _img)) = listeners.into_iter().next() else {
        return Err(format!(
            "aucun processus en écoute sur le port distant {port}"
        ));
    };
    let is_win = os_hint.is_some_and(|o| normalize_remote_os(o) == "windows");
    if is_win {
        let ps = format!(
            "$p = Get-CimInstance Win32_Process -Filter 'ProcessId={pid}' -ErrorAction Stop; \
             Write-Output ('__EXE__' + $p.ExecutablePath); \
             Write-Output ('__CMD__' + $p.CommandLine)"
        );
        let cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps)?
        );
        let out = ssh_exec_target(target, &cmd, 8)?;
        let exe = out
            .lines()
            .find_map(|l| l.trim().strip_prefix("__EXE__"))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("exécutable introuvable pour le PID distant {pid}"))?
            .to_string();
        let raw_cmd = out
            .lines()
            .find_map(|l| l.trim().strip_prefix("__CMD__"))
            .unwrap_or("")
            .trim();
        let args = if raw_cmd.is_empty() {
            Vec::new()
        } else {
            let trimmed = raw_cmd
                .strip_prefix(&format!("\"{exe}\""))
                .or_else(|| raw_cmd.strip_prefix(&exe))
                .unwrap_or(raw_cmd)
                .trim();
            trimmed.split_whitespace().map(String::from).collect()
        };
        return Ok(RemotePortProcess {
            pid,
            exe,
            args,
            cwd: None,
        });
    }

    let remote_cmd = format!(
        "EXE=$(readlink -f /proc/{pid}/exe 2>/dev/null || true); \
         CWD=$(readlink -f /proc/{pid}/cwd 2>/dev/null || true); \
         HEX=$(od -An -tx1 -v /proc/{pid}/cmdline 2>/dev/null | tr -d ' \\n\\r\\t' || true); \
         printf '__EXE__%s\\n__CWD__%s\\n__CMDHEX__%s\\n' \"$EXE\" \"$CWD\" \"$HEX\""
    );
    let out = ssh_exec_target(target, &remote_cmd, 8)?;
    let raw_exe = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("__EXE__"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            format!(
                "impossible de lire /proc/{pid}/exe sur la machine distante (droits insuffisants ?)"
            )
        })?;
    let exe = raw_exe
        .strip_suffix(" (deleted)")
        .unwrap_or(raw_exe)
        .to_string();
    let cwd = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("__CWD__"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let args = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("__CMDHEX__"))
        .map(|h| parse_proc_cmdline_args(&decode_hex_bytes(h)))
        .unwrap_or_default();
    Ok(RemotePortProcess {
        pid,
        exe,
        args,
        cwd,
    })
}

/// Télécharge un binaire depuis une URL GitHub Releases HTTPS sur la machine distante,
/// vérifie son empreinte SHA-256 (si fournie) et remplace atomiquement `dest_path`
/// en sauvegardant l'ancien fichier vers `<dest_path>.old`.
/// Sous Unix, si le dossier cible (ex. `/usr/local/bin`) n'est pas inscriptible par
/// l'utilisateur SSH, tente `sudo -n` puis se replie vers `$HOME/.local/bin/<nom>`.
/// Renvoie le chemin effectif installé.
pub fn ssh_replace_binary_verified(
    target: &SshTarget<'_>,
    os: &str,
    dest_path: &str,
    url: &str,
    expected_sha256: Option<&str>,
) -> Result<String, String> {
    let dest = dest_path.trim();
    if dest.is_empty() || dest.chars().any(|c| c.is_control()) {
        return Err("chemin binaire distant invalide".to_string());
    }
    if !url.starts_with("https://github.com/")
        || url.len() > 300
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("URL de téléchargement distante hors table blanche".to_string());
    }
    if let Some(sha) = expected_sha256 {
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("empreinte SHA-256 attendue invalide".to_string());
        }
    }
    let os_norm = normalize_remote_os(os);
    let url_low = url.to_ascii_lowercase();
    let is_zip = url_low.ends_with(".zip");
    let is_targz = url_low.ends_with(".tar.gz") || url_low.ends_with(".tgz");
    if os_norm == "windows" {
        let sha_check = match expected_sha256 {
            Some(sha) => format!(
                "$got = (Get-FileHash $dl -Algorithm SHA256).Hash.ToLowerInvariant(); \
                 if ($got -ne {sha_q}) {{ Remove-Item -Force $dl -ErrorAction SilentlyContinue; throw ('SHA-256 invalide : ' + $got) }}; ",
                sha_q = ps_quote(&sha.to_ascii_lowercase())?
            ),
            None => String::new(),
        };
        let extract_block = if is_zip {
            "$ext = $bin + '.ext.' + $PID; \
             Remove-Item -Recurse -Force $ext -ErrorAction SilentlyContinue; \
             Expand-Archive -LiteralPath $dl -DestinationPath $ext -Force; \
             $base = Split-Path -Leaf $bin; \
             $found = Get-ChildItem -Path $ext -Recurse -File | Where-Object { $_.Name -ieq $base } | Select-Object -First 1; \
             if (-not $found) { Remove-Item -Recurse -Force $ext -ErrorAction SilentlyContinue; Remove-Item -Force $dl -ErrorAction SilentlyContinue; throw ('binaire introuvable dans archive : ' + $base) }; \
             Move-Item -Force $found.FullName $tmp; \
             Remove-Item -Recurse -Force $ext -ErrorAction SilentlyContinue; \
             Remove-Item -Force $dl -ErrorAction SilentlyContinue; "
        } else {
            ""
        };
        let dl_init = if is_zip {
            "$dl = $bin + '.tmp.' + $PID + '.zip'; "
        } else {
            "$dl = $tmp; "
        };
        let ps_script = format!(
            "$ErrorActionPreference = 'Stop'; \
             $bin = {dest_q}; \
             $tmp = $bin + '.tmp.' + $PID; \
             {dl_init}\
             Invoke-WebRequest -UseBasicParsing -TimeoutSec 120 -Uri {url_q} -OutFile $dl; \
             {sha_check}\
             {extract_block}\
             if (Test-Path $bin) {{ $old = $bin + '.old'; Remove-Item -Force $old -ErrorAction SilentlyContinue; Move-Item -Force $bin $old -ErrorAction SilentlyContinue }}; \
             Move-Item -Force $tmp $bin; \
             Write-Output ('__MCC_REPLACED__' + $bin)",
            dest_q = ps_quote(dest)?,
            url_q = ps_quote(url)?,
        );
        let cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps_script)?
        );
        let out = ssh_exec_target(target, &cmd, 30)?;
        return out
            .lines()
            .find_map(|l| l.trim().strip_prefix("__MCC_REPLACED__").map(String::from))
            .ok_or_else(|| "remplacement du binaire Windows distant incomplet".to_string());
    }
    if os_norm != "linux" && os_norm != "macos" {
        return Err(format!("OS distant non pris en charge : {os}"));
    }
    let dest_q = posix_shell_quote(dest)?;
    let url_q = posix_shell_quote(url)?;
    let sha_block = match expected_sha256 {
        Some(sha) => format!(
            "if command -v sha256sum >/dev/null 2>&1; then GOT=$(sha256sum \"$TMP\" | awk '{{print $1}}'); \
             elif command -v shasum >/dev/null 2>&1; then GOT=$(shasum -a 256 \"$TMP\" | awk '{{print $1}}'); \
             elif command -v openssl >/dev/null 2>&1; then GOT=$(openssl dgst -sha256 \"$TMP\" | awk '{{print $NF}}'); \
             else rm -f \"$TMP\"; echo 'sha256sum/shasum introuvable' >&2; exit 1; fi; \
             GOT=$(printf '%s' \"$GOT\" | tr 'A-F' 'a-f'); \
             if [ \"$GOT\" != {sha_q} ]; then rm -f \"$TMP\"; echo \"SHA-256 invalide : $GOT\" >&2; exit 1; fi; ",
            sha_q = posix_shell_quote(&sha.to_ascii_lowercase())?
        ),
        None => String::new(),
    };
    let unix_extract_block = if is_targz {
        "EXT=\"/tmp/.mcc-ext-${BASE}.$$\"; \
         rm -rf \"$EXT\"; mkdir -p \"$EXT\"; \
         tar -xzf \"$TMP\" -C \"$EXT\"; \
         FOUND=$(find \"$EXT\" -maxdepth 4 -type f -name \"$BASE\" | head -n 1); \
         if [ -z \"$FOUND\" ]; then rm -rf \"$EXT\" \"$TMP\"; echo \"binaire introuvable dans archive : $BASE\" >&2; exit 1; fi; \
         mv -f \"$FOUND\" \"$TMP\"; \
         rm -rf \"$EXT\"; "
    } else {
        ""
    };
    let cmd = format!(
        "set -e; \
         BIN={dest_q}; \
         DIR=$(dirname \"$BIN\"); \
         BASE=$(basename \"$BIN\"); \
         TMP=\"/tmp/.mcc-upd-${{BASE}}.$$\"; \
         rm -f \"$TMP\"; \
         if command -v curl >/dev/null 2>&1; then curl -fsSL --proto =https --tlsv1.2 -m 120 -o \"$TMP\" {url_q}; \
         elif command -v wget >/dev/null 2>&1; then wget -q -T 120 -O \"$TMP\" {url_q}; \
         else echo 'curl ou wget requis' >&2; exit 1; fi; \
         {sha_block}\
         {unix_extract_block}\
         chmod 755 \"$TMP\"; \
         EFF=\"$BIN\"; \
         if [ -w \"$DIR\" ]; then \
           if [ -f \"$BIN\" ]; then cp -f \"$BIN\" \"${{BIN}}.old\" 2>/dev/null || true; fi; \
           mv -f \"$TMP\" \"$BIN\"; \
         elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then \
           if [ -f \"$BIN\" ]; then sudo -n cp -f \"$BIN\" \"${{BIN}}.old\" 2>/dev/null || true; fi; \
           sudo -n mv -f \"$TMP\" \"$BIN\"; \
         else \
           mkdir -p \"$HOME/.local/bin\"; \
           EFF=\"$HOME/.local/bin/$BASE\"; \
           if [ -f \"$EFF\" ]; then cp -f \"$EFF\" \"${{EFF}}.old\" 2>/dev/null || true; fi; \
           mv -f \"$TMP\" \"$EFF\"; \
         fi; \
         echo \"__MCC_REPLACED__$EFF\""
    );
    let out = ssh_exec_target(target, &cmd, 30)?;
    out.lines()
        .find_map(|l| l.trim().strip_prefix("__MCC_REPLACED__").map(String::from))
        .ok_or_else(|| "remplacement du binaire distant incomplet".to_string())
}

/// Lit l'état assaini du pair `mcp-control` distant via SSH :
/// 1. `mcp-control auth state` (CLI >= 0.8.9) ;
/// 2. repli `state-cache.json` (zéro secret, compatible v0.8.8).
pub fn ssh_read_remote_peer_state(
    target: &SshTarget<'_>,
    os: &str,
    cli_path: Option<&str>,
    cli_config_dir: Option<&str>,
    _cli_port: u16,
) -> Option<Value> {
    let os_norm = normalize_remote_os(os);
    if os_norm == "windows" {
        if let Some(cli) = cli_path {
            if let Ok(cli_q) = ps_quote(cli) {
                let ps = format!("& {cli_q} auth state");
                if let Ok(cmd) = ps_quote(&ps) {
                    if let Ok(out) = ssh_exec_target(
                        target,
                        &format!("powershell -NoProfile -NonInteractive -Command {cmd}"),
                        8,
                    ) {
                        if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
                            if v.get("servers").is_some() && v.get("stats").is_some() {
                                return Some(v);
                            }
                        }
                    }
                }
            }
        }
        if let Some(cfg) = cli_config_dir {
            if let Ok(cache_q) = ps_quote(&format!("{cfg}\\state-cache.json")) {
                let ps = format!("if (Test-Path {cache_q}) {{ Get-Content -Raw {cache_q} }}");
                if let Ok(cmd) = ps_quote(&ps) {
                    if let Ok(out) = ssh_exec_target(
                        target,
                        &format!("powershell -NoProfile -NonInteractive -Command {cmd}"),
                        8,
                    ) {
                        if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
                            if let Some(arr) = v.get("servers").and_then(|x| x.as_array()) {
                                let up = arr
                                    .iter()
                                    .filter(|s| {
                                        s.get("state").and_then(|x| x.as_str()) == Some("UP")
                                    })
                                    .count();
                                return Some(json!({
                                    "servers": arr,
                                    "stats": {"total": arr.len(), "up": up}
                                }));
                            }
                        }
                    }
                }
            }
        }
        return None;
    }

    if let Some(cli) = cli_path {
        if let Ok(cli_q) = posix_shell_quote(cli) {
            if let Ok(out) = ssh_exec_target(target, &format!("{cli_q} auth state 2>/dev/null"), 8)
            {
                if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
                    if v.get("servers").is_some() && v.get("stats").is_some() {
                        return Some(v);
                    }
                }
            }
        }
    }

    let mut cache_cmds: Vec<String> = Vec::new();
    if let Some(cfg) = cli_config_dir.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(cand_q) =
            posix_shell_quote(&format!("{}/state-cache.json", cfg.trim_end_matches('/')))
        {
            cache_cmds.push(format!("cat {cand_q} 2>/dev/null"));
        }
    }
    cache_cmds.push("cat \"$HOME/.config/mcp-control/state-cache.json\" 2>/dev/null".to_string());
    for cmd in cache_cmds {
        if let Ok(out) = ssh_exec_target(target, &cmd, 8) {
            if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
                if let Some(arr) = v.get("servers").and_then(|x| x.as_array()) {
                    let up = arr
                        .iter()
                        .filter(|s| s.get("state").and_then(|x| x.as_str()) == Some("UP"))
                        .count();
                    return Some(json!({
                        "servers": arr,
                        "stats": {"total": arr.len(), "up": up}
                    }));
                }
            }
        }
    }
    None
}

/// Exécute une action `/api/action` sur le moteur `mcp-control` distant via SSH
/// (`auth action --stdin`) : zéro secret en ligne de commande.
pub fn ssh_run_remote_cli_action(
    target: &SshTarget<'_>,
    os: &str,
    cli_path: &str,
    action_payload: &[u8],
) -> Result<Value, String> {
    let os_norm = normalize_remote_os(os);
    let remote_cmd = if os_norm == "windows" {
        let cli_q = ps_quote(cli_path)?;
        let ps = format!("& {cli_q} auth action --stdin");
        let cmd = ps_quote(&ps)?;
        format!("powershell -NoProfile -NonInteractive -Command {cmd}")
    } else {
        let cli_q = posix_shell_quote(cli_path)?;
        format!("{cli_q} auth action --stdin")
    };
    let out = ssh_exec_stdin(target, &remote_cmd, action_payload, 10, 65)?;
    let trimmed = out.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    if let Some(v) = extract_json(trimmed.as_bytes()) {
        return Ok(v);
    }
    Err(format!(
        "CLI mcp-control distant incompatible ou réponse invalide sur {} (v0.8.20+ requis pour les actions Boutique à distance)",
        target.host
    ))
}

/// Appelle un outil (`tools/call`) sur un serveur MCP distant via SSH :
/// le payload JSON-RPC est envoyé exclusivement sur **stdin** (`--data-binary @-`),
/// sans jamais interpoler les arguments dans le shell distant.
pub fn ssh_call_tool(
    target: &SshTarget<'_>,
    port: u16,
    path: &str,
    protocol: Option<&str>,
    tool: &str,
    arguments: Value,
    timeout_secs: u64,
) -> Result<(Value, u64), String> {
    ssh_call_tool_opts(
        target,
        port,
        path,
        protocol,
        tool,
        arguments,
        timeout_secs,
        false,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn ssh_call_tool_opts(
    target: &SshTarget<'_>,
    port: u16,
    path: &str,
    protocol: Option<&str>,
    tool: &str,
    arguments: Value,
    timeout_secs: u64,
    tls: bool,
    headers: &[(String, String)],
) -> Result<(Value, u64), String> {
    if port == 0 {
        return Err("port invalide pour appel SSH".to_string());
    }
    let t0 = Instant::now();
    let safe_path = mcp_path_safe(path);
    let proto = protocol
        .map(str::trim)
        .filter(|p| {
            !p.is_empty()
                && p.len() <= 32
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        .unwrap_or("2024-11-05");
    let curl_t = timeout_secs.clamp(2, 600);
    let scheme = if tls { "https" } else { "http" };
    let kflag = if tls { " -k" } else { "" };
    let extra_hdrs = ssh_custom_header_flags(headers);
    let is_litemcp = proto == crate::LITEMCP_PROTOCOL;
    let (remote, call_body) = if is_litemcp {
        let name_hdr = if !tool.is_empty()
            && tool.len() <= 128
            && tool
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
        {
            format!(" -H 'Mcp-Name: {tool}'")
        } else {
            String::new()
        };
        let remote = format!(
            "echo __MCC_CALL_SEP__; curl -s{kflag} -m {curl_t} -X POST '{scheme}://127.0.0.1:{port}{safe_path}' \
             -H 'Content-Type: application/json' \
             -H 'Accept: application/json, text/event-stream' \
             -H 'MCP-Protocol-Version: 2026-07-28' \
             -H 'Mcp-Method: tools/call'{name_hdr}{extra_hdrs} \
             --data-binary @-; echo"
        );
        let body = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": litemcp_tool_call_params(tool, &arguments),
        })
        .to_string();
        (remote, body)
    } else {
        let init_payload = mcp_remote_payload("initialize", 1);
        let tmp = "/tmp/.mcc_call_$$";
        let init_curl = format!(
            "curl -s{kflag} -m {t} -X POST '{scheme}://127.0.0.1:{port}{safe_path}' \
             -H 'Content-Type: application/json' \
             -H 'Accept: application/json, text/event-stream' \
             -H 'MCP-Protocol-Version: {proto}'{extra_hdrs} \
             -d '{init_payload}'",
            t = curl_t.min(10),
        );
        let call_curl = format!(
            "curl -s{kflag} -m {curl_t} -X POST '{scheme}://127.0.0.1:{port}{safe_path}' \
             -H 'Content-Type: application/json' \
             -H 'Accept: application/json, text/event-stream' \
             -H 'MCP-Protocol-Version: {proto}'{extra_hdrs} \
             -H 'Mcp-Session-Id:'$sid \
             --data-binary @-"
        );
        let remote = format!(
            "{init_curl} -D {tmp} </dev/null >/dev/null; \
             sid=$(grep -i mcp-session-id {tmp} | head -n 1 | tr -d '\\r' | sed 's/^[^:]*: *//' | tr -cd 'A-Za-z0-9-_' | head -c 100); \
             rm -f {tmp}; echo __MCC_CALL_SEP__; {call_curl}; echo"
        );
        let body = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": tool,
                "arguments": arguments,
            }
        })
        .to_string();
        (remote, body)
    };

    let out = ssh_exec_stdin(target, &remote, call_body.as_bytes(), 8, curl_t + 5)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    let body = out
        .split_once("__MCC_CALL_SEP__")
        .map(|(_, after)| after)
        .unwrap_or(out.as_str());
    let v = extract_json(body.as_bytes())
        .ok_or_else(|| format!("via ssh : réponse non JSON ({} octets)", body.len()))?;
    if let Some(err) = v.get("error") {
        return Err(format!("rpc error: {err}"));
    }
    let res = v.get("result").cloned().unwrap_or(Value::Null);
    Ok((res, elapsed))
}

/// Démarre un processus détaché sur la machine distante via SSH.
/// Tous les arguments, variables d'env et chemins sont strictement validés et quotés.
pub fn ssh_spawn_remote(
    target: &SshTarget<'_>,
    os_hint: Option<&str>,
    cmd: &crate::types::StartCmd,
) -> Result<Option<u32>, String> {
    if cmd.program.trim().is_empty() {
        return Err("programme de lancement vide".to_string());
    }
    if os_hint.is_some_and(|o| normalize_remote_os(o) == "windows") {
        let prog_q = ps_quote(cmd.program.trim())?;
        let mut arg_items = Vec::with_capacity(cmd.args.len());
        for a in &cmd.args {
            arg_items.push(ps_quote(a)?);
        }
        let mut env_cmds = String::new();
        for (k, v) in &cmd.env {
            if !env_key_safe(k) {
                return Err(format!("nom de variable d'environnement invalide : {k}"));
            }
            env_cmds.push_str(&format!("$env:{k} = {}; ", ps_quote(v)?));
        }
        let wd_part = match cmd
            .workdir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(wd) => format!(" -WorkingDirectory {}", ps_quote(wd)?),
            None => String::new(),
        };
        let args_part = if arg_items.is_empty() {
            String::new()
        } else {
            format!(" -ArgumentList @({})", arg_items.join(", "))
        };
        let ps_script = format!(
            "{env_cmds}$p = Start-Process -WindowStyle Hidden -PassThru -FilePath {prog_q}{args_part}{wd_part}; \
             Write-Output ('__MCC_PID_' + $p.Id + '__')"
        );
        let win_cmd = format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps_script)?
        );
        let out = ssh_exec_target(target, &win_cmd, 8)?;
        return Ok(parse_remote_pid(&out));
    }

    let mut env_prefix = String::new();
    for (k, v) in &cmd.env {
        if !env_key_safe(k) {
            return Err(format!("nom de variable d'environnement invalide : {k}"));
        }
        env_prefix.push_str(&format!("{k}={} ", posix_shell_quote(v)?));
    }
    let cd_part = match cmd
        .workdir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(wd) => format!("cd {} || exit 1; ", posix_shell_quote(wd)?),
        None => String::new(),
    };
    let mut parts = Vec::with_capacity(1 + cmd.args.len());
    parts.push(posix_shell_quote(cmd.program.trim())?);
    for a in &cmd.args {
        parts.push(posix_shell_quote(a)?);
    }
    let remote = format!(
        "{cd_part}{env_prefix}nohup {} </dev/null >/dev/null 2>&1 & echo __MCC_PID_$!__",
        parts.join(" ")
    );
    let out = ssh_exec_target(target, &remote, 8)?;
    Ok(parse_remote_pid(&out))
}

/// (date de modification en secondes Unix, ligne `--version`) d'un binaire.
pub type BinaryInfo = (Option<u64>, Option<String>);

/// Date de modification (secondes Unix) et ligne `--version` de binaires
/// d'agents compilés sur une machine distante, en un seul exec SSH.
/// Chemin → (mtime, version). Un chemin absent ou illisible est omis.
/// Windows : date seule (pas de `--version`, qui pourrait bloquer sans timeout).
pub fn ssh_binaries_info(
    target: &SshTarget<'_>,
    os_hint: Option<&str>,
    paths: &[String],
) -> Result<std::collections::HashMap<String, BinaryInfo>, String> {
    let mut out_map = std::collections::HashMap::new();
    if paths.is_empty() {
        return Ok(out_map);
    }
    let is_win = os_hint.is_some_and(|o| normalize_remote_os(o) == "windows");
    let remote = if is_win {
        let mut items = Vec::with_capacity(paths.len());
        for p in paths {
            items.push(ps_quote(p)?);
        }
        let ps = format!(
            "foreach ($p in @({})) {{ $i = Get-Item -LiteralPath $p -ErrorAction SilentlyContinue; \
             if ($i) {{ $m = [DateTimeOffset]::new($i.LastWriteTimeUtc).ToUnixTimeSeconds(); \
             Write-Output ('__BIN__' + $m + '||' + $p) }} }}",
            items.join(", ")
        );
        format!(
            "powershell -NoProfile -NonInteractive -Command {}",
            ps_quote(&ps)?
        )
    } else {
        let mut items = Vec::with_capacity(paths.len());
        for p in paths {
            items.push(posix_shell_quote(p)?);
        }
        format!(
            "for p in {}; do [ -f \"$p\" ] || continue; m=$(stat -c %Y -- \"$p\" 2>/dev/null); \
             v=$(timeout 3 \"$p\" --version </dev/null 2>/dev/null | head -n1 | tr -d '|\\r'); \
             printf '__BIN__%s|%s|%s\\n' \"$m\" \"$v\" \"$p\"; done",
            items.join(" ")
        )
    };
    let out = ssh_exec_target(target, &remote, 15)?;
    for line in out.lines() {
        let Some(rest) = line.trim().strip_prefix("__BIN__") else {
            continue;
        };
        let mut it = rest.splitn(3, '|');
        let (Some(m), Some(v), Some(p)) = (it.next(), it.next(), it.next()) else {
            continue;
        };
        let mtime = m.trim().parse::<u64>().ok();
        let ver = Some(v.trim()).filter(|s| !s.is_empty()).map(String::from);
        out_map.insert(p.trim().to_string(), (mtime, ver));
    }
    Ok(out_map)
}

/// Équivalent local de [`ssh_binaries_info`] pour un binaire : mtime et ligne
/// `--version` (attente bornée à 3 s, process tué au-delà).
pub fn local_binary_info(path: &str) -> Option<BinaryInfo> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hidden(&mut cmd);
    let version = cmd.spawn().ok().and_then(|mut child| {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(30))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let mut buf = String::new();
        use std::io::Read as _;
        child.stdout.take()?.read_to_string(&mut buf).ok()?;
        buf.lines()
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    });
    Some((mtime, version))
}

pub(super) fn parse_remote_pid(out: &str) -> Option<u32> {
    let (_, rest) = out.split_once("__MCC_PID_")?;
    let (digits, _) = rest.split_once("__")?;
    digits.trim().parse::<u32>().ok().filter(|&p| p > 0)
}

/// Vérifie qu'un jeton d'adresse locale (`0.0.0.0:3000`, `[::]:3000`, `*:3000`,
/// `127.0.0.1.3000` macOS) porte le port `u16` EXACT (MC-C08).
pub(super) fn token_has_exact_port(tok: &str, port: u16) -> bool {
    if let Some((_, p)) = tok.rsplit_once(':') {
        if p.parse::<u16>() == Ok(port) {
            return true;
        }
    }
    // Format macOS `netstat`: `127.0.0.1.8080` ou `*.8080` (au moins 1 point, et
    // si c'est une IPv4 pure `a.b.c.d` = 4 octets, ne PAS confondre le 4e octet avec un port).
    if let Some((prefix, p)) = tok.rsplit_once('.') {
        if p.parse::<u16>() == Ok(port) {
            let dots = prefix.bytes().filter(|&b| b == b'.').count();
            if prefix == "*" || dots >= 3 {
                return true;
            }
        }
    }
    false
}

/// Parse les PID et noms de processus écoutant sur `port` depuis `ss -tlnp`,
/// `lsof`, `netstat -tlnp` ou `netstat -ano`.
pub fn parse_remote_port_listeners(text: &str, port: u16) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        // Windows netstat -ano : TCP 0.0.0.0:3000 0.0.0.0:0 LISTENING 1234
        if toks.len() >= 5 && toks.contains(&"LISTENING") && token_has_exact_port(toks[1], port) {
            if let Ok(pid) = toks.last().unwrap_or(&"").parse::<u32>() {
                if pid > 0 && !out.iter().any(|(p, _)| *p == pid) {
                    out.push((pid, "remote".to_string()));
                }
            }
            continue;
        }
        // lsof -nP -iTCP:<port> -sTCP:LISTEN : node 1234 user ... TCP *:3000 (LISTEN)
        if toks.len() >= 9
            && line.contains("(LISTEN)")
            && toks.iter().any(|t| token_has_exact_port(t, port))
        {
            if let Ok(pid) = toks[1].parse::<u32>() {
                if pid > 0 && !out.iter().any(|(p, _)| *p == pid) {
                    out.push((pid, toks[0].to_string()));
                }
            }
            continue;
        }
        // ss -tlnp : LISTEN 0 128 0.0.0.0:3000 ... users:(("node",pid=1234,fd=18))
        let matches_port = toks.iter().any(|t| token_has_exact_port(t, port));
        if !matches_port {
            continue;
        }
        if let Some(pos) = line.find("pid=") {
            let after = &line[pos + 4..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(pid) = digits.parse::<u32>() {
                let proc_name = line[..pos]
                    .rsplit('"')
                    .nth(1)
                    .unwrap_or("remote")
                    .to_string();
                if pid > 0 && !out.iter().any(|(p, _)| *p == pid) {
                    out.push((pid, proc_name));
                }
                continue;
            }
        }
        // netstat -tlnp : tcp 0 0 0.0.0.0:3000 0.0.0.0:* LISTEN 1234/node
        if toks.contains(&"LISTEN") {
            if let Some(last) = toks.last() {
                if let Some((pid_s, name)) = last.split_once('/') {
                    if let Ok(pid) = pid_s.parse::<u32>() {
                        if pid > 0 && !out.iter().any(|(p, _)| *p == pid) {
                            out.push((pid, name.to_string()));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Liste `(pid, process)` écoutant sur `port` sur la machine distante SSH.
pub fn ssh_port_listeners(
    target: &SshTarget<'_>,
    os_hint: Option<&str>,
    port: u16,
) -> Vec<(u32, String)> {
    if port == 0 {
        return Vec::new();
    }
    let remote = if os_hint.is_some_and(|o| normalize_remote_os(o) == "windows") {
        "netstat -ano | findstr LISTENING".to_string()
    } else {
        format!(
            "ss -tlnp 2>/dev/null || lsof -nP -iTCP:{port} -sTCP:LISTEN 2>/dev/null || netstat -tlnp 2>/dev/null || true"
        )
    };
    match ssh_exec_target(target, &remote, 8) {
        Ok(out) => parse_remote_port_listeners(&out, port),
        Err(_) => Vec::new(),
    }
}

/// Termine une liste de PIDs sur la machine distante SSH (`force` = SIGKILL / `/F`).
pub fn ssh_kill_pids(
    target: &SshTarget<'_>,
    os_hint: Option<&str>,
    pids: &[u32],
    force: bool,
) -> Result<(), String> {
    let valid: Vec<u32> = pids.iter().copied().filter(|&p| p > 0).collect();
    if valid.is_empty() {
        return Ok(());
    }
    let remote = if os_hint.is_some_and(|o| normalize_remote_os(o) == "windows") {
        let mut args = String::from("taskkill /T");
        if force {
            args.push_str(" /F");
        }
        for p in &valid {
            args.push_str(&format!(" /PID {p}"));
        }
        args
    } else {
        let sig = if force { "-KILL" } else { "-TERM" };
        let list = valid
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        format!("kill {sig} {list} 2>/dev/null || true")
    };
    ssh_exec_target(target, &remote, 8).map(|_| ())
}

/// Vrai si l'erreur de [`http_request`] correspond à un hôte qui n'a JAMAIS
/// accepté la connexion (« addr … » ou échec de connect — forme
/// « {host}: {erreur io} »). Les erreurs POST-connexion ont toutes une forme
/// distincte et prévisible : « {host} write: … », « {host} read: … »,
/// « {host}: réponse vide », « {host}: réponse HTTP non-2xx … »,
/// « {host}: réponse trop grande … ». Utilisée par [`http_post`] pour publier
/// l'erreur de l'hôte qui a accepté (même correctif que probe_http,
/// audit 03 constat 4, reporté ici au lot A).
pub(super) fn connexion_manquee(err: &str, host: &str) -> bool {
    if err.starts_with("addr ") {
        return true;
    }
    let pfx = format!("{host}: ");
    if !err.starts_with(&pfx) {
        // « write: » / « read: » : la connexion était établie
        return false;
    }
    let reste = &err[pfx.len()..];
    !(reste.starts_with("réponse vide")
        || reste.starts_with("réponse HTTP non-2xx")
        || reste.starts_with("réponse trop grande"))
}

/// Vrai si l'erreur de [`http_request`] signifie « aucune réponse » : la
/// connexion a été ACCEPTÉE mais aucun octet n'est arrivé avant l'échéance
/// (« {host} read: … » — le motif n'est publié que si `data` est vide) ou
/// l'hôte a refermé sans rien écrire (« {host}: réponse vide »). C'est le
/// signal d'un port MUET (lot A) : probe_http cesse alors de rejouer les
/// formes suivantes. Tout le reste (write, non-2xx, trop grande, JSON
/// invalide…) prouve une activité du serveur et justifie les autres formes.
pub(super) fn zero_octets(err: &str, host: &str) -> bool {
    err.starts_with(&format!("{host} read: ")) || err.starts_with(&format!("{host}: réponse vide"))
}
