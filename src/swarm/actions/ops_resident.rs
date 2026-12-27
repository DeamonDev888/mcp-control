use super::*;

pub(super) fn do_resident_status(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        match call_and_unwrap(state, sid, tools::RES_STATUS, json!({}), 5_000) {
            Ok((data, elapsed_ms)) => {
                let swarm_class = extract_swarm_class(&data);
                set_swarm_class(state, sid, swarm_class.as_deref());
                json!({
                    "ok": true,
                    "data": data,
                    "swarm_class": swarm_class,
                    "elapsed_ms": elapsed_ms,
                })
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_stop(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let clear = req
            .get("clearQueue")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        manage::add_log(
            state,
            "info",
            &format!("[swarm] resident stop sur {sid} (clearQueue={clear})"),
        );
        match call_and_unwrap(
            state,
            sid,
            tools::RES_STOP,
            json!({"clearQueue": clear}),
            10_000,
        ) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_ask(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let Some(prompt) = req_str(req, "prompt").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "prompt manquant"}));
        };
        let mut args = Map::new();
        args.insert("prompt".into(), json!(prompt));
        args.insert(
            "from".into(),
            json!(req_str(req, "from").unwrap_or("mcp-control")),
        );
        if let Some(m) = req_str(req, "model") {
            args.insert("model".into(), json!(m));
        }
        if let Some(via) = req.get("via").and_then(Value::as_array) {
            args.insert("via".into(), Value::Array(via.clone()));
        }
        let req_timeout = req
            .get("timeoutMs")
            .and_then(Value::as_u64)
            .unwrap_or(180_000)
            .clamp(5_000, 600_000);
        args.insert("timeoutMs".into(), json!(req_timeout));

        let agent_name = {
            let servers = lockv(&state.servers);
            servers
                .iter()
                .find(|s| s.id == sid)
                .and_then(|s| detect_server(s).and_then(|m| m.agent))
        };
        let job_id = jobs::start_job(state, "ask", &sid, agent_name, &prompt);
        manage::add_log(
            state,
            "info",
            &format!("[swarm] ask lancé sur {sid} ({job_id})"),
        );
        let st = Arc::clone(state);
        let jid = job_id.clone();
        let http_timeout = req_timeout.saturating_add(15_000).clamp(30_000, 615_000);
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = call_and_unwrap(&st, &sid, tools::RES_ASK, Value::Object(args), http_timeout)
                .map(|(v, _)| v);
            jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
        });
        json!({"ok": true, "job_id": job_id})
    })
}

pub(super) fn do_resident_history(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let mut args = Map::new();
        if let Some(lim) = req.get("limit").and_then(Value::as_u64) {
            args.insert("limit".into(), json!(lim.clamp(1, 500)));
        }
        if let Some(before) = req.get("before").and_then(Value::as_u64) {
            args.insert("before".into(), json!(before));
        }
        match call_and_unwrap(state, sid, tools::RES_HISTORY, Value::Object(args), 8_000) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_logs(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let mut args = Map::new();
        if let Some(tail) = req.get("tail").and_then(Value::as_u64) {
            args.insert("tail".into(), json!(tail.clamp(1, 65_536)));
        }
        match call_and_unwrap(state, sid, tools::RES_LOGS, Value::Object(args), 8_000) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_session(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let op = req_str(req, "op").unwrap_or("show");
        if !matches!(op, "show" | "reset" | "set") {
            return Some(json!({"ok": false, "error": "op invalide (show | reset | set attendu)"}));
        }
        let mut args = Map::new();
        args.insert("action".into(), json!(op));
        if op == "set" {
            let Some(sess_id) = req_str(req, "session_id") else {
                return Some(json!({"ok": false, "error": "session_id requis pour op=set"}));
            };
            args.insert("id".into(), json!(sess_id));
        }
        manage::add_log(
            state,
            "info",
            &format!("[swarm] resident session '{op}' sur {sid}"),
        );
        match call_and_unwrap(state, sid, tools::RES_SESSION, Value::Object(args), 8_000) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_config(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        match call_and_unwrap(state, sid, tools::RES_CONFIG, json!({}), 8_000) {
            Ok((data, elapsed_ms)) => {
                // Normalise `files: [{name, content}]` (outil résident `config`)
                // au même format `{ name, runner, files: { ... } }` que la config d'instance.
                let mut files_map = Map::new();
                if let Some(arr) = data.get("files").and_then(Value::as_array) {
                    for item in arr {
                        if let (Some(n), Some(c)) = (
                            item.get("name").and_then(Value::as_str),
                            item.get("content").and_then(Value::as_str),
                        ) {
                            let norm_name = if n == "prompt" { "prompt.md" } else { n };
                            files_map.insert(norm_name.to_string(), json!(c));
                        }
                    }
                } else if let Some(obj) = data.get("files").and_then(Value::as_object) {
                    files_map = obj.clone();
                }
                let agent = data
                    .get("agent")
                    .or_else(|| data.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let runner = data.get("runner").and_then(Value::as_str);
                json!({
                    "ok": true,
                    "data": {
                        "name": agent,
                        "runner": runner,
                        "files": files_map,
                        "read_only": true,
                    },
                    "elapsed_ms": elapsed_ms,
                })
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_memory_search(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let Some(query) = req_str(req, "query") else {
            return Some(json!({"ok": false, "error": "query manquant"}));
        };
        let mut args = Map::new();
        args.insert("query".into(), json!(query));
        if let Some(lim) = req.get("limit").and_then(Value::as_u64) {
            args.insert("limit".into(), json!(lim.clamp(1, 100)));
        }
        if let Some(scope) = req_str(req, "scope") {
            if !matches!(scope, "self" | "swarm") {
                return Some(
                    json!({"ok": false, "error": "scope invalide (self | swarm attendu)"}),
                );
            }
            args.insert("scope".into(), json!(scope));
        }
        match call_and_unwrap(
            state,
            sid,
            tools::RES_MEMORY_SEARCH,
            Value::Object(args),
            8_000,
        ) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_memory_store(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let Some(text) = req_str(req, "text") else {
            return Some(json!({"ok": false, "error": "text manquant"}));
        };
        let mut args = Map::new();
        args.insert("text".into(), json!(text));
        if let Some(arr) = req.get("tags").and_then(Value::as_array) {
            let tags: Vec<Value> = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(32)
                .map(|s| json!(s))
                .collect();
            if !tags.is_empty() {
                args.insert("tags".into(), Value::Array(tags));
            }
        }
        manage::add_log(state, "info", &format!("[swarm] memory_store sur {sid}"));
        match call_and_unwrap(
            state,
            sid,
            tools::RES_MEMORY_STORE,
            Value::Object(args),
            8_000,
        ) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_memory_forget(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        let Some(id) = req_str(req, "id") else {
            return Some(json!({"ok": false, "error": "id du souvenir manquant"}));
        };
        manage::add_log(state, "info", &format!("[swarm] memory_forget sur {sid}"));
        match call_and_unwrap(
            state,
            sid,
            tools::RES_MEMORY_FORGET,
            json!({"id": id}),
            8_000,
        ) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_resident_reload(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(sid) = req_str(req, "server_id") else {
            return Some(json!({"ok": false, "error": "server_id manquant"}));
        };
        manage::add_log(
            state,
            "info",
            &format!("[swarm] resident reload (.env) sur {sid}"),
        );
        match call_and_unwrap(state, sid, tools::RES_RELOAD, json!({}), 8_000) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}
