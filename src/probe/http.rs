//! Client HTTP/1.1 borné et appels JSON-RPC.

use super::*;

/// POST JSON vers localhost (essaye ::1 puis 127.0.0.1), lit toute la réponse (gère chunked).
/// Renvoie (host_utilisé, corps, transport SSE détecté).
pub fn http_post(
    port: u16,
    path: &str,
    body: &str,
    timeout_ms: u64,
) -> Result<(String, Vec<u8>, RespHead), String> {
    // MOTIF D'ERREUR (lot A — même correctif que probe_http) : l'erreur de
    // l'hôte de repli (::1 ou 127.0.0.1) qui n'a jamais accepté la connexion
    // ne doit pas écraser celle de l'hôte qui a accepté (délai dépassé,
    // réponse invalide…). On publie en priorité la 1re erreur post-connexion.
    let mut err_accept: Option<String> = None;
    let mut err_dernier = String::new();
    for host in ["::1", "127.0.0.1"] {
        match http_post_host(host, port, path, body, timeout_ms, &[]) {
            Ok((b, h)) => return Ok((host.to_string(), b, h)),
            Err(e) => {
                if !connexion_manquee(&e, host) && err_accept.is_none() {
                    err_accept = Some(e);
                } else {
                    err_dernier = e;
                }
            }
        }
    }
    Err(match err_accept {
        Some(e) => e,
        None => err_dernier,
    })
}

/// Cap mémoire d'une réponse de sonde : un serveur LAN rapide ne doit pas pouvoir
/// gonfler la RAM pendant la fenêtre de timeout (audit 2026-10-24 — le parseur
/// d'entrée HTTP était capé, pas le client).
pub(super) const MAX_PROBE_READ: usize = 2 * 1024 * 1024;
/// Cap des sondes qui ne lisent que le début d'un flux (SSE, /health).
pub(super) const MAX_PROBE_READ_SMALL: usize = 256 * 1024;

/// POST JSON vers un hôte précis (localhost OU hôte du réseau local).
/// `extra_headers` : en-têtes additionnels (preuve de pair pour /api/state).
pub fn http_post_host(
    host: &str,
    port: u16,
    path: &str,
    body: &str,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
) -> Result<(Vec<u8>, RespHead), String> {
    http_post_host_tls(host, port, path, body, timeout_ms, extra_headers, false)
}

/// Variante TLS optionnelle de [`http_post_host`].
pub fn http_post_host_tls(
    host: &str,
    port: u16,
    path: &str,
    body: &str,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
    tls: bool,
) -> Result<(Vec<u8>, RespHead), String> {
    http_request_with_tls(
        "POST",
        host,
        port,
        path,
        Some(body),
        timeout_ms,
        extra_headers,
        tls,
    )
}

pub(super) fn merge_headers<'a>(
    base: &'a [(String, String)],
    extra: &'a [(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let mut out: Vec<(&'a str, &'a str)> = Vec::with_capacity(base.len() + extra.len());
    for (k, v) in base {
        if !extra.iter().any(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
            out.push((k.as_str(), v.as_str()));
        }
    }
    out.extend_from_slice(extra);
    out
}

/// GET HTTP vers un hôte précis — préauthentification des pairs (/api/hello).
pub fn http_get_host(
    host: &str,
    port: u16,
    path: &str,
    timeout_ms: u64,
) -> Result<(Vec<u8>, RespHead), String> {
    http_request("GET", host, port, path, None, timeout_ms, &[])
}

