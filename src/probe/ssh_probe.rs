//! Sonde MCP d'une machine distante par SSH.

use super::*;

/// Chemin MCP sanitisé (arrive de la config) : commence par /, aucun espace
/// ni quote — il est injecté dans une commande distante.
pub(super) fn mcp_path_safe(path: &str) -> String {
    let p = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    if !p.is_empty()
        && p.len() <= 128
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '~'))
    {
        p
    } else {
        "/mcp".to_string()
    }
}

/// Payload JSON-RPC d'un curl interne (aucune single-quote : protégé par '...').
pub(super) fn mcp_remote_payload(method: &str, id: u64) -> String {
    let params = if method == "tools/list" {
        json!({})
    } else {
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "mcp-control", "version": env!("CARGO_PKG_VERSION")}
        })
    };
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

pub(super) fn ssh_custom_header_flags(headers: &[(String, String)]) -> String {
    let mut out = String::new();
    for (k, v) in headers {
        let kn = k.trim();
        let vn = v.trim();
        if kn.is_empty() || kn.contains(['\r', '\n', '\0']) || vn.contains(['\r', '\n', '\0']) {
            continue;
        }
        if let Ok(q) = posix_shell_quote(&format!("{kn}: {vn}")) {
            out.push_str(" -H ");
            out.push_str(&q);
        }
    }
    out
}

/// Commande curl interne d'un appel MCP sur 127.0.0.1 (à exécuter SUR la machine).
/// `hostport` peut contenir une expression shell SÛRE (${p} pour le batch) :
/// l'URL est en quotes doubles, aucun $ autre que celui voulu (path sanitizé).
pub(super) fn mcp_remote_curl_opts(
    hostport: &str,
    path: &str,
    payload: &str,
    curl_timeout: u64,
    tls: bool,
    headers: &[(String, String)],
) -> String {
    let scheme = if tls { "https" } else { "http" };
    let kflag = if tls { " -k" } else { "" };
    let extra = ssh_custom_header_flags(headers);
    format!(
        "curl -s{kflag} --connect-timeout 1 -m {t} -X POST \"{scheme}://127.0.0.1:{hostport}{path}\" \
         -H 'Content-Type: application/json' \
         -H 'Accept: application/json, text/event-stream' \
         -H 'MCP-Protocol-Version: 2024-11-05'{extra} \
         -d '{payload}'",
        t = curl_timeout.clamp(1, 15),
        hostport = hostport,
        path = mcp_path_safe(path),
        payload = payload
    )
}

pub(super) fn mcp_remote_curl(
    hostport: &str,
    path: &str,
    payload: &str,
    curl_timeout: u64,
) -> String {
    mcp_remote_curl_opts(hostport, path, payload, curl_timeout, false, &[])
}

/// curl interne au format stateless 2026-07-28 (LiteMCP, swarm-control) : pas
/// d'`initialize`, en-têtes `MCP-Protocol-Version` + `Mcp-Method` et `_meta`
/// obligatoire dans les params. `method` est une constante interne
/// (`server/discover`, `tools/list`), jamais une donnée distante.
pub(super) fn mcp_remote_stateless_curl(
    hostport: &str,
    path: &str,
    method: &str,
    id: u64,
    curl_timeout: u64,
    tls: bool,
    headers: &[(String, String)],
) -> String {
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": {"_meta": litemcp_strict_meta()}
    })
    .to_string();
    let scheme = if tls { "https" } else { "http" };
    let kflag = if tls { " -k" } else { "" };
    let extra = ssh_custom_header_flags(headers);
    format!(
        "curl -s{kflag} --connect-timeout 1 -m {t} -X POST \"{scheme}://127.0.0.1:{hostport}{path}\" \
         -H 'Content-Type: application/json' \
         -H 'Accept: application/json, text/event-stream' \
         -H 'MCP-Protocol-Version: {proto}' \
         -H 'Mcp-Method: {method}'{extra} \
         -d '{payload}'",
        t = curl_timeout.clamp(1, 15),
        path = mcp_path_safe(path),
        proto = crate::LITEMCP_PROTOCOL,
    )
}

/// Corps d'un `GET /health` distant (curl -f : vide hors 2xx) : « ok » attendu,
/// même règle que [`health_ok_host`].
pub(super) fn health_ok_body(body: &str) -> bool {
    body.to_lowercase().contains("ok")
}

