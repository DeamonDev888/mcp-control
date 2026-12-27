//! Sondes réseau légères : TCP, SSE, WebSocket, ping, `/health`.

use super::*;

pub(super) fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn socket_addr(host: &str, port: u16) -> Result<SocketAddr, std::net::AddrParseError> {
    let bare = host
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host.trim());
    // crochets uniquement pour IPv6 ("[::1]:p") ; "127.0.0.1:p" tel quel
    let s = if bare.contains(':') {
        format!("[{}]:{}", bare, port)
    } else {
        format!("{}:{}", bare, port)
    };
    match s.parse() {
        Ok(addr) => Ok(addr),
        Err(parse_err) => {
            // [H-16] : repli DNS (ex. "localhost" ou hostname LAN) via ToSocketAddrs.
            if let Ok(mut iter) = std::net::ToSocketAddrs::to_socket_addrs(&(bare, port)) {
                if let Some(addr) = iter.next() {
                    return Ok(addr);
                }
            }
            Err(parse_err)
        }
    }
}

pub fn port_open(host: &str, port: u16, timeout: Duration) -> bool {
    match socket_addr(host, port) {
        Ok(addr) => TcpStream::connect_timeout(&addr, timeout).is_ok(),
        Err(_) => false,
    }
}

/// En-tête `Host` conforme RFC 7230 §5.4 : crochets obligatoires sur un littéral
/// IPv6, idempotent si déjà entre crochets (MC-C10).
pub(super) fn http_host_header(host: &str, port: u16) -> String {
    let clean = host.trim_start_matches('[').trim_end_matches(']');
    if clean.contains(':') {
        format!("[{}]:{}", clean, port)
    } else {
        format!("{}:{}", clean, port)
    }
}

/// Sanitize un chemin HTTP avant insertion dans la request-line (anti-CRLF / request splitting).
pub(super) fn sanitize_http_path<'a>(path: &'a str, fallback: &'a str) -> &'a str {
    if !path.is_empty()
        && path.starts_with('/')
        && path.chars().all(|c| !c.is_control() && c != ' ')
    {
        path
    } else {
        fallback
    }
}

