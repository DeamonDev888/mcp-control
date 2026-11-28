//! Scénarios e2e — support natif Swarm-control (détection instance admin +
//! agent résident, actions `swarm_*`, ressource gateway `mcp-control://swarm`,
//! assets `/swarm.js` & `/swarm.css`).

use crate::harness::{serial_guard, spawn_loopback, wait_until};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Serveur LiteMCP factice (instance admin `swarm-control-1` ou résident
/// `swarm-alice`) répondant à `GET /health`, `initialize`, `tools/list` et
/// `tools/call`.
struct MockSwarmServer {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for MockSwarmServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn spawn_mock_swarm(
    server_name: &'static str,
    tools: Value,
    responder: fn(&str, &Value) -> Value,
) -> MockSwarmServer {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock swarm");
    let port = listener.local_addr().unwrap().port();
    let _ = listener.set_nonblocking(true);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);

    thread::spawn(move || {
        while !stop_bg.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let tools = tools.clone();
                    thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut raw = Vec::new();
                        let mut tmp = [0u8; 4096];
                        let mut header_end: Option<usize> = None;
                        let mut content_len: usize = 0;
                        loop {
                            let n = stream.read(&mut tmp).unwrap_or(0);
                            if n == 0 {
                                break;
                            }
                            raw.extend_from_slice(&tmp[..n]);
                            if header_end.is_none() {
                                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                    header_end = Some(pos + 4);
                                    let h = String::from_utf8_lossy(&raw[..pos]);
                                    for line in h.lines() {
                                        if let Some(v) = line
                                            .to_ascii_lowercase()
                                            .strip_prefix("content-length:")
                                        {
                                            content_len = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                            if let Some(he) = header_end {
                                if raw.len() >= he + content_len {
                                    break;
                                }
                            }
                        }
                        if raw.is_empty() {
                            return;
                        }
                        let req = String::from_utf8_lossy(&raw);
                        let first = req.lines().next().unwrap_or("");
                        if first.starts_with("GET /health") {
                            let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                            let _ = stream.write_all(resp.as_bytes());
                            return;
                        }
                        let header_val = |name: &str| -> Option<String> {
                            header_end.and_then(|he| {
                                String::from_utf8_lossy(&raw[..he]).lines().find_map(|l| {
                                    let (k, val) = l.split_once(':')?;
                                    k.trim()
                                        .eq_ignore_ascii_case(name)
                                        .then(|| val.trim().to_string())
                                })
                            })
                        };
                        let proto_hdr = header_val("mcp-protocol-version");
                        let body = header_end
                            .map(|he| String::from_utf8_lossy(&raw[he..]).to_string())
                            .unwrap_or_default();
                        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                        let id = v.get("id").cloned().unwrap_or(json!(1));
                        let method = v.get("method").and_then(Value::as_str).unwrap_or("");
                        if method == "tools/call" && proto_hdr.as_deref() == Some("2026-07-28") {
                            let tname = v["params"]["name"].as_str().unwrap_or("");
                            let m_ok = header_val("mcp-method").as_deref() == Some("tools/call");
                            let n_ok = header_val("mcp-name").as_deref() == Some(tname);
                            let meta = &v["params"]["_meta"];
                            let pv_ok = meta["io.modelcontextprotocol/protocolVersion"].as_str()
                                == Some("2026-07-28");
                            let cc_ok =
                                meta["io.modelcontextprotocol/clientCapabilities"].is_object();
                            if !m_ok || !n_ok || !pv_ok || !cc_ok {
                                let err_body = json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "error": {
                                        "code": if !m_ok || !n_ok { -32020 } else { -32602 },
                                        "message": "missing required LiteMCP 2026-07-28 header or io.modelcontextprotocol/clientCapabilities in _meta"
                                    }
                                })
                                .to_string();
                                let resp = format!(
                                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                    err_body.len(),
                                    err_body
                                );
                                let _ = stream.write_all(resp.as_bytes());
                                return;
                            }
                        }
                        let reply = match method {
                            "initialize" => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "protocolVersion": "2026-07-28",
                                    "capabilities": {"tools": {}},
                                    "serverInfo": {"name": server_name, "version": "0.1.2"}
                                }
                            }),
                            "notifications/initialized" => {
                                let resp = "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                                let _ = stream.write_all(resp.as_bytes());
                                return;
                            }
                            "tools/list" => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {"tools": tools}
                            }),
                            "tools/call" => {
                                let tname = v["params"]["name"].as_str().unwrap_or("");
                                let targs = &v["params"]["arguments"];
                                let payload = responder(tname, targs);
                                json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": {
                                        "content": [{"type": "text", "text": payload.to_string()}]
                                    }
                                })
                            }
                            _ => json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": {"code": -32601, "message": "method not found"}
                            }),
                        };
                        let bytes = reply.to_string();
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            bytes.len(),
                            bytes
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    MockSwarmServer { port, stop }
}