/// Réponse `server/discover` (serverInfo sous `result._meta`) remise au format
/// d'un `initialize` pour les appelants (serverInfo, protocolVersion,
/// capabilities à la racine). `None` si elle ne prouve pas un serveur MCP :
/// même règle stricte que la sonde locale (serverInfo.name non vide).
pub(super) fn discover_as_initialize(v: &Value) -> Option<Value> {
    let res = v.get("result")?;
    let si = res
        .get("_meta")?
        .get("io.modelcontextprotocol/serverInfo")?;
    let name = si.get("name")?.as_str()?;
    if name.trim().is_empty() {
        return None;
    }
    Some(json!({
        "jsonrpc": "2.0",
        "id": v.get("id").cloned().unwrap_or(Value::Null),
        "result": {
            "protocolVersion": crate::LITEMCP_PROTOCOL,
            "serverInfo": si,
            "capabilities": res.get("capabilities").cloned().unwrap_or_else(|| json!({})),
        }
    }))
}

/// Découpe la sortie d'une boucle de sondes par lot en `(port, chemin, json)`
/// (premier JSON par port et par chemin, dans l'ordre d'émission).
pub(super) fn parse_batch_output(out: &str, safe_paths: &[String]) -> Vec<(u16, String, Value)> {
    let mut parsed = Vec::new();
    for seg in out.split(MCC_PORT_MARKER).skip(1) {
        let Some((pstr, rest)) = seg.split_once("__") else {
            continue;
        };
        let Ok(port) = pstr.trim().parse::<u16>() else {
            continue;
        };
        let Some((idx_str, body)) = rest.split_once("__") else {
            continue;
        };
        let Ok(idx) = idx_str.trim().parse::<usize>() else {
            continue;
        };
        let Some(path) = safe_paths.get(idx) else {
            continue;
        };
        if let Some(v) = extract_json(body.as_bytes()) {
            parsed.push((port, path.clone(), v));
        }
    }
    parsed
}

pub const MCC_PORT_MARKER: &str = "__MCC_PORT_";

