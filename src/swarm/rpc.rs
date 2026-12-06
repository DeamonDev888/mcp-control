//! Couche RPC vers les serveurs Swarm-control (MCP HTTP/SSH/stdio + bridge
//! HTTP loopback optionnel `--bridge`).

use crate::probe;
use crate::types::{lockv, AppState, SState, Transport};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

/// Appelle un outil MCP sur un serveur suivi par MCP Control (HTTP local/LAN,
/// SSH ou stdio hybride), en réutilisant la pile `probe::call_*_tool` (y
/// compris la signature Ed25519 RFC 9421 via `auth::net`).
pub fn call_server_mcp(
    state: &Arc<AppState>,
    server_id: &str,
    tool: &str,
    arguments: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    let target = {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == server_id) else {
            return Err(format!("serveur inconnu : {server_id}"));
        };
        if s.state != SState::Up {
            return Err("serveur hors ligne (UP requis)".to_string());
        }
        if s.tools_disabled.iter().any(|t| t == tool) {
            return Err(format!("outil '{tool}' désactivé sur ce serveur"));
        }
        match &s.transport {
            Transport::Http {
                host,
                port,
                path,
                tls,
                headers,
            } => {
                let h = if s.via_ssh {
                    host.as_deref()
                        .or(s.bound_host.as_deref())
                        .unwrap_or("127.0.0.1")
                } else {
                    s.bound_host
                        .as_deref()
                        .or(host.as_deref())
                        .unwrap_or("127.0.0.1")
                }
                .to_string();
                (
                    Some((
                        h,
                        *port,
                        path.clone(),
                        *tls,
                        headers.clone(),
                        s.protocol.clone(),
                        s.via_ssh,
                    )),
                    false,
                )
            }
            Transport::Stdio { .. } => {
                if s.via_ssh {
                    return Err("serveur stdio SSH non supporté".to_string());
                }
                (None, true)
            }
        }
    };

    if let Some((host, port, path, tls, headers, proto, via_ssh)) = target.0 {
        if via_ssh {
            let sh = lockv(&state.settings)
                .ssh_hosts
                .iter()
                .find(|x| x.ip == host)
                .cloned();
            let Some(cfg) = sh else {
                return Err(
                    "machine SSH non enregistrée — réenregistre-la dans Machines".to_string(),
                );
            };
            let timeout_s = timeout_ms.div_ceil(1000).clamp(2, 600);
            probe::ssh_call_tool_opts(
                &probe::SshTarget::from_host(&cfg),
                port,
                &path,
                proto.as_deref(),
                tool,
                arguments,
                timeout_s,
                tls,
                &headers,
            )
        } else {
            probe::call_http_tool_with_opts(
                &host,
                port,
                &path,
                proto.as_deref(),
                tool,
                arguments,
                timeout_ms,
                tls,
                &headers,
            )
        }
    } else {
        let rpc = lockv(&state.children)
            .get(server_id)
            .and_then(|h| h.rpc.clone());
        match rpc {
            Some(rpc) => probe::call_stdio_tool(&rpc, tool, arguments, timeout_ms),
            None => Err("pont stdio hybride non prêt — redémarrez ou sondez le serveur".into()),
        }
    }
}

/// Déplie la réponse `tools/call` d'un serveur LiteMCP (`structuredContent` ou
/// `content[0].text` JSON) et propage proprement `isError: true`.
pub fn unwrap_tool_json(result: &Value) -> Result<Value, String> {
    let is_err = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let first_text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find_map(|item| {
                if item.get("type").and_then(Value::as_str) == Some("text") {
                    item.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
        });
    if is_err {
        let msg = first_text
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| result.to_string());
        return Err(msg);
    }
    if let Some(sc) = result.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(sc.clone());
    }
    if let Some(txt) = first_text {
        let trimmed = txt.trim();
        if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
            return Ok(parsed);
        }
        return Ok(json!({ "text": txt }));
    }
    Ok(result.clone())
}