fn admin_responder(tool: &str, args: &Value) -> Value {
    match tool {
        "list_agents" => json!({
            "count": 1,
            "agents": [{
                "name": "alice",
                "runner": "claude",
                "hasSession": true,
                "running": false,
                "resident": {"instance": "swarm-control-1", "url": "http://127.0.0.1:23081/mcp"}
            }]
        }),
        "agent_control" => json!({"runs": []}),
        "create_agent" => {
            assert!(
                args.get("class").is_none(),
                "create_agent (.strict()) ne doit pas recevoir de champ 'class'"
            );
            json!({
                "created": args["name"],
                "runner": args["runner"],
                "executable": args.get("executable").and_then(Value::as_bool).unwrap_or(false)
            })
        }
        "agent_stop" => json!({"stopped": args["name"]}),
        _ => json!({"ok": true}),
    }
}

fn resident_responder(tool: &str, args: &Value) -> Value {
    match tool {
        "status" => json!({
            "agent": "alice",
            "runner": "claude",
            "name": "swarm-alice",
            "state": "idle",
            "queueLength": 0,
            "turnsDone": 3
        }),
        "ask" => json!({
            "agent": "alice",
            "reply": format!("echo: {}", args["prompt"].as_str().unwrap_or("")),
            "sessionId": "sess-42",
            "queuedMs": 0,
            "durationMs": 12,
            "via": ["mcp-control"]
        }),
        "stop" => json!({"agent": "alice", "stopped": true, "cleared": 0}),
        _ => json!({"ok": true}),
    }
}