/// Sonde par lot DEPUIS la machine distante (plusieurs chemins MCP candidats) :
/// un seul exec ssh boucle sur les ports avec curl interne sur 127.0.0.1.
/// Retourne `(port, path, initialize_json)` pour le premier chemin MCP valide par port.
pub fn ssh_probe_mcp_batch_target(
    target: &SshTarget<'_>,
    ports: &[u16],
    paths: &[&str],
    curl_timeout: u64,
) -> Result<Vec<(u16, String, Value)>, String> {
    if ports.is_empty() {
        return Ok(vec![]);
    }
    let mut safe_paths: Vec<String> = Vec::new();
    for raw in paths {
        let p = mcp_path_safe(raw);
        if !safe_paths.contains(&p) {
            safe_paths.push(p);
        }
    }
    if safe_paths.is_empty() {
        safe_paths.push("/mcp".to_string());
    }
    let list = ports
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let payload = mcp_remote_payload("initialize", 1);
    let mut inner = String::new();
    for (idx, mp) in safe_paths.iter().enumerate() {
        let curl = mcp_remote_curl("${p}", mp, &payload, curl_timeout);
        inner.push_str(&format!(
            "echo \"{MCC_PORT_MARKER}${{p}}__{idx}__\"; {curl}; echo; "
        ));
    }
    // Exécution parallèle bornée (8 jobs max) côté distant dans un répertoire
    // temporaire par port pour éviter tout entrelacement stdout et diviser par ~8
    // la latence de découverte quand de nombreux ports non-MCP sont ouverts.
    // TODO(russh): Avec `russh`, on pourra aussi ouvrir des canaux `direct-tcpip`
    // (port-forwarding en mémoire sans shell ni curl) ou réutiliser la session persistante.
    let remote = format!(
        "d=$(mktemp -d /tmp/.mcc_b.XXXXXX 2>/dev/null || {{ mkdir -p /tmp/.mcc_b_$$; echo /tmp/.mcc_b_$$; }}); \
         n=0; for p in {list}; do \
           ( {inner} ) > $d/$p & \
           n=$((n+1)); if [ $n -ge 8 ]; then wait; n=0; fi; \
         done; wait; cat $d/* 2>/dev/null; rm -rf $d"
    );
    let out = ssh_exec_target(target, &remote, 8)?;
    let mut results: Vec<(u16, String, Value)> = Vec::new();
    // ports qui ont répondu du JSON sans être validés (ex. LiteMCP 2026-07-28 :
    // `-32020 unsupported protocol version` à un initialize 2024-11-05)
    let mut answered: Vec<u16> = Vec::new();
    let mut locked_candidates: Vec<(u16, String)> = Vec::new();
    for (port, path, v) in parse_batch_output(&out, &safe_paths) {
        if results.iter().any(|(existing, _, _)| *existing == port) {
            continue;
        }
        // VALIDATION STRICTE (même règle que la sonde locale/réseau) :
        // serverInfo.name, protocolVersion ou capabilities. Un port qui
        // répond `{"result":{}}` n'est PAS un serveur MCP.
        if crate::validate::is_mcp(&v) {
            results.push((port, path, v));
        } else {
            if is_locked_jsonrpc_error(&v) && !locked_candidates.iter().any(|(p, _)| *p == port) {
                locked_candidates.push((port, path.clone()));
            }
            if !answered.contains(&port) {
                answered.push(port);
            }
        }
    }
    answered.retain(|p| !results.iter().any(|(existing, _, _)| existing == p));
    if !answered.is_empty() {
        // 2e passe stateless (`server/discover`) limitée aux ports qui parlent
        // JSON-RPC : swarm-control et les serveurs LiteMCP stricts refusent
        // l'initialize 2024-11-05. Un échec ssh garde les résultats acquis.
        let list = answered
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let mut inner = String::new();
        for (idx, mp) in safe_paths.iter().enumerate() {
            let curl = mcp_remote_stateless_curl(
                "${p}",
                mp,
                "server/discover",
                1,
                curl_timeout,
                false,
                &[],
            );
            inner.push_str(&format!(
                "echo \"{MCC_PORT_MARKER}${{p}}__{idx}__\"; {curl}; echo; "
            ));
        }
        let remote = format!(
            "d=$(mktemp -d /tmp/.mcc_b2.XXXXXX 2>/dev/null || {{ mkdir -p /tmp/.mcc_b2_$$; echo /tmp/.mcc_b2_$$; }}); \
             n=0; for p in {list}; do \
               ( {inner} ) > $d/$p & \
               n=$((n+1)); if [ $n -ge 8 ]; then wait; n=0; fi; \
             done; wait; cat $d/* 2>/dev/null; rm -rf $d"
        );
        if let Ok(out) = ssh_exec_target(target, &remote, 8) {
            for (port, path, v) in parse_batch_output(&out, &safe_paths) {
                if results.iter().any(|(existing, _, _)| *existing == port) {
                    continue;
                }
                if let Some(init) = discover_as_initialize(&v) {
                    results.push((port, path, init));
                } else if is_locked_jsonrpc_error(&v)
                    && !locked_candidates.iter().any(|(p, _)| *p == port)
                {
                    locked_candidates.push((port, path));
                }
            }
        }
    }
    // Serveurs MCP verrouillés (401 Signature ou Bearer : JSON-RPC -32600 auth) :
    // on les remonte quand même pour que l'utilisateur les voie avec le badge cadenas
    // et puisse configurer l'appairage ou l'en-tête Authorization.
    for (port, path) in locked_candidates {
        if results.iter().any(|(existing, _, _)| *existing == port) {
            continue;
        }
        results.push((
            port,
            path,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "protocolVersion": crate::LITEMCP_PROTOCOL,
                    "serverInfo": {},
                    "capabilities": {},
                    "_mcc_locked": true
                }
            }),
        ));
    }
    Ok(results)
}

/// Description d'un serveur `via_ssh` déjà UP à sonder en lot léger dans une
/// seule session SSH (`ssh_probe_servers_batch_light`).
pub struct SshBatchItem {
    pub id: String,
    pub port: u16,
    pub path: String,
    pub tls: bool,
    pub headers: Vec<(String, String)>,
    pub prev_protocol: Option<String>,
}

