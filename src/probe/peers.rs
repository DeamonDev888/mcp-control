//! Découverte des pairs MCP Control sur le LAN.

use super::*;

// ---------- découverte de pairs MCP Control sur le LAN ----------

pub struct PeerProbe {
    pub alive: bool,
    pub servers: Option<Value>,
}

/// Sonde un moteur MCP Control distant (cache de pairs).
///
/// Lot M4 (point 3, `docs/auth.md` §10) :
/// 1. Si ce pair est appairé (identité cliente épinglée dans `auth/clients/`),
///    la sonde utilise `POST /mcp` (`tools/call` `list_servers`, droit
///    `lecture`), signé avec l'identité cliente et vérifiant `PinnedServer`
///    en TLS 1.3 hors loopback — plus aucun secret partagé `X-MCC-Proof`.
/// 2. Repli transitoire DA3 (0.8.x) : si aucun appairage n'existe encore pour
///    cette cible, conserve le chemin lecture seule `/api/hello` + `/api/state`
///    avec `X-MCC-Proof` (ou sans preuve sur loopback).
pub fn probe_peer(ip: &str, port: u16, access: Option<&str>) -> PeerProbe {
    match crate::auth::net::outbound_identity_for(ip, port) {
        Err(_) => {
            return PeerProbe {
                alive: false,
                servers: None,
            };
        }
        Ok(Some(_)) => {
            let hdrs = [("Mcp-Method", "tools/call"), ("Mcp-Name", "list_servers")];
            let Ok((res, _)) = rpc_call_host_headers(
                ip,
                port,
                "/mcp",
                "tools/call",
                json!({ "name": "list_servers", "arguments": {} }),
                1,
                2000,
                &hdrs,
            ) else {
                return PeerProbe {
                    alive: false,
                    servers: None,
                };
            };
            let doc = res
                .get("structuredContent")
                .cloned()
                .or_else(|| {
                    res.get("content")
                        .and_then(|c| c.as_array())
                        .and_then(|a| a.first())
                        .and_then(|item| item.get("text"))
                        .and_then(|t| t.as_str())
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                })
                .unwrap_or(res);
            if doc.get("servers").is_some() && doc.get("stats").is_some() {
                return PeerProbe {
                    alive: true,
                    servers: Some(doc),
                };
            }
            return PeerProbe {
                alive: false,
                servers: None,
            };
        }
        Ok(None) => {}
    }

    let nonce: Option<String> = match http_get_host(ip, port, "/api/hello", 1200) {
        Ok((bytes, _)) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(v) if v.get("app").and_then(|x| x.as_str()) == Some("mcp-control") => {
                v.get("nonce").and_then(|x| x.as_str()).map(String::from)
            }
            _ => {
                return PeerProbe {
                    alive: false,
                    servers: None,
                }
            }
        },
        Err(_) => {
            return PeerProbe {
                alive: false,
                servers: None,
            }
        }
    };
    let extras: Vec<(String, String)> = match (access, nonce) {
        (Some(code), Some(n)) if !code.is_empty() => vec![
            ("X-MCC-Nonce".to_string(), n.clone()),
            (
                "X-MCC-Proof".to_string(),
                crate::crypto::hmac_sha256_hex(
                    code.as_bytes(),
                    format!("mcc-proof-v1:{}", n).as_bytes(),
                ),
            ),
        ],
        _ => Vec::new(),
    };
    let extra_refs: Vec<(&str, &str)> = extras
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let body = http_post_host(ip, port, "/api/state", "", 1200, &extra_refs).map(|(b, _)| b);
    match body {
        Ok(bytes) => {
            // /api/state répond à tout POST : valider que c'est du JSON avec "servers"
            match serde_json::from_slice::<Value>(&bytes) {
                Ok(v) if v.get("servers").is_some() && v.get("stats").is_some() => PeerProbe {
                    alive: true,
                    servers: Some(v),
                },
                _ => PeerProbe {
                    alive: false,
                    servers: None,
                },
            }
        }
        Err(_) => PeerProbe {
            alive: false,
            servers: None,
        },
    }
}