#[test]
fn swarm_e2e_detection_overview_ask_et_assets() {
    let _garde = serial_guard();
    let mock_admin = spawn_mock_swarm(
        "swarm-control-1",
        json!([
            {"name": "list_agents", "description": "list"},
            {"name": "create_agent", "description": "create"},
            {"name": "agent_start", "description": "start"},
            {"name": "agent_stop", "description": "stop"},
            {"name": "agent_control", "description": "ctrl"}
        ]),
        admin_responder,
    );
    let mock_res = spawn_mock_swarm(
        "swarm-alice",
        json!([
            {"name": "ask", "description": "ask"},
            {"name": "status", "description": "status"},
            {"name": "stop", "description": "stop"}
        ]),
        resident_responder,
    );

    let eng = spawn_loopback();

    // 1. Assets dédiés servis avec 200
    assert_eq!(eng.get("/swarm.js").status, 200);
    assert_eq!(eng.get("/swarm.css").status, 200);
    assert_eq!(eng.get("/swarm-logo/logo.svg").status, 200);
    assert_eq!(eng.get("/swarm-logo/coordinator.svg").status, 200);
    assert_eq!(eng.get("/swarm-logo/coder.svg").status, 200);

    // 2. Ajout des deux serveurs Swarm
    let add_admin = eng.action(&json!({
        "action": "add",
        "label": "Swarm Admin",
        "transport": "http",
        "port": mock_admin.port,
        "path": "/mcp"
    }));
    assert_eq!(add_admin["ok"], true);
    let admin_id = add_admin["id"].as_str().unwrap().to_string();

    let add_res = eng.action(&json!({
        "action": "add",
        "label": "Alice",
        "transport": "http",
        "port": mock_res.port,
        "path": "/mcp"
    }));
    assert_eq!(add_res["ok"], true);
    let res_id = add_res["id"].as_str().unwrap().to_string();

    // 3. Attendre que les deux serveurs soient sondés UP et détectés Swarm
    eng.action(&json!({"action": "refresh", "id": admin_id}));
    eng.action(&json!({"action": "refresh", "id": res_id}));
    let ok_up = wait_until(Duration::from_secs(10), || {
        let st = eng.get("/api/state").json();
        Some(
            st["swarm_stats"]["instances"] == 1
                && st["swarm_stats"]["residents"] == 1
                && st["swarm_stats"]["up"] == 2,
        )
    });
    assert!(ok_up, "les deux serveurs Swarm doivent être UP et détectés");

    let st = eng.get("/api/state").json();
    assert_eq!(st["swarm_stats"]["instances"], 1);
    assert_eq!(st["swarm_stats"]["residents"], 1);
    let servers = st["servers"].as_array().unwrap();
    let s_admin = servers.iter().find(|s| s["id"] == admin_id).unwrap();
    let s_res = servers.iter().find(|s| s["id"] == res_id).unwrap();
    assert_eq!(s_admin["swarm_kind"], "instance");
    assert_eq!(s_admin["framework"], "litemcp");
    assert_eq!(s_res["swarm_kind"], "resident");
    assert_eq!(s_res["swarm_agent"], "alice");

    // 4. swarm_overview agrège instances + agents + statut résident
    let ov = eng.action(&json!({"action": "swarm_overview"}));
    assert_eq!(ov["ok"], true);
    assert_eq!(ov["instances"].as_array().unwrap().len(), 1);
    assert_eq!(ov["instances"][0]["agents"][0]["name"], "alice");
    assert_eq!(ov["residents"][0]["status"]["turnsDone"], 3);

    // 5. swarm_resident_ask asynchrone + suivi via swarm_job_status
    let ask = eng.action(&json!({
        "action": "swarm_resident_ask",
        "server_id": res_id,
        "prompt": "bonjour swarm"
    }));
    assert_eq!(ask["ok"], true);
    let jid = ask["job_id"].as_str().unwrap().to_string();
    let mut final_job = Value::Null;
    for _ in 0..40 {
        let poll = eng.action(&json!({"action": "swarm_job_status", "job_id": jid}));
        if poll["job"]["status"] == "done" {
            final_job = poll["job"].clone();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(final_job["status"], "done");
    assert_eq!(final_job["result"]["reply"], "echo: bonjour swarm");
    assert_eq!(final_job["result"]["sessionId"], "sess-42");

    // 6. swarm_create_agent & swarm_resident_stop
    let cr = eng.action(&json!({
        "action": "swarm_create_agent",
        "instance_id": admin_id,
        "name": "bob",
        "runner": "hermes",
        "prompt": "Tu es Bob.",
        "class": "explorer",
        "executable": true
    }));
    assert_eq!(cr["ok"], true);
    assert_eq!(cr["data"]["created"], "bob");
    assert_eq!(cr["data"]["executable"], true);

    let stop = eng.action(&json!({
        "action": "swarm_resident_stop",
        "server_id": res_id,
        "clearQueue": true
    }));
    assert_eq!(stop["ok"], true);
    assert_eq!(stop["data"]["stopped"], true);
}

fn resident_seven_tools() -> Value {
    json!([
        {"name": "ask", "description": "ask"},
        {"name": "status", "description": "status"},
        {"name": "stop", "description": "stop"},
        {"name": "history", "description": "history"},
        {"name": "logs", "description": "logs"},
        {"name": "config", "description": "config"},
        {"name": "session", "description": "session"}
    ])
}

fn sniperbot_discord_responder(tool: &str, args: &Value) -> Value {
    match tool {
        "status" => json!({
            "agent": "sniperbot_analyst",
            "class": "discord",
            "runner": "claude",
            "state": "idle",
            "queueLength": 0,
            "turnsDone": 1
        }),
        "history" => json!({
            "agent": "sniperbot_analyst",
            "total": 1,
            "path": "bridge/history/claude-sniperbot_analyst.jsonl",
            "entries": [{
                "ts": 1700000000000u64,
                "prompt": "ping",
                "reply": "pong",
                "sessionId": "sess-99",
                "durationMs": 42,
                "queuedMs": 0,
                "runner": "claude",
                "agent": "sniperbot_analyst"
            }]
        }),
        "logs" => json!({
            "output": "derniere ligne stdout\n",
            "bytes": 22,
            "live": false
        }),
        "session" => match args.get("action").and_then(Value::as_str).unwrap_or("") {
            "show" => json!({"action": "show", "session": "sess-99"}),
            "reset" => json!({"action": "reset", "hadSession": true, "session": null}),
            "set" => json!({"action": "set", "session": args["id"]}),
            _ => json!({"error": "bad action"}),
        },
        "config" => json!({
            "agent": "sniperbot_analyst",
            "runner": "claude",
            "files": [
                {"name": "prompt", "content": "Tu es Sniperbot."},
                {"name": "settings.json", "content": "{}"}
            ]
        }),
        _ => json!({"ok": true}),
    }
}

fn resident_no_class_responder(tool: &str, _args: &Value) -> Value {
    match tool {
        "status" => json!({
            "agent": "coder_helper",
            "runner": "claude",
            "state": "idle",
            "queueLength": 0,
            "turnsDone": 0
        }),
        _ => json!({"ok": true}),
    }
}

fn resident_unknown_class_responder(tool: &str, _args: &Value) -> Value {
    match tool {
        "status" => json!({
            "agent": "rogue_agent",
            "class": "../../etc/passwd",
            "runner": "claude",
            "state": "idle",
            "queueLength": 0,
            "turnsDone": 0
        }),
        _ => json!({"ok": true}),
    }
}

#[test]
fn swarm_e2e_classe_agent_logo_et_detection_sept_outils() {
    let _garde = serial_guard();
    // 1. Résident nommé `sniperbot_analyst` (sans préfixe `swarm-` : détecté par
    //    sa signature de 7 outils) dont le `status` porte `"class": "discord"`.
    let mock_discord = spawn_mock_swarm(
        "sniperbot_analyst",
        resident_seven_tools(),
        sniperbot_discord_responder,
    );
    // 2. Résident sans champ `class` dans son `status` : garde la devinette par nom.
    let mock_noclass = spawn_mock_swarm(
        "swarm-coder_helper",
        resident_seven_tools(),
        resident_no_class_responder,
    );
    // 3. Résident avec classe inconnue / traversal : ignorée (jamais propagée).
    let mock_unknown = spawn_mock_swarm(
        "swarm-rogue_agent",
        resident_seven_tools(),
        resident_unknown_class_responder,
    );

    let eng = spawn_loopback();

    // Assets logo : slugs connus servis en 200, classe inconnue / traversal -> 404.
    assert_eq!(eng.get("/swarm-logo/discord.svg").status, 200);
    assert_eq!(eng.get("/swarm-logo/custom.svg").status, 200);
    assert_eq!(eng.get("/swarm-logo/inconnue.svg").status, 404);
    assert_eq!(eng.get("/swarm-logo/..%2Fetc%2Fpasswd.svg").status, 404);

    let id_discord = eng.action(&json!({
        "action": "add",
        "label": "Sniperbot Analyst",
        "transport": "http",
        "port": mock_discord.port,
        "path": "/mcp"
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id_noclass = eng.action(&json!({
        "action": "add",
        "label": "Coder Helper",
        "transport": "http",
        "port": mock_noclass.port,
        "path": "/mcp"
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id_unknown = eng.action(&json!({
        "action": "add",
        "label": "Rogue Agent",
        "transport": "http",
        "port": mock_unknown.port,
        "path": "/mcp"
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();

    for id in [&id_discord, &id_noclass, &id_unknown] {
        eng.action(&json!({"action": "refresh", "id": id}));
    }

    let ok_up = wait_until(Duration::from_secs(10), || {
        let st = eng.get("/api/state").json();
        Some(st["swarm_stats"]["residents"] == 3 && st["swarm_stats"]["up"] == 3)
    });
    assert!(
        ok_up,
        "les 3 résidents (dont celui détecté par 7 outils) doivent être UP et détectés"
    );

    // `swarm_overview` interroge `status` et propage `swarm_class`.
    let ov = eng.action(&json!({"action": "swarm_overview"}));
    assert_eq!(ov["ok"], true);
    let ress = ov["residents"].as_array().unwrap();
    let r_discord = ress.iter().find(|r| r["id"] == id_discord).unwrap();
    let r_noclass = ress.iter().find(|r| r["id"] == id_noclass).unwrap();
    let r_unknown = ress.iter().find(|r| r["id"] == id_unknown).unwrap();

    assert_eq!(r_discord["agent"], "sniperbot_analyst");
    assert_eq!(r_discord["swarm_class"], "discord");
    assert_eq!(r_noclass["swarm_class"], Value::Null);
    assert_eq!(r_unknown["swarm_class"], Value::Null);

    // `/api/state` et `/api/detail` reflètent aussi `swarm_class` à côté de `swarm_kind`/`swarm_agent`.
    let st = eng.get("/api/state").json();
    let servers = st["servers"].as_array().unwrap();
    let s_discord = servers.iter().find(|s| s["id"] == id_discord).unwrap();
    let s_noclass = servers.iter().find(|s| s["id"] == id_noclass).unwrap();
    let s_unknown = servers.iter().find(|s| s["id"] == id_unknown).unwrap();

    assert_eq!(s_discord["swarm_kind"], "resident");
    assert_eq!(s_discord["swarm_agent"], "sniperbot_analyst");
    assert_eq!(s_discord["swarm_class"], "discord");
    assert_eq!(s_noclass["swarm_class"], Value::Null);
    assert_eq!(s_unknown["swarm_class"], Value::Null);

    let det = eng.get(&format!("/api/detail?id={id_discord}")).json();
    assert_eq!(det["swarm_class"], "discord");

    // 4. Nouveaux outils résidents (history, logs, session, config) + changement de classe
    let hist = eng.action(&json!({
        "action": "swarm_resident_history",
        "server_id": id_discord,
        "limit": 10
    }));
    assert_eq!(hist["ok"], true);
    assert_eq!(hist["data"]["entries"][0]["reply"], "pong");

    let logs = eng.action(&json!({
        "action": "swarm_resident_logs",
        "server_id": id_discord,
        "tail": 4096
    }));
    assert_eq!(logs["ok"], true);
    assert_eq!(logs["data"]["bytes"], 22);

    let sess_set = eng.action(&json!({
        "action": "swarm_resident_session",
        "server_id": id_discord,
        "op": "set",
        "session_id": "sess-custom-7"
    }));
    assert_eq!(sess_set["ok"], true);
    assert_eq!(sess_set["data"]["session"], "sess-custom-7");

    let sess_rst = eng.action(&json!({
        "action": "swarm_resident_session",
        "server_id": id_discord,
        "op": "reset"
    }));
    assert_eq!(sess_rst["ok"], true);
    assert_eq!(sess_rst["data"]["hadSession"], true);

    let rcfg = eng.action(&json!({
        "action": "swarm_resident_config",
        "server_id": id_discord
    }));
    assert_eq!(rcfg["ok"], true);
    assert_eq!(rcfg["data"]["read_only"], true);
    assert_eq!(rcfg["data"]["files"]["prompt.md"], "Tu es Sniperbot.");

    let set_cls = eng.action(&json!({
        "action": "swarm_set_agent_class",
        "server_id": id_noclass,
        "class": "verifier"
    }));
    assert_eq!(set_cls["ok"], true);
    assert_eq!(set_cls["class"], "verifier");
    let det_nc = eng.get(&format!("/api/detail?id={id_noclass}")).json();
    assert_eq!(det_nc["swarm_class"], "verifier");
}

fn v020_admin_responder(tool: &str, args: &Value) -> Value {
    match tool {
        "list_agents" => json!({
            "count": 1,
            "agents": [{
                "name": "trader",
                "runner": "claude",
                "class": "trading",
                "hasSession": false,
                "running": false
            }]
        }),
        "agent_control" => json!({"runs": []}),
        "list_templates" => json!({
            "count": 1,
            "templates": [{
                "name": "trading",
                "description": "Agent TradingView",
                "class": "trading",
                "requiredVars": [],
                "expectedMcpServers": [],
                "defaults": {"runner": "claude", "executable": false, "unit": false, "bridgePort": null},
                "source": "builtin"
            }]
        }),
        "create_agent" => {
            assert_eq!(args["template"], "trading");
            assert_eq!(args["class"], "trading");
            assert!(
                args.get("prompt").is_none(),
                "create_agent avec template n'exige pas prompt"
            );
            json!({
                "created": args["name"],
                "runner": "claude",
                "template": {"name": "trading", "class": "trading"}
            })
        }
        "update_agent_config" => {
            assert_eq!(args["name"], "trader");
            assert_eq!(args["class"], "verifier");
            json!({"agent": "trader", "changes": ["class -> verifier"]})
        }
        "run_agent" => {
            assert!(
                args.get("timeoutMs").is_none(),
                "run_agent (.strict()) ne doit pas recevoir timeoutMs"
            );
            assert_eq!(args["archetype"], "explorer");
            assert_eq!(args["verify"], true);
            json!({
                "agent": null,
                "runner": "claude",
                "result": "analyse exploree",
                "verified": "OK"
            })
        }
        _ => json!({"ok": true}),
    }
}

fn v020_resident_responder(tool: &str, args: &Value) -> Value {
    match tool {
        "status" => json!({
            "agent": "trader",
            "class": "trading",
            "runner": "claude",
            "rebuildNeeded": true,
            "state": "idle",
            "queueLength": 0,
            "turnsDone": 0
        }),
        "memory_store" => {
            assert_eq!(args["text"], "Niveau BTC 95k");
            json!({"id": "mem-1"})
        }
        "memory_search" => {
            assert_eq!(args["scope"], "swarm");
            json!({
                "scope": "swarm",
                "results": [{
                    "id": "mem-1",
                    "text": "Niveau BTC 95k",
                    "tags": ["btc"],
                    "score": 2.5,
                    "agent": "trader",
                    "runner": "claude",
                    "ts": 1700000000000u64
                }]
            })
        }
        "memory_forget" => {
            assert_eq!(args["id"], "mem-1");
            json!({"ok": true})
        }
        "reload" => json!({"reloaded": true}),
        _ => json!({"ok": true}),
    }
}

#[test]
fn swarm_e2e_v020_templates_memory_reload_run_agent_et_trading_logo() {
    let _garde = serial_guard();
    let mock_admin = spawn_mock_swarm(
        "swarm-control-1",
        json!([
            {"name": "list_agents", "description": "list"},
            {"name": "list_templates", "description": "templates"},
            {"name": "create_agent", "description": "create", "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}, "template": {"type": "string"}, "class": {"type": "string"}}}},
            {"name": "update_agent_config", "description": "update", "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}, "class": {"type": "string"}}}},
            {"name": "run_agent", "description": "run"},
            {"name": "agent_start", "description": "start"},
            {"name": "agent_stop", "description": "stop"},
            {"name": "agent_control", "description": "ctrl"}
        ]),
        v020_admin_responder,
    );
    let mock_res = spawn_mock_swarm(
        "swarm-trader",
        json!([
            {"name": "ask", "description": "ask"},
            {"name": "status", "description": "status"},
            {"name": "stop", "description": "stop"},
            {"name": "history", "description": "history"},
            {"name": "logs", "description": "logs"},
            {"name": "config", "description": "config"},
            {"name": "session", "description": "session"},
            {"name": "memory_store", "description": "store"},
            {"name": "memory_search", "description": "search"},
            {"name": "memory_forget", "description": "forget"},
            {"name": "reload", "description": "reload"}
        ]),
        v020_resident_responder,
    );

    let eng = spawn_loopback();

    // 1. Le 13e logo officiel `trading` est servi en 200
    assert_eq!(eng.get("/swarm-logo/trading.svg").status, 200);

    let id_admin = eng.action(&json!({
        "action": "add",
        "label": "Swarm Control v020",
        "transport": "http",
        "port": mock_admin.port,
        "path": "/mcp"
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id_res = eng.action(&json!({
        "action": "add",
        "label": "Trader",
        "transport": "http",
        "port": mock_res.port,
        "path": "/mcp"
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id_stdio = eng.action(&json!({
        "action": "add",
        "label": "Stdio Helper",
        "transport": "stdio",
        "program": "mcp-e2e-dummy-stdio",
        "args": []
    }))["id"]
        .as_str()
        .unwrap()
        .to_string();

    eng.action(&json!({"action": "refresh", "id": id_admin}));
    eng.action(&json!({"action": "refresh", "id": id_res}));
    let ok_up = wait_until(Duration::from_secs(10), || {
        let st = eng.get("/api/state").json();
        Some(
            st["swarm_stats"]["instances"] == 1
                && st["swarm_stats"]["residents"] == 1
                && st["swarm_stats"]["up"] == 2,
        )
    });
    assert!(ok_up, "instance v0.2.0 et résident UP attendus");

    // 2. swarm_overview remonte templates[], has_memory, has_reload, status.rebuildNeeded et mcp_targets (stdio + http, sans instance)
    let ov = eng.action(&json!({"action": "swarm_overview"}));
    assert_eq!(ov["ok"], true);
    assert_eq!(ov["instances"][0]["templates"][0]["name"], "trading");
    assert_eq!(ov["residents"][0]["has_memory"], true);
    assert_eq!(ov["residents"][0]["has_reload"], true);
    assert_eq!(ov["residents"][0]["status"]["rebuildNeeded"], true);
    assert_eq!(ov["residents"][0]["swarm_class"], "trading");
    let targets = ov["mcp_targets"].as_array().expect("mcp_targets tableau");
    assert!(
        !targets.iter().any(|t| t["id"] == id_admin),
        "l'instance orchestratrice ne doit pas être dans mcp_targets"
    );
    let stdio_t = targets
        .iter()
        .find(|t| t["id"] == id_stdio)
        .expect("serveur stdio présent dans mcp_targets");
    assert_eq!(stdio_t["transport"], "stdio");
    assert_eq!(stdio_t["hybrid_path"], format!("/mcp/s/{id_stdio}"));

    // 3. swarm_create_agent sans prompt avec template + class transmis grâce au schéma v0.2.0
    let cr = eng.action(&json!({
        "action": "swarm_create_agent",
        "instance_id": id_admin,
        "name": "trader2",
        "template": "trading",
        "class": "trading"
    }));
    assert_eq!(cr["ok"], true);
    assert_eq!(cr["data"]["template"]["name"], "trading");

    // 4. swarm_set_agent_class pousse update_agent_config {class} vers l'instance v0.2.0
    let sc = eng.action(&json!({
        "action": "swarm_set_agent_class",
        "instance_id": id_admin,
        "agent": "trader",
        "class": "verifier"
    }));
    assert_eq!(sc["ok"], true);

    // 5. swarm_run_agent sans timeoutMs + archetype + verify:true
    let run = eng.action(&json!({
        "action": "swarm_run_agent",
        "instance_id": id_admin,
        "runner": "claude",
        "archetype": "explorer",
        "verify": true,
        "prompt": "inspecte",
        "background": false
    }));
    assert_eq!(run["ok"], true);
    let jid = run["job_id"].as_str().unwrap().to_string();
    let mut final_job = Value::Null;
    for _ in 0..40 {
        let poll = eng.action(&json!({"action": "swarm_job_status", "job_id": jid}));
        if poll["job"]["status"] == "done" {
            final_job = poll["job"].clone();
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(final_job["status"], "done");
    assert_eq!(final_job["result"]["verified"], "OK");

    // 6. Outils résidents memory_store / memory_search / memory_forget / reload
    let st_mem = eng.action(&json!({
        "action": "swarm_resident_memory_store",
        "server_id": id_res,
        "text": "Niveau BTC 95k",
        "tags": ["btc"]
    }));
    assert_eq!(st_mem["ok"], true);
    assert_eq!(st_mem["data"]["id"], "mem-1");

    let sr_mem = eng.action(&json!({
        "action": "swarm_resident_memory_search",
        "server_id": id_res,
        "query": "btc",
        "scope": "swarm",
        "limit": 10
    }));
    assert_eq!(sr_mem["ok"], true);
    assert_eq!(sr_mem["data"]["results"][0]["id"], "mem-1");

    let fg_mem = eng.action(&json!({
        "action": "swarm_resident_memory_forget",
        "server_id": id_res,
        "id": "mem-1"
    }));
    assert_eq!(fg_mem["ok"], true);
    assert_eq!(fg_mem["data"]["ok"], true);

    let rld = eng.action(&json!({
        "action": "swarm_resident_reload",
        "server_id": id_res
    }));
    assert_eq!(rld["ok"], true);
    assert_eq!(rld["data"]["reloaded"], true);
}