/// Sonde légère groupée pour tous les serveurs `via_ssh` déjà UP d'une même
/// machine : **1 seule session SSH** au lieu de N `ssh.exe` (et aucun `docker ps`,
/// `ss`, ni lecture de 8 Mio de `/proc/$p/exe`).
///
/// Retourne `Ok(map)` avec `id -> McpProbe` (`metadata_reused: true`) pour chaque
/// serveur ayant répondu sainement. Un serveur absent de la map (ex. DOWN, 401 ou
/// changement de protocole) retombera sur la sonde complète `ssh_probe_server_target_opts`.
/// Retourne `Err(e)` uniquement si la connexion SSH vers l'hôte elle-même échoue
/// (permet au poller d'activer le circuit-breaker / backoff par hôte).
// TODO(russh): Avec le pool de sessions `russh`, cette fonction réutilisera la
// session persistante (0 handshake) et pourra même envoyer les sondes HTTP sur
// des canaux `direct-tcpip` sans invoquer de shell distant.
pub fn ssh_probe_servers_batch_light(
    target: &SshTarget<'_>,
    items: &[SshBatchItem],
    curl_timeout: u64,
) -> Result<std::collections::HashMap<String, McpProbe>, String> {
    let mut out_map = std::collections::HashMap::new();
    if items.is_empty() {
        return Ok(out_map);
    }
    let t0 = Instant::now();
    let init = mcp_remote_payload("initialize", 1);
    const MARKER: &str = "__MCC_LIGHT__";
    let mut script = String::from(
        "d=$(mktemp -d /tmp/.mcc_l.XXXXXX 2>/dev/null || { mkdir -p /tmp/.mcc_l_$$; echo /tmp/.mcc_l_$$; }); n=0; ",
    );
    for (idx, item) in items.iter().enumerate() {
        let pstr = item.port.to_string();
        let curl = if item.prev_protocol.as_deref() == Some(crate::LITEMCP_PROTOCOL) {
            mcp_remote_stateless_curl(
                &pstr,
                &item.path,
                "server/discover",
                1,
                curl_timeout,
                item.tls,
                &item.headers,
            )
        } else {
            mcp_remote_curl_opts(
                &pstr,
                &item.path,
                &init,
                curl_timeout,
                item.tls,
                &item.headers,
            )
        };
        script.push_str(&format!(
            "( echo \"{MARKER}{idx}__\"; {curl}; echo ) > $d/{idx} & n=$((n+1)); if [ $n -ge 8 ]; then wait; n=0; fi; "
        ));
    }
    script.push_str("wait; cat $d/* 2>/dev/null; rm -rf $d");

    let raw = ssh_exec_target(target, &script, 4)?;
    let latency = t0.elapsed().as_millis() as u64;

    for seg in raw.split(MARKER).skip(1) {
        let Some((idx_str, body)) = seg.split_once("__") else {
            continue;
        };
        let Ok(idx) = idx_str.trim().parse::<usize>() else {
            continue;
        };
        let Some(item) = items.get(idx) else {
            continue;
        };
        let Some(v_raw) = extract_json(body.as_bytes()) else {
            continue;
        };
        let v = if v_raw
            .get("result")
            .and_then(|r| r.get("serverInfo"))
            .is_some()
            || v_raw
                .get("result")
                .and_then(|r| r.get("protocolVersion"))
                .is_some()
        {
            v_raw
        } else if let Some(d) = discover_as_initialize(&v_raw) {
            d
        } else {
            continue;
        };
        let Some(res) = v.get("result") else {
            continue;
        };
        let si = res.get("serverInfo");
        let name = si
            .and_then(|s| s.get("name"))
            .and_then(|x| x.as_str())
            .map(String::from);
        let version = si
            .and_then(|s| s.get("version"))
            .and_then(|x| x.as_str())
            .map(String::from);
        let protocol = res
            .get("protocolVersion")
            .and_then(|x| x.as_str())
            .map(String::from);
        out_map.insert(
            item.id.clone(),
            McpProbe {
                mcp_up: true,
                port_open: true,
                locked: false,
                pid: None,
                host: Some(target.host.to_string()),
                name,
                version,
                protocol,
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container: false,
                container_name: None,
                tools: Vec::new(),
                metadata_reused: true,
                latency_ms: latency,
                error: None,
            },
        );
    }
    Ok(out_map)
}