/// Appelle un endpoint du bridge HTTP optionnel (`swarm-control --bridge <port>`)
/// STRICTEMENT sur `127.0.0.1` avec une liste blanche de routes (`/status`,
/// `/health`, `/reset`, `/send`, `/turn/<id>`).
pub fn call_bridge_loopback(
    port: u16,
    op: &str,
    payload: Option<&Value>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let (method, path, body_bytes): (&str, String, Option<Vec<u8>>) = match op {
        "status" => ("GET", "/status".to_string(), None),
        "health" => ("GET", "/health".to_string(), None),
        "reset" => ("POST", "/reset".to_string(), None),
        "send" => {
            let msg = payload
                .and_then(|p| p.get("message"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "message bridge requis".to_string())?;
            let mut body_obj = serde_json::Map::new();
            body_obj.insert("message".into(), json!(msg));
            if let Some(is_async) = payload
                .and_then(|p| p.get("async"))
                .and_then(Value::as_bool)
            {
                body_obj.insert("async".into(), json!(is_async));
            }
            for k in ["channel", "author", "guild"] {
                if let Some(v) = payload
                    .and_then(|p| p.get(k))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    body_obj.insert(k.into(), json!(v));
                }
            }
            let bytes = Value::Object(body_obj).to_string().into_bytes();
            ("POST", "/send".to_string(), Some(bytes))
        }
        "turn" => {
            let turn_id = payload
                .and_then(|p| p.get("turn_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "turn_id manquant".to_string())?;
            if !turn_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err("turn_id invalide".to_string());
            }
            ("GET", format!("/turn/{turn_id}"), None)
        }
        _ => return Err(format!("opération bridge inconnue : {op}")),
    };

    let auth_hdr = match payload
        .and_then(|p| p.get("token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(tok) => {
            if tok.contains('\r') || tok.contains('\n') {
                return Err("jeton bridge invalide".to_string());
            }
            format!("Authorization: Bearer {tok}\r\n")
        }
        None => String::new(),
    };

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let timeout = Duration::from_millis(timeout_ms.clamp(500, 180_000));
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("bridge 127.0.0.1:{port} injoignable : {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = match &body_bytes {
        Some(bytes) => format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{auth_hdr}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        ),
        None => format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n{auth_hdr}Content-Length: 0\r\n\r\n"
        ),
    };
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("écriture bridge : {e}"))?;
    if let Some(ref bytes) = body_bytes {
        stream
            .write_all(bytes)
            .map_err(|e| format!("écriture corps bridge : {e}"))?;
    }

    let mut raw = Vec::new();
    const MAX_BRIDGE_BYTES: usize = 512 * 1024;
    let mut limited = stream.take((MAX_BRIDGE_BYTES + 1) as u64);
    let _ = limited.read_to_end(&mut raw);
    if raw.len() > MAX_BRIDGE_BYTES {
        return Err("réponse bridge trop volumineuse".to_string());
    }
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "réponse HTTP bridge invalide".to_string())?;
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status_code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body_str = String::from_utf8_lossy(&raw[sep + 4..]).trim().to_string();
    if !(200..300).contains(&status_code) {
        return Err(format!("bridge HTTP {status_code}: {body_str}"));
    }
    if let Ok(v) = serde_json::from_str::<Value>(&body_str) {
        Ok(v)
    } else {
        Ok(json!({ "text": body_str }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn unwrap_deplie_json_text_et_erreurs() {
        let ok = json!({
            "content": [{"type": "text", "text": "{\"count\":2,\"agents\":[]}"}]
        });
        assert_eq!(unwrap_tool_json(&ok).unwrap()["count"], 2);

        let sc = json!({
            "structuredContent": {"ok": true, "mode": "structured"}
        });
        assert_eq!(unwrap_tool_json(&sc).unwrap()["mode"], "structured");

        let plain = json!({
            "content": [{"type": "text", "text": "rapport brut"}]
        });
        assert_eq!(unwrap_tool_json(&plain).unwrap()["text"], "rapport brut");

        let err = json!({
            "isError": true,
            "content": [{"type": "text", "text": "agent introuvable"}]
        });
        assert_eq!(unwrap_tool_json(&err).unwrap_err(), "agent introuvable");

        let empty_err = json!({"isError": true});
        assert_eq!(
            unwrap_tool_json(&empty_err).unwrap_err(),
            "{\"isError\":true}"
        );
    }

    #[test]
    fn call_bridge_loopback_validation_et_requetes_http() {
        assert!(call_bridge_loopback(1, "badop", None, 500)
            .unwrap_err()
            .contains("inconnue"));
        assert!(
            call_bridge_loopback(1, "send", Some(&json!({"message": "  "})), 500)
                .unwrap_err()
                .contains("requis")
        );
        assert!(call_bridge_loopback(1, "turn", None, 500)
            .unwrap_err()
            .contains("turn_id manquant"));
        assert!(
            call_bridge_loopback(1, "turn", Some(&json!({"turn_id": "../bad"})), 500)
                .unwrap_err()
                .contains("turn_id invalide")
        );
        assert!(
            call_bridge_loopback(1, "status", Some(&json!({"token": "bad\r\nhdr"})), 500,)
                .unwrap_err()
                .contains("jeton bridge invalide")
        );

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();

        let srv = thread::spawn(move || {
            let mut captured = Vec::new();
            for _ in 0..3 {
                let (mut conn, _) = listener.accept().expect("accept");
                let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    let n = conn.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(sep) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..sep]);
                        let cl = head
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())?
                            })
                            .unwrap_or(0);
                        if buf.len() >= sep + 4 + cl {
                            break;
                        }
                    }
                }
                let raw_req = String::from_utf8_lossy(&buf).into_owned();
                let first_line = raw_req.lines().next().unwrap_or("").to_string();
                let resp_body = if first_line.starts_with("GET /status ") {
                    r#"{"connected":true,"guild":"g1"}"#
                } else if first_line.starts_with("POST /send ") {
                    r#"{"turn_id":"t-42","queued":true}"#
                } else if first_line.starts_with("GET /turn/t-42 ") {
                    r#"{"status":"done","reply":"salut"}"#
                } else {
                    r#"{"error":"unexpected"}"#
                };
                captured.push(raw_req);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = conn.write_all(resp.as_bytes());
            }
            captured
        });

        let st = call_bridge_loopback(port, "status", None, 2_000).unwrap();
        assert_eq!(st["connected"], true);

        let snd = call_bridge_loopback(
            port,
            "send",
            Some(&json!({
                "message": "ping bridge",
                "async": true,
                "channel": "general",
                "author": "alice",
                "token": "tok-secret"
            })),
            2_000,
        )
        .unwrap();
        assert_eq!(snd["turn_id"], "t-42");

        let trn =
            call_bridge_loopback(port, "turn", Some(&json!({"turn_id": "t-42"})), 2_000).unwrap();
        assert_eq!(trn["reply"], "salut");

        let reqs = srv.join().unwrap();
        assert_eq!(reqs.len(), 3);
        assert!(reqs[1].contains("Authorization: Bearer tok-secret"));
        assert!(reqs[1].contains("\"message\":\"ping bridge\""));
        assert!(reqs[1].contains("\"async\":true"));
        assert!(reqs[1].contains("\"channel\":\"general\""));
    }
}