/// POST/PUT HTTP générique (webhook de notification) : pas d'en-tête MCP,
/// pas de negotiated protocol — un simple appel HTTP avec un corps JSON.
/// `extra_headers` : paires (nom, valeur) ajoutées à la requête.
pub fn http_post_raw(
    host: &str,
    port: u16,
    path: &str,
    body: &str,
    extra_headers: &[(&str, &str)],
    method: &str,
    timeout_ms: u64,
) -> Result<(), String> {
    let (bytes, _head) = http_request_trusted(
        method,
        host,
        port,
        path,
        Some(body),
        timeout_ms,
        extra_headers,
    )?;
    // code HTTP : 2e token de la ligne de statut ("HTTP/1.1 200 OK" → 200).
    let status_line = String::from_utf8_lossy(&bytes)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    if (200..400).contains(&code) {
        Ok(())
    } else {
        Err(format!("HTTP {code} ({status_line})"))
    }
}
/// Variante de [`http_request`] pour les en-têtes de CONFIANCE (webhook
/// configuré par l'opérateur) : la valeur peut contenir des espaces
/// (« Authorization: Bearer xxx ») — on exige seulement l'absence de
/// CR/LF et une longueur bornée (le request splitting reste impossible).
pub(super) fn http_request_trusted(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
    trusted_headers: &[(&str, &str)],
) -> Result<(Vec<u8>, RespHead), String> {
    let timeout = Duration::from_millis(timeout_ms);
    let addr: SocketAddr = match socket_addr(host, port) {
        Ok(a) => a,
        Err(e) => return Err(format!("addr {}: {}", host, e)),
    };
    let mut last_err = String::new();
    match TcpStream::connect_timeout(&addr, timeout) {
        Ok(mut stream) => {
            stream.set_read_timeout(Some(timeout)).ok();
            stream.set_write_timeout(Some(timeout)).ok();
            let host_hdr = http_host_header(host, port);
            let path = sanitize_http_path(path, "/");
            let mut req = format!("{} {} HTTP/1.1\r\nHost: {}\r\n", method, path, host_hdr);
            for (n, v) in trusted_headers {
                // SÉCURITÉ : un CR/LF Allow-Injection d'en-têtes (request
                // splitting) reste interdit — seuls les espaces et la
                // ponctuation sont tolérés. Les en-têtes de cadrage réservés
                // sont ignorés pour éviter tout doublon `[H-17]`.
                if v.is_empty() || v.len() > 512 || v.contains('\r') || v.contains('\n') {
                    continue;
                }
                if n.contains('\r') || n.contains('\n') || n.contains(':') {
                    continue;
                }
                if matches!(
                    n.to_ascii_lowercase().as_str(),
                    "host" | "content-length" | "transfer-encoding" | "connection"
                ) {
                    continue;
                }
                req.push_str(&format!("{}: {}\r\n", n, v));
            }
            if body.is_some() {
                req.push_str("Content-Type: application/json\r\n");
            }
            match body {
                Some(b) => req.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                    b.len(),
                    b
                )),
                None => req.push_str("Connection: close\r\n\r\n"),
            }
            if let Err(e) = stream.write_all(req.as_bytes()) {
                last_err = format!("écriture: {e}");
            } else {
                const MAX_TRUSTED_READ: usize = 256 * 1024;
                let mut data = Vec::new();
                let mut tmp = [0u8; 16384];
                let deadline = Instant::now() + timeout;
                let mut header_len: Option<usize> = None;
                let mut status_ok = false;
                loop {
                    let remain = deadline.saturating_duration_since(Instant::now());
                    if remain.is_zero() || data.len() >= MAX_TRUSTED_READ {
                        break;
                    }
                    if header_len.is_none() {
                        if let Some(p) = find_sub(&data, b"\r\n\r\n") {
                            header_len = Some(p + 4);
                            let head = String::from_utf8_lossy(&data[..p]).to_lowercase();
                            status_ok =
                                head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2");
                        }
                    }
                    if let Some(hl) = header_len {
                        let head = String::from_utf8_lossy(&data[..hl]).to_lowercase();
                        let body_bytes = &data[hl..];
                        let complete = if head.contains("transfer-encoding: chunked") {
                            chunked_termine(body_bytes)
                        } else if let Some(cl) = head.lines().find_map(|l| {
                            l.strip_prefix("content-length:")
                                .map(|v| v.trim().to_string())
                        }) {
                            body_bytes.len() >= cl.parse::<usize>().unwrap_or(usize::MAX)
                        } else {
                            false
                        };
                        if complete {
                            break;
                        }
                    }
                    match stream.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            let take = n.min(MAX_TRUSTED_READ.saturating_sub(data.len()));
                            data.extend_from_slice(&tmp[..take]);
                        }
                        Err(e) => {
                            last_err = format!("lecture: {e}");
                            break;
                        }
                    }
                }
                let head_end = find_sub(&data, b"\r\n\r\n").map(|p| p + 4).unwrap_or(0);
                let head = String::from_utf8_lossy(&data[..head_end]).to_string();
                let mut content_type = String::new();
                let mut server = String::new();
                let mut powered_by = String::new();
                let mut session_id = String::new();
                for line in head.lines() {
                    let lower = line.to_lowercase();
                    if let Some(v) = lower.strip_prefix("content-type:") {
                        content_type = v.trim().to_string();
                    } else if let Some(v) = lower.strip_prefix("server:") {
                        server = v.trim().to_string();
                    } else if let Some(v) = lower.strip_prefix("x-powered-by:") {
                        powered_by = v.trim().to_string();
                    } else if let Some(v) = lower.strip_prefix("mcp-session-id:") {
                        session_id = v.trim().to_string();
                    }
                }
                if status_ok {
                    return Ok((
                        data,
                        RespHead {
                            content_type,
                            server,
                            powered_by,
                            session_id,
                        },
                    ));
                }
                // une erreur d'E/S diagnostiquée (« lecture: … ») est plus
                // parlante qu'un « réponse vide » générique : on la garde
                if last_err.is_empty() {
                    last_err = if data.is_empty() {
                        "réponse vide".to_string()
                    } else {
                        format!(
                            "HTTP non 2xx : {}",
                            String::from_utf8_lossy(&data).lines().next().unwrap_or("?")
                        )
                    };
                }
            }
        }
        Err(e) => last_err = format!("{e}"),
    }
    Err(last_err)
}
/// Extrait la méthode JSON-RPC et éventuellement `params.name` / `params.uri`
/// d'un corps de requête JSON-RPC sortant pour aligner les en-têtes
/// `Mcp-Method` / `Mcp-Name` avant signature RFC 9421.
pub(super) fn extract_rpc_meta(body: &str) -> (Option<String>, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return (None, None);
    };
    let m = v
        .get("method")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let name = match m.as_deref() {
        Some("tools/call" | "prompts/get") => v
            .get("params")
            .and_then(|p| p.get("name"))
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        Some("resources/read") => v
            .get("params")
            .and_then(|p| p.get("uri"))
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        _ => None,
    };
    (m, name)
}