/// Reconnaît une erreur JSON-RPC 2.0 de refus d'authentification (code `-32600`
/// avec message `unauthorized` / `bearer` / `signature` / `token`), typique d'un
/// serveur MCP/LiteMCP verrouillé.
pub fn is_locked_jsonrpc_error(v: &Value) -> bool {
    if v.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return false;
    }
    let Some(err) = v.get("error") else {
        return false;
    };
    let code = err.get("code").and_then(Value::as_i64).unwrap_or(0);
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    code == -32600
        && (msg.contains("unauthorized")
            || msg.contains("bearer")
            || msg.contains("token")
            || msg.contains("signature")
            || msg.contains("auth"))
}

/// Sonde par lot DEPUIS la machine distante : un seul exec ssh boucle sur les
/// ports avec curl interne sur 127.0.0.1 (passe les binds localhost et ufw).
/// Retourne les ports qui répondent à initialize avec un serverInfo + le résultat.
pub fn ssh_probe_mcp_batch(
    host: &str,
    user: &str,
    ports: &[u16],
    path: &str,
    curl_timeout: u64,
) -> Result<Vec<(u16, Value)>, String> {
    let found =
        ssh_probe_mcp_batch_target(&SshTarget::simple(host, user), ports, &[path], curl_timeout)?;
    Ok(found.into_iter().map(|(p, _, v)| (p, v)).collect())
}

/// Sonde COMPLÈTE d'un serveur MCP (initialize + tools/list) exécutée DEPUIS la
/// machine distante : un seul exec ssh, les deux réponses séparées par un
/// marqueur. Utilisé pour le poll des serveurs via_ssh — cf. Server.via_ssh.
pub fn ssh_probe_server_target(
    target: &SshTarget<'_>,
    port: u16,
    path: &str,
    curl_timeout: u64,
) -> McpProbe {
    ssh_probe_server_target_opts(target, port, path, curl_timeout, false, &[])
}