/// IPs voisines depuis le cache ARP local (Windows: arp -a, Linux/mac: arp -a).
/// Filtrées sur le /24 demandé, sans self.
pub fn arp_hosts(prefix: &str, self_ip: &str) -> Vec<String> {
    let mut c = Command::new(system_tool("arp"));
    let out = hidden(&mut c).arg("-a").output();
    let stdout = match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(_) => return Vec::new(),
    };
    let mut ips = std::collections::BTreeSet::new();
    for line in stdout.lines() {
        for tok in line.split_whitespace() {
            let tok = tok.trim_matches(|c| c == '(' || c == ')');
            if looks_like_ip(tok) && tok.starts_with(prefix) && tok != self_ip {
                // écarter réseau (x.x.x.0) et broadcast (x.x.x.255)
                if tok
                    .rsplit_once('.')
                    .map(|(_, last)| last == "0" || last == "255")
                    .unwrap_or(true)
                {
                    continue;
                }
                ips.insert(tok.to_string());
            }
        }
    }
    ips.into_iter().collect()
}

pub fn looks_like_ip(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.iter().all(|p| {
        !p.is_empty()
            && p.len() <= 3
            && p.chars().all(|c| c.is_ascii_digit())
            && p.parse::<u8>().is_ok()
    })
}

/// Un moteur MCP Control tourne-t-il déjà sur CE port local (127.0.0.1/::1) ?
/// Retourne l'URL de son UI. Utilisé par run_headless pour se RECONNECTER à un
/// moteur existant au lieu d'en lancer un second — deux moteurs sur la même
/// config se disputeraient les spawns et réécriraient le config.json en boucle.
pub fn control_ui_at(port: u16) -> Option<String> {
    control_ui_at_hosts(port, &["127.0.0.1", "::1"])
}

/// Cherche un moteur MCP Control sur le port donné, en interrogeant les
/// hôtes indiqués (le bind configuré en premier : un moteur en bind LAN
/// n'est PAS joignable sur 127.0.0.1 si le bind est une IP précise).
/// Timeout large : sous forte charge (scan réseau), 800 ms ne suffisaient pas
/// et la détection échouait — la nouvelle instance prenait alors le port
/// suivant et fuyait un moteur de plus à chaque lancement.
pub fn control_ui_at_hosts(port: u16, hosts: &[&str]) -> Option<String> {
    for host in hosts.iter().copied() {
        if let Ok((bytes, _)) = http_get_host(host, port, "/api/hello", 2000) {
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                if v.get("app").and_then(|x| x.as_str()) == Some("mcp-control") {
                    let clean = host.trim_start_matches('[').trim_end_matches(']');
                    let h = if clean.contains(':') {
                        format!("[{}]:{}", clean, port)
                    } else {
                        format!("{}:{}", clean, port)
                    };
                    return Some(format!("http://{}", h));
                }
            }
        } else if !crate::is_loopback_bind(host) {
            let host_hdr = http_host_header(host, port);
            let req = format!(
                "GET /api/hello HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                host_hdr
            );
            if let Ok((raw, _)) = crate::auth::tofu::https_exchange_unpinned(
                host,
                port,
                req.as_bytes(),
                Duration::from_millis(2000),
                MAX_PROBE_READ_SMALL,
            ) {
                if let Some(sep) = find_sub(&raw, b"\r\n\r\n") {
                    if let Ok(v) = serde_json::from_slice::<Value>(&raw[sep + 4..]) {
                        if v.get("app").and_then(|x| x.as_str()) == Some("mcp-control") {
                            let clean = host.trim_start_matches('[').trim_end_matches(']');
                            let h = if clean.contains(':') {
                                format!("[{}]:{}", clean, port)
                            } else {
                                format!("{}:{}", clean, port)
                            };
                            return Some(format!("https://{}", h));
                        }
                    }
                }
            }
        }
    }
    None
}