pub(super) fn http_request(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
) -> Result<(Vec<u8>, RespHead), String> {
    http_request_with_tls(
        method,
        host,
        port,
        path,
        body,
        timeout_ms,
        extra_headers,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn http_request_with_tls(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
    tls: bool,
) -> Result<(Vec<u8>, RespHead), String> {
    let timeout = Duration::from_millis(timeout_ms);
    let mut last_err = String::new();
    let outbound = if path != "/api/state" && path != "/api/hello" {
        crate::auth::net::outbound_identity_for(host, port)
            .map_err(|e| format!("{}: {}", host, e))?
    } else {
        crate::auth::net::outbound_identity_for(host, port)
            .ok()
            .flatten()
    };

    // Host exact (le "localhost" historique casse les vhosts sur hôte distant)
    let host_hdr = http_host_header(host, port);
    // path sans CR/LF ni espace : il est placé tel quel dans la ligne de
    // requête — un path configuré ne doit pas pouvoir injecter d'en-têtes
    let path = sanitize_http_path(path, "/mcp");
    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nAccept: application/json, text/event-stream\r\n",
        method, path, host_hdr
    );
    let mut req_headers: Vec<(String, String)> = Vec::new();
    if body.is_some() {
        req.push_str("Content-Type: application/json\r\n");
        req_headers.push(("Content-Type".to_string(), "application/json".to_string()));
        // Le protocole par défaut est 2024-11-05. Un appelant qui
        // sonde le protocole stateless fournit SON en-tête
        // (2026-07-28) : envoyer les deux valeurs dans la même
        // requête fait répondre 400 aux serveurs stricts.
        let has_proto = extra_headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("MCP-Protocol-Version"));
        if !has_proto {
            req.push_str("MCP-Protocol-Version: 2024-11-05\r\n");
            req_headers.push(("MCP-Protocol-Version".to_string(), "2024-11-05".to_string()));
        }
    }
    for (n, v) in extra_headers {
        // SÉCURITÉ (audit 2026-10-25 + lot M4) : la valeur ne doit contenir
        // ni CR/LF ni caractère de contrôle (request splitting impossible) ;
        // les caractères ASCII imprimables (0x20..=0x7E) sont autorisés pour
        // supporter les en-têtes RFC 9421 (`Signature-Input`, `Signature`).
        if matches!(
            n.to_ascii_lowercase().as_str(),
            "host" | "content-length" | "transfer-encoding" | "connection"
        ) {
            continue;
        }
        let name_ok = !n.is_empty()
            && n.len() <= 128
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        let val_ok =
            !v.is_empty() && v.len() <= 1024 && v.bytes().all(|b| (0x20..=0x7E).contains(&b));
        if name_ok && val_ok {
            req.push_str(&format!("{}: {}\r\n", n, v));
            req_headers.push(((*n).to_string(), (*v).to_string()));
        }
    }
    if let (Some(ident), Some(b)) = (outbound.as_ref(), body) {
        if method.eq_ignore_ascii_case("POST") && path != "/api/state" {
            let (rpc_method, rpc_name) = extract_rpc_meta(b);
            if let Some(m) = rpc_method {
                let has_method = req_headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("Mcp-Method"));
                if !has_method && m.bytes().all(|c| (0x21..=0x7E).contains(&c)) {
                    req.push_str(&format!("Mcp-Method: {}\r\n", m));
                    req_headers.push(("Mcp-Method".to_string(), m));
                }
            }
            if let Some(nm) = rpc_name {
                let has_name = req_headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("Mcp-Name"));
                if !has_name && nm.bytes().all(|c| (0x20..=0x7E).contains(&c)) {
                    req.push_str(&format!("Mcp-Name: {}\r\n", nm));
                    req_headers.push(("Mcp-Name".to_string(), nm));
                }
            }
            let hdr_refs: Vec<(&str, &str)> = req_headers
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            for (k, v) in ident.sign_headers("POST", path, &host_hdr, &hdr_refs, b.as_bytes()) {
                req.push_str(&format!("{}: {}\r\n", k, v));
            }
        }
    }
    match body {
        Some(b) => req.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            b.len(),
            b
        )),
        None => req.push_str("Connection: close\r\n\r\n"),
    }

    let mut data: Vec<u8> = Vec::new();
    let mut header_len: Option<usize> = None;
    let mut status_ok = false;

    if let Some(ident) = outbound.as_ref().filter(|id| !id.tls_fp.is_empty()) {
        let (tls_data, _) = crate::auth::net::https_exchange_raw(
            host,
            port,
            req.as_bytes(),
            timeout,
            Some(&ident.tls_fp),
            MAX_PROBE_READ,
        )?;
        data = tls_data;
        if let Some(p) = find_sub(&data, b"\r\n\r\n") {
            header_len = Some(p + 4);
            let head = String::from_utf8_lossy(&data[..p]).to_lowercase();
            status_ok = head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2");
        }
    } else if tls {
        let (tls_data, _) = crate::auth::tofu::https_exchange_unpinned(
            host,
            port,
            req.as_bytes(),
            timeout,
            MAX_PROBE_READ,
        )?;
        data = tls_data;
        if let Some(p) = find_sub(&data, b"\r\n\r\n") {
            header_len = Some(p + 4);
            let head = String::from_utf8_lossy(&data[..p]).to_lowercase();
            status_ok = head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2");
        }
    } else if outbound.is_some() && !crate::is_loopback_bind(host) {
        // AU-C05 (DA5) : jamais d'appel signé en HTTP clair hors loopback.
        return Err(format!(
            "{host}:{port} connexion signée en clair hors loopback refusée (DA5)"
        ));
    } else {
        let addr: SocketAddr = match socket_addr(host, port) {
            Ok(a) => a,
            Err(e) => return Err(format!("addr {}: {}", host, e)),
        };
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(mut stream) => {
                stream.set_read_timeout(Some(timeout)).ok();
                stream.set_write_timeout(Some(timeout)).ok();
                if let Err(e) = stream.write_all(req.as_bytes()) {
                    return Err(format!("{} write: {}", host, e));
                }
                let mut tmp = [0u8; 16384];
                let deadline = Instant::now() + timeout;
                // lit l'en-tête puis s'arrête dès que le corps est complet (Content-Length / 0-chunk)
                loop {
                    let remain = deadline.saturating_duration_since(Instant::now());
                    if remain.is_zero() {
                        break;
                    }
                    if header_len.is_none() {
                        if let Some(p) = find_sub(&data, b"\r\n\r\n") {
                            header_len = Some(p + 4);
                            let head = String::from_utf8_lossy(&data[..p]).to_lowercase();
                            status_ok =
                                head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2");
                        }
                    }
                    if let Some(hl) = header_len {
                        let head = String::from_utf8_lossy(&data[..hl]).to_lowercase();
                        let body_bytes = &data[hl..];
                        let complete = if head.contains("transfer-encoding: chunked") {
                            chunked_termine(body_bytes)
                        } else if let Some(cl) = head.lines().find_map(|l| {
                            l.strip_prefix("content-length:")
                                .map(|v| v.trim().to_string())
                        }) {
                            body_bytes.len() >= cl.parse::<usize>().unwrap_or(usize::MAX)
                        } else {
                            false
                        };
                        if complete {
                            break;
                        }
                    }
                    stream.set_read_timeout(Some(remain)).ok();
                    match stream.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            data.extend_from_slice(&tmp[..n]);
                            if data.len() > MAX_PROBE_READ {
                                break; // cap mémoire, le parse des octets reçus décidera
                            }
                        }
                        Err(e) => {
                            if data.is_empty() {
                                last_err = format!("{} read: {}", host, e);
                            }
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                return Err(format!("{}: {}", host, e));
            }
        }
    }

    if data.is_empty() {
        if last_err.is_empty() {
            last_err = format!("{}: réponse vide", host);
        }
        return Err(last_err);
    }
    if data.len() > MAX_PROBE_READ {
        // Dépassement explicite (audit 02, constat 6) : au lieu de
        // laisser le parse conclure « réponse non JSON (N octets) »
        // sur un corps tronqué, on nomme la vraie cause : la lecture
        // a été coupée au plafond mémoire.
        return Err(format!(
            "{}: réponse trop grande (plafond de lecture de {} Mio dépassé)",
            host,
            MAX_PROBE_READ / (1024 * 1024)
        ));
    }
    if header_len.is_some() && !status_ok {
        let sep = find_sub(&data, b"\r\n\r\n").unwrap_or(0);
        let raw_head = String::from_utf8_lossy(&data[..sep]);
        let first_line = raw_head.lines().next().unwrap_or("");
        let status_code = first_line
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        let www_auth = raw_head
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                if k.trim().eq_ignore_ascii_case("www-authenticate") {
                    Some(v.trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if status_code == 401 && crate::auth::net::is_litemcp_auth_challenge(&www_auth) {
            return Err(format!("{}: {}", host, crate::auth::net::LOCKED_SERVER_MSG));
        }
        let parsed_err_body = (sep > 0 && sep + 4 <= data.len())
            .then(|| serde_json::from_slice::<Value>(&data[sep + 4..]).ok())
            .flatten();
        let body_mentions_bearer = parsed_err_body
            .as_ref()
            .and_then(|v| {
                v.pointer("/error/message")
                    .or_else(|| v.get("message"))
                    .or_else(|| v.get("error"))
                    .and_then(Value::as_str)
            })
            .is_some_and(|m| {
                let low = m.to_ascii_lowercase();
                low.contains("bearer") || low.contains("invalid token")
            });
        if status_code == 401
            && (crate::auth::net::is_bearer_auth_challenge(&www_auth)
                || parsed_err_body
                    .as_ref()
                    .is_some_and(is_locked_jsonrpc_error)
                || body_mentions_bearer)
        {
            return Err(format!("{}: {}", host, crate::auth::net::BEARER_LOCKED_MSG));
        }
        let body_msg = parsed_err_body.and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.get("message"))
                .and_then(Value::as_str)
                .map(|s| {
                    s.trim()
                        .chars()
                        .map(|c| if c.is_control() { ' ' } else { c })
                        .take(160)
                        .collect::<String>()
                })
                .filter(|s| !s.is_empty())
        });
        return match body_msg {
            Some(msg) => Err(format!(
                "{}: réponse HTTP non-2xx ({} — {})",
                host, status_code, msg
            )),
            None => Err(format!(
                "{}: réponse HTTP non-2xx ({} — port occupé par un non-MCP ?)",
                host, status_code
            )),
        };
    }
    // ROBUSTESSE (audit 2026-10-25) : une réponse sans séparateur
    // CRLFCRLF (serveur qui répond 1-3 octets puis ferme) faisait
    // panicer sur `data[sep + 4..]` (sep=0, len<4) → le thread du
    // POLLER mourait en silence (fenêtre desktop : aucune console)
    // et la supervision des serveurs s'arrêtait définitivement.
    // On borne l'extraction du corps au contenu réellement reçu.
    let sep = find_sub(&data, b"\r\n\r\n").unwrap_or(0);
    let raw_head = String::from_utf8_lossy(&data[..sep]);
    let head = raw_head.to_lowercase();
    let header = |name: &str| -> String {
        head.lines()
            .find_map(|l| l.strip_prefix(name))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    // Mcp-Session-Id : nom d'en-tête insensible à la casse, mais la
    // VALEUR du jeton de session doit conserver sa casse exacte.
    let session_id = raw_head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("mcp-session-id") {
                Some(v.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_default();
    let resp_head = RespHead {
        content_type: header("content-type:"),
        server: header("server:"),
        powered_by: header("x-powered-by:"),
        session_id,
    };
    let body_start = sep.saturating_add(4).min(data.len());
    let mut body_bytes = data[body_start..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        body_bytes = dechunk(&body_bytes);
    }
    Ok((body_bytes, resp_head))
}

/// Le corps « chunked » est-il complet ? On suit les tailles annoncées : la
/// suite `\r\n0\r\n` peut très bien figurer DANS les données d'un bloc.
pub(super) fn chunked_termine(corps: &[u8]) -> bool {
    let mut i = 0usize;
    while let Some(p) = corps.get(i..).and_then(|r| find_sub(r, b"\r\n")) {
        let ligne = String::from_utf8_lossy(&corps[i..i + p]);
        let hexa = ligne.split(';').next().unwrap_or("").trim();
        let Ok(taille) = usize::from_str_radix(hexa, 16) else {
            return false;
        };
        if taille == 0 {
            return true;
        }
        i = (i + p + 2).saturating_add(taille).saturating_add(2);
    }
    false
}

pub(super) fn dechunk(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        // ROBUSTESSE (audit 2026-10-25) : deux panics sur réponse chunked
        // tronquée ou à taille absurde —
        //  (1) `&data[i..]` quand i > len (slice hors bornes) ;
        //  (2) `start + size` qui déborde (usize overflow sur un size héxa
        //      énorme, ex. ffffffffffffffff).
        // Les deux tuaient le thread du POLLER en silence (fenêtre desktop :
        // aucune console) et arrêtaient la supervision des serveurs.
        let Some(p) = find_sub(&data[i..], b"\r\n") else {
            break;
        };
        let line_end = i + p;
        let size_str = String::from_utf8_lossy(&data[i..line_end]);
        let size = usize::from_str_radix(size_str.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = line_end + 2;
        // saturating_add : jamais de débordement, et la borne `end > data.len()`
        // rejette proprement un chunk tronqué.
        let end = start.saturating_add(size);
        if start > data.len() || end > data.len() {
            break;
        }
        out.extend_from_slice(&data[start..end]);
        // après le chunk, on saute le CRLF final ; s'il manque, on s'arrête
        let next = end.saturating_add(2);
        if next > data.len() {
            break;
        }
        i = next;
    }
    out
}

/// Extrait le JSON-RPC d'une réponse (JSON brut ou flux SSE avec lignes "data:").
pub fn extract_json(body: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(body);
    let mut sse_buf = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("data:") {
            let rest = rest.trim();
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                if v.get("result").is_some() || v.get("error").is_some() {
                    return Some(v);
                }
            }
            if !sse_buf.is_empty() {
                sse_buf.push('\n');
            }
            sse_buf.push_str(rest);
        } else if t.is_empty() && !sse_buf.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(&sse_buf) {
                if v.get("result").is_some() || v.get("error").is_some() {
                    return Some(v);
                }
            }
            sse_buf.clear();
        }
    }
    if !sse_buf.is_empty() {
        if let Ok(v) = serde_json::from_str::<Value>(&sse_buf) {
            if v.get("result").is_some() || v.get("error").is_some() {
                return Some(v);
            }
        }
    }
    if let Some(start) = text.find('{') {
        if let Ok(v) = serde_json::from_str::<Value>(text[start..].trim()) {
            return Some(v);
        }
        // Si le corps est encore encodé en chunked (`<hex>\r\n{...}\r\n0\r\n`),
        // extraire entre le premier `{` et le dernier `}` `[M-12]`.
        if let Some(end) = text.rfind('}') {
            if end > start {
                if let Ok(v) = serde_json::from_str::<Value>(&text[start..=end]) {
                    return Some(v);
                }
            }
        }
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('{') {
                if let Ok(v) = serde_json::from_str::<Value>(t) {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// Un appel JSON-RPC HTTP complet (POST + parse).
pub fn rpc_call(
    port: u16,
    path: &str,
    method: &str,
    params: Value,
    id: u64,
    timeout_ms: u64,
) -> Result<(Value, String, RespHead), String> {
    let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    let (host, bytes, head) = http_post(port, path, &body, timeout_ms)?;
    let v =
        extract_json(&bytes).ok_or_else(|| format!("réponse non JSON ({} octets)", bytes.len()))?;
    if let Some(err) = v.get("error") {
        return Err(format!("rpc error: {}", err));
    }
    // Même validation stricte que le chemin par hôte : un port local qui
    // n'est pas un serveur MCP doit être rejeté (faux positifs du scan local).
    if method == "initialize" {
        match crate::validate::validate_initialize(&v) {
            crate::validate::McpValid::Valid { .. } => {}
            crate::validate::McpValid::NotMcp => {
                return Err("initialize sans serverInfo : ce port ne parle pas MCP".to_string())
            }
            crate::validate::McpValid::NotJsonRpc => {
                return Err("réponse non JSON-RPC : ce port ne parle pas MCP".to_string())
            }
        }
    }
    Ok((v.get("result").cloned().unwrap_or(Value::Null), host, head))
}