/// Le endpoint SSE legacy (GET, généralement /sse) sert-il un flux SSE ?
/// Un 200 dont le début de réponse contient `event:` = flux SSE ouvert.
/// Seule signature fiable du transport SSE legacy : un FastMCP httpStream
/// co-sert /sse (compat 2024-11-05), donc ce flag n'a de sens qu'associé au
/// résultat du POST initialize (répondu = streamable HTTP, quelle que soit
/// l'encodage de ses réponses).
pub fn sse_get_host(host: &str, port: u16, path: &str, timeout_ms: u64) -> bool {
    let addr = match socket_addr(host, port) {
        Ok(a) => a,
        Err(_) => return false,
    };
    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    let path = sanitize_http_path(path, "/sse");
    let host_hdr = http_host_header(host, port);
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nAccept: text/event-stream\r\nConnection: close\r\n\r\n",
        path, host_hdr
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut data = Vec::new();
    let mut tmp = [0u8; 4096];
    let deadline = Instant::now() + timeout;
    loop {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            break;
        }
        stream.set_read_timeout(Some(remain)).ok();
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&tmp[..n]);
                // premier événement reçu : suffit à qualifier le flux
                if find_sub(&data, b"event:").is_some() {
                    break;
                }
                if data.len() > MAX_PROBE_READ_SMALL {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if data.is_empty() {
        return false;
    }
    let head = String::from_utf8_lossy(&data).to_lowercase();
    (head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2"))
        && find_sub(&data, b"event:").is_some()
}

/// sse_get_host sur ::1 puis 127.0.0.1 (binds FastMCP = IPv6-only).
pub fn sse_get(port: u16, path: &str, timeout_ms: u64) -> bool {
    sse_get_host("::1", port, path, timeout_ms) || sse_get_host("127.0.0.1", port, path, timeout_ms)
}

/// Le serveur accepte-t-il une upgrade WebSocket sur `path` ? Envoie un GET
/// avec les en-têtes `Upgrade: websocket` et regarde si la réponse est un
/// `101 Switching Protocols`. Détection seule : aucun frame WS n'est échangé.
/// Sert au badge de transport « WS » de l'UI (les trois modes affichés sont
/// stdio, http et ws).
pub fn ws_upgrade_host(host: &str, port: u16, path: &str, timeout_ms: u64) -> bool {
    let addr = match socket_addr(host, port) {
        Ok(a) => a,
        Err(_) => return false,
    };
    let timeout = Duration::from_millis(timeout_ms.clamp(150, 1500));
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    let path = sanitize_http_path(path, "/mcp");
    let host_hdr = http_host_header(host, port);
    // clé factice RFC 6455 (16 octets base64) — le serveur peut répondre 101
    // sans qu'on poursuive le protocole.
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        path, host_hdr
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut data = Vec::new();
    let mut tmp = [0u8; 2048];
    // une seule lecture suffit : la ligne de statut arrive en tête de réponse
    match stream.read(&mut tmp) {
        Ok(n) if n > 0 => data.extend_from_slice(&tmp[..n]),
        _ => return false,
    }
    let head = String::from_utf8_lossy(&data).to_lowercase();
    head.starts_with("http/1.1 101") || head.starts_with("http/1.0 101")
}

/// Passerelles par défaut IPv4 de la machine (0 à 2 entrées).
/// Sert à mesurer si le réseau LOCAL est joignable : quand un VPN capture le
/// trafic (kill switch), la passerelle LAN ne répond plus alors que la machine
/// est bien connectée — les serveurs distants paraissent alors « en panne ».
/// Ajoute `cand` à `out` si c'est une IPv4 valide non nulle et pas déjà vue.
pub(super) fn push_gateway(out: &mut Vec<String>, cand: &str) {
    let ip = cand.trim().trim_matches(|c: char| c == '(' || c == ')');
    let ok = ip.split('.').count() == 4
        && ip.split('.').all(|o| o.parse::<u8>().is_ok())
        && ip != "0.0.0.0";
    if ok && !out.iter().any(|x| x == ip) {
        out.push(ip.to_string());
    }
}

pub fn default_gateways() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if cfg!(windows) {
        let mut c = Command::new(system_tool("ipconfig"));
        hidden(&mut c);
        if let Ok(o) = c.output() {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            for line in text.lines() {
                let low = line.to_lowercase();
                if (low.contains("passerelle") || low.contains("default gateway"))
                    && line.contains(':')
                {
                    if let Some(v) = line.split(':').nth(1) {
                        push_gateway(&mut out, v);
                    }
                }
            }
        }
    } else {
        let mut c = Command::new("ip");
        probe_hidden_cmd(&mut c);
        if let Ok(o) = c.args(["route", "show", "default"]).output() {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            for line in text.lines() {
                let toks: Vec<&str> = line.split_whitespace().collect();
                if let Some(i) = toks.iter().position(|t| *t == "via") {
                    if let Some(v) = toks.get(i + 1) {
                        push_gateway(&mut out, v);
                    }
                }
            }
        }
        if out.is_empty() {
            // macOS
            let mut c2 = Command::new(system_tool("netstat"));
            probe_hidden_cmd(&mut c2);
            if let Ok(o) = c2.args(["-rn"]).output() {
                let text = String::from_utf8_lossy(&o.stdout).to_string();
                for line in text.lines() {
                    let low = line.to_lowercase();
                    if low.starts_with("default") {
                        if let Some(v) = line.split_whitespace().nth(1) {
                            push_gateway(&mut out, v);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Ping ICMP court (1 paquet) — vrai si la cible répond. Utilisé pour vérifier
/// la passerelle LAN ; jamais bloquant au-delà de `timeout_ms`.
pub fn ping_ok(host: &str, timeout_ms: u64) -> bool {
    let ms = timeout_ms.clamp(200, 3000);
    let mut c = Command::new(system_tool("ping"));
    hidden(&mut c);
    let status = if cfg!(windows) {
        c.args(["-n", "1", "-w", &ms.to_string(), host]).output()
    } else {
        // -W : secondes sous Linux, millisecondes sous macOS — 1 reste sûr.
        c.args(["-c", "1", "-W", "1", host]).output()
    };
    matches!(status, Ok(o) if o.status.success())
}

/// Le réseau local est-il joignable ? (au moins une passerelle répond)
/// `None` = aucune passerelle détectée (pas de réseau local à surveiller).
pub fn lan_reachable() -> Option<bool> {
    let gws = default_gateways();
    if gws.is_empty() {
        return None;
    }
    Some(gws.iter().any(|g| ping_ok(g, 800)))
}

/// GET /health sur un hôte précis — vrai si 2xx avec un corps contenant « ok ».
/// Sonde de vie documentée de litemcp ; second signal du fingerprint du framework.
pub fn health_ok_host(host: &str, port: u16, timeout_ms: u64) -> bool {
    let timeout = Duration::from_millis(timeout_ms);
    let host_hdr = http_host_header(host, port);
    let req = format!(
        "GET /health HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        host_hdr
    );
    if let Ok(Some(ident)) = crate::auth::net::outbound_identity_for(host, port) {
        if !ident.tls_fp.is_empty() {
            let Ok((data, _)) = crate::auth::net::https_exchange_raw(
                host,
                port,
                req.as_bytes(),
                timeout,
                Some(&ident.tls_fp),
                MAX_PROBE_READ_SMALL,
            ) else {
                return false;
            };
            let Some(sep) = find_sub(&data, b"\r\n\r\n") else {
                return false;
            };
            let head = String::from_utf8_lossy(&data[..sep]).to_lowercase();
            return (head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2"))
                && String::from_utf8_lossy(&data[sep + 4..])
                    .to_lowercase()
                    .contains("ok");
        }
    }
    let addr = match socket_addr(host, port) {
        Ok(a) => a,
        Err(_) => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut data = Vec::new();
    let mut tmp = [0u8; 2048];
    let deadline = Instant::now() + timeout;
    loop {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            break;
        }
        stream.set_read_timeout(Some(remain)).ok();
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&tmp[..n]);
                if data.len() > MAX_PROBE_READ_SMALL {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let sep = match find_sub(&data, b"\r\n\r\n") {
        Some(p) => p,
        None => return false,
    };
    let head = String::from_utf8_lossy(&data[..sep]).to_lowercase();
    (head.starts_with("http/1.1 2") || head.starts_with("http/1.0 2"))
        && String::from_utf8_lossy(&data[sep + 4..])
            .to_lowercase()
            .contains("ok")
}

/// Fingerprint du framework serveur (pur, testé) : litemcp répond initialize
/// avec la version 2026-07-28 sans négocier la version demandée par le client
/// ET expose GET /health → 200 « ok ». Les deux signatures à la fois écartent
/// les serveurs qui partagent l'une ou l'autre (specs à jour, health endpoints
/// génériques).
/// Ancienne API conservée pour les tests : signature comportementale seule.
#[cfg(test)]
pub(super) fn detect_framework(
    protocol: Option<&str>,
    health: bool,
    sse: bool,
    sse_endpoint: bool,
) -> Option<&'static str> {
    crate::frameworks::detect_signature(protocol, health, sse, sse_endpoint).map(|f| f.id)
}

/// Sonde un port sur les chemins MCP usuels, dans l'ordre : /mcp, /, /api/mcp.
/// Retourne le premier chemin qui répond + sa sonde complète — un serveur
/// monté à la racine ou sous /api/mcp est découvert, pas seulement /mcp.
pub fn probe_mcp_any_path(port: u16, timeout_ms: u64) -> Option<(&'static str, McpProbe)> {
    for path in ["/mcp", "/", "/api/mcp"] {
        let p = probe_http(port, path, timeout_ms);
        if p.mcp_up || p.locked {
            return Some((path, p));
        }
    }
    None
}

/// Variante de `probe_mcp_any_path` qui sonde aussi HTTPS (TLS 1.3) sur `/mcp/` et
/// `/mcp` lorsque le port est ouvert mais qu'aucun serveur HTTP en clair n'a répondu
/// (ex. Obsidian « Local REST API with MCP » sur 27124). Retourne `(path, tls, probe)`.
pub fn probe_mcp_any_path_tls(
    port: u16,
    timeout_ms: u64,
) -> Option<(&'static str, bool, McpProbe)> {
    if let Some((path, p)) = probe_mcp_any_path(port, timeout_ms) {
        return Some((path, false, p));
    }
    if crate::auth::net::tls_compiled() {
        let tls_budget = timeout_ms.min(1500);
        for path in ["/mcp/", "/mcp"] {
            let p = probe_http_with_opts(port, path, tls_budget, &ProbeHint::default(), true, &[]);
            if p.mcp_up || p.locked {
                return Some((path, true, p));
            }
        }
    }
    None
}