pub fn ssh_probe_server_target_opts(
    target: &SshTarget<'_>,
    port: u16,
    path: &str,
    curl_timeout: u64,
    tls: bool,
    headers: &[(String, String)],
) -> McpProbe {
    let t0 = Instant::now();
    let path = mcp_path_safe(path);
    let init = mcp_remote_payload("initialize", 1);
    let tools = mcp_remote_payload("tools/list", 2);
    // Certains serveurs (SDK officiels) attribuent un Mcp-Session-Id à
    // l'initialize et REJETENT tools/list sans lui : en-têtes capturés (-D),
    // session sanitisée (uuid) puis rejouée. AUCUNE double-quote dans la
    // commande distante (l'échappement Windows ssh les mutilerait) : l'en-tête
    // est toujours ajouté — vide quand le serveur n'en émet pas (ignoré).
    let sse_path = if path == "/sse" {
        path.as_str()
    } else {
        "/sse"
    };
    let build_remote = |init_curl: String, tools_curl: String| {
        let sse_ws_tail = if tls {
            String::new()
        } else {
            format!(
                "; echo __MCC_SSE__; curl -s -i -m 1 -H 'Accept: text/event-stream' http://127.0.0.1:{port}{sse_path} 2>/dev/null | head -c 512; \
                 echo; echo __MCC_WS__; curl -s -i -m 1 -H 'Upgrade: websocket' -H 'Connection: Upgrade' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' -H 'Sec-WebSocket-Version: 13' http://127.0.0.1:{port}{path} 2>/dev/null | head -n 1",
                port = port,
                sse_path = sse_path,
                path = path,
            )
        };
        format!(
        "tmp=$(mktemp /tmp/.mcc_session.XXXXXX 2>/dev/null || echo /tmp/.mcc_session_$$); \
         {init_curl} -D $tmp; sid=$(grep -i mcp-session-id $tmp | head -n 1 | tr -d '\\r' | sed 's/^[^:]*: *//' | tr -cd 'A-Za-z0-9-_' | head -c 100); \
         echo; echo __MCC_HDR__; cat $tmp 2>/dev/null; rm -f $tmp; \
         echo __MCC_SEP__; {tools_curl} -H 'Mcp-Session-Id:'$sid; echo; \
         echo __MCC_DOCKER__; \
         if command -v docker >/dev/null 2>&1; then \
           (command -v timeout >/dev/null 2>&1 && timeout 2 docker ps --format '{{{{.Names}}}}|{{{{.Ports}}}}|{{{{.Image}}}}' || docker ps --format '{{{{.Names}}}}|{{{{.Ports}}}}|{{{{.Image}}}}') 2>/dev/null; \
         elif command -v podman >/dev/null 2>&1; then \
           (command -v timeout >/dev/null 2>&1 && timeout 2 podman ps --format '{{{{.Names}}}}|{{{{.Ports}}}}|{{{{.Image}}}}' || podman ps --format '{{{{.Names}}}}|{{{{.Ports}}}}|{{{{.Image}}}}') 2>/dev/null; \
         fi; \
         echo __MCC_SS__; \
         tmp_ss=$(mktemp /tmp/.mcc_ss.XXXXXX 2>/dev/null || echo /tmp/.mcc_ss_$$); \
         ss -tlnp 2>/dev/null | grep -E ':{port}([^0-9]|$)' > $tmp_ss; cat $tmp_ss; \
         pids=$(grep -o 'pid=[0-9]*' $tmp_ss | cut -d= -f2 | sort -u); rm -f $tmp_ss; \
         for p in $pids; do cat /proc/$p/cgroup 2>/dev/null; done; \
         echo __MCC_PROC__; \
         for p in $pids; do \
           tr '\\0' ' ' < /proc/$p/cmdline 2>/dev/null; echo; \
           readlink /proc/$p/exe 2>/dev/null; echo; \
           if [ -r /proc/$p/exe ]; then \
             head -c 4194304 /proc/$p/exe 2>/dev/null | grep -aFq 'rustc/' && echo __MCC_ELF_RUST__; \
             head -c 4194304 /proc/$p/exe 2>/dev/null | grep -aFq 'go.buildid' && echo __MCC_ELF_GO__; \
           fi; \
         done; \
         echo __MCC_HEALTH__; curl -sf{kflag} -m 2 {scheme}://127.0.0.1:{port}/health 2>/dev/null{sse_ws_tail}",
        port = port,
        kflag = if tls { " -k" } else { "" },
        scheme = if tls { "https" } else { "http" },
        sse_ws_tail = sse_ws_tail,
    )
    };
    let remote = build_remote(
        mcp_remote_curl_opts(&port.to_string(), &path, &init, curl_timeout, tls, headers),
        mcp_remote_curl_opts(&port.to_string(), &path, &tools, curl_timeout, tls, headers),
    );
    let mut out = match ssh_exec_target(target, &remote, 8) {
        Ok(o) => o,
        Err(e) => return McpProbe::fail(e, false),
    };
    let first_init = out
        .split_once("__MCC_SEP__")
        .map_or(out.as_str(), |(a, _)| a);
    let mut v = extract_json(first_init.as_bytes());
    // Repli stateless 2026-07-28 (LiteMCP strict, swarm-control) : le port parle
    // JSON-RPC mais refuse l'initialize 2024-11-05 → `server/discover` puis
    // `tools/list` avec `Mcp-Method` et `_meta`.
    if v.as_ref().is_some_and(|x| x.get("result").is_none()) {
        let remote = build_remote(
            mcp_remote_stateless_curl(
                &port.to_string(),
                &path,
                "server/discover",
                1,
                curl_timeout,
                tls,
                headers,
            ),
            mcp_remote_stateless_curl(
                &port.to_string(),
                &path,
                "tools/list",
                2,
                curl_timeout,
                tls,
                headers,
            ),
        );
        if let Ok(o) = ssh_exec_target(target, &remote, 8) {
            let init = o.split_once("__MCC_SEP__").map_or(o.as_str(), |(a, _)| a);
            if let Some(d) = extract_json(init.as_bytes())
                .as_ref()
                .and_then(discover_as_initialize)
            {
                v = Some(d);
                out = o;
            }
        }
    }
    let latency = t0.elapsed().as_millis() as u64;
    let (init_and_hdr, rest) = out.split_once("__MCC_SEP__").unwrap_or((out.as_str(), ""));
    let (init_body, hdr_raw) = init_and_hdr
        .split_once("__MCC_HDR__")
        .unwrap_or((init_and_hdr, ""));
    let (status_code, head, www_auth) = parse_http_head_and_status(hdr_raw);
    let (tools_body, container_rest) = rest.split_once("__MCC_DOCKER__").unwrap_or((rest, ""));
    let (docker_out, ss_rest) = container_rest
        .split_once("__MCC_SS__")
        .unwrap_or((container_rest, ""));
    let (ss_out, proc_rest) = ss_rest.split_once("__MCC_PROC__").unwrap_or((ss_rest, ""));
    let (proc_out, health_rest) = proc_rest
        .split_once("__MCC_HEALTH__")
        .unwrap_or((proc_rest, ""));
    let (health_out, sse_rest) = health_rest
        .split_once("__MCC_SSE__")
        .unwrap_or((health_rest, ""));
    let (sse_out, ws_out) = sse_rest.split_once("__MCC_WS__").unwrap_or((sse_rest, ""));
    // `/health` « ok » (2xx, curl -f) : 2e signal de la signature LiteMCP,
    // comme la sonde locale — sans lui un serveur LiteMCP distant n'avait ni
    // badge framework ni langage.
    let health = health_ok_body(health_out);
    let (in_container, container_name) = parse_ssh_container_probe(docker_out, ss_out, port);
    let (pid, proc_lang) = parse_ssh_proc_lang_and_pid(ss_out, proc_out, docker_out, port);
    // Serveur LiteMCP verrouillé (401 + WWW-Authenticate Signature ou Bearer) : même rendu que la sonde locale.
    if status_code == 401 && crate::auth::net::is_litemcp_auth_challenge(&www_auth) {
        let mut probe = McpProbe::locked_litemcp(target.host.to_string(), health, latency);
        probe.in_container = in_container;
        probe.container_name = container_name;
        probe.pid = pid;
        return probe;
    }
    if status_code == 401
        && (crate::auth::net::is_bearer_auth_challenge(&www_auth)
            || v.as_ref().is_some_and(is_locked_jsonrpc_error))
        && (health
            || v.as_ref().is_some_and(is_locked_jsonrpc_error)
            || init_body.to_ascii_lowercase().contains("bearer"))
    {
        let mut probe = McpProbe::locked_bearer(target.host.to_string(), health, latency);
        probe.in_container = in_container;
        probe.container_name = container_name;
        probe.pid = pid;
        if probe.lang.is_none() {
            probe.lang = proc_lang;
        }
        return probe;
    }
    let remote_open = !init_body.trim().is_empty() || status_code > 0;
    let Some(v) = v else {
        return McpProbe::fail(
            "via ssh : pas de réponse initialize".to_string(),
            remote_open,
        );
    };
    let Some(res) = v.get("result") else {
        return McpProbe::fail("via ssh : initialize rejeté".to_string(), true);
    };
    let si = res.get("serverInfo");
    let name = si
        .and_then(|s| s.get("name"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let version = si
        .and_then(|s| s.get("version"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let protocol = res
        .get("protocolVersion")
        .and_then(|x| x.as_str())
        .map(String::from);
    let sse = head.sse();
    let sse_endpoint = !tls && parse_ssh_sse_endpoint(sse_out);
    let ws = !tls && parse_ssh_ws_upgrade(ws_out);
    let lang_hint = detect_lang_http(&head, name.as_deref()).or(proc_lang);
    let fw = crate::frameworks::detect(
        name.as_deref(),
        protocol.as_deref(),
        health,
        sse,
        sse_endpoint,
        lang_hint.as_deref(),
    );
    let framework = fw.map(|f| f.id.to_string());
    let lang = lang_hint.or_else(|| fw.map(|f| f.lang.to_string()));
    let mut tools = Vec::new();
    if let Some(tv) = extract_json(tools_body.as_bytes()) {
        if let Some(arr) = tv
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(|t| t.as_array())
        {
            for t in arr {
                tools.push(parse_tool_info(t));
            }
        }
    }
    McpProbe {
        mcp_up: true,
        port_open: true,
        locked: false,
        pid,
        host: Some(target.host.to_string()),
        name,
        version,
        protocol,
        sse,
        sse_endpoint,
        ws,
        lang,
        framework,
        in_container,
        container_name,
        tools,
        metadata_reused: false,
        latency_ms: latency,
        error: None,
    }
}

pub fn ssh_probe_server(
    host: &str,
    user: &str,
    port: u16,
    path: &str,
    curl_timeout: u64,
) -> McpProbe {
    ssh_probe_server_target(&SshTarget::simple(host, user), port, path, curl_timeout)
}
