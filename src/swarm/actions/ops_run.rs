use super::*;

pub(super) fn do_run_agent(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(runner) = req_str(req, "runner").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "runner manquant"}));
        };
        if let Err(e) = validate_runner_name(&runner) {
            return Some(json!({"ok": false, "error": e}));
        }
        let Some(prompt) = req_str(req, "prompt").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "prompt manquant"}));
        };
        let background = req
            .get("background")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let verify = req.get("verify").and_then(Value::as_bool).unwrap_or(false);
        if verify && background {
            return Some(json!({
                "ok": false,
                "error": "verify:true exige background:false (tour synchrone)"
            }));
        }
        let mut args = Map::new();
        args.insert("runner".into(), json!(runner));
        args.insert("prompt".into(), json!(prompt));
        args.insert("background".into(), json!(background));
        if verify {
            args.insert("verify".into(), json!(true));
        }
        for k in [
            "agentName",
            "archetype",
            "provider",
            "model",
            "path",
            "sessionId",
            "config",
        ] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        if let Some(ar) = req.get("autoResume").and_then(Value::as_bool) {
            args.insert("autoResume".into(), json!(ar));
        }
        let req_timeout = req
            .get("timeoutMs")
            .and_then(Value::as_u64)
            .unwrap_or(180_000)
            .clamp(5_000, 600_000);

        let run_tool = tools::name(state, &inst, Tool::RunAgent);
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {run_tool} ({runner}, bg={background}) sur {inst}"),
        );
        if background {
            match call_and_unwrap(state, &inst, run_tool, Value::Object(args), 20_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        } else {
            let agent_name = req_str(req, "agentName").map(ToOwned::to_owned);
            let job_id = jobs::start_job(state, "run_agent", &inst, agent_name, &prompt);
            let st = Arc::clone(state);
            let jid = job_id.clone();
            let http_timeout = req_timeout.saturating_add(15_000).clamp(30_000, 615_000);
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let res = call_and_unwrap(&st, &inst, run_tool, Value::Object(args), http_timeout)
                    .map(|(v, _)| v);
                jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
            });
            json!({"ok": true, "job_id": job_id})
        }
    })
}

pub(super) fn do_run_parallel(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(raw_tasks) = req
            .get("tasks")
            .or_else(|| req.get("agents"))
            .and_then(Value::as_array)
            .cloned()
        else {
            return Some(json!({"ok": false, "error": "tasks (tableau) manquant"}));
        };
        if raw_tasks.is_empty() || raw_tasks.len() > 10 {
            return Some(json!({"ok": false, "error": "tasks doit contenir entre 1 et 10 tâches"}));
        }
        let par_tool = tools::name(state, &inst, Tool::RunParallel);
        let is_v030 = par_tool == tools::RUN_AGENT;
        let clean_tasks = match sanitize_parallel_tasks(&raw_tasks, is_v030) {
            Ok(v) => v,
            Err(e) => return Some(json!({"ok": false, "error": e})),
        };
        let wait_all = req.get("waitAll").and_then(Value::as_bool).unwrap_or(true);
        let count = clean_tasks.len();
        let args = if is_v030 {
            json!({
                "tasks": clean_tasks,
                "waitAll": wait_all,
            })
        } else {
            json!({
                "agents": clean_tasks,
                "waitAll": wait_all,
            })
        };
        let job_id = jobs::start_job(
            state,
            "run_parallel",
            &inst,
            None,
            &format!("{count} agents en parallèle"),
        );
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {par_tool} ({count}) sur {inst} ({job_id})"),
        );
        let st = Arc::clone(state);
        let jid = job_id.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = call_and_unwrap(&st, &inst, par_tool, args, 300_000).map(|(v, _)| v);
            jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
        });
        json!({"ok": true, "job_id": job_id})
    })
}

pub(super) fn do_agent_control(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(op) = req_str(req, "op") else {
            return Some(
                json!({"ok": false, "error": "op manquant (status|stream|wait|kill|list)"}),
            );
        };
        if !matches!(op, "status" | "stream" | "wait" | "kill" | "list") {
            return Some(
                json!({"ok": false, "error": "op invalide (status|stream|wait|kill|list attendu)"}),
            );
        }
        let mut args = Map::new();
        args.insert("action".into(), json!(op));
        for k in ["agentName", "runId", "runner", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        let (wait_timeout_ms, rpc_timeout) =
            control_timeouts(op, req.get("timeoutMs").and_then(Value::as_u64));
        if let Some(t) = wait_timeout_ms {
            args.insert("timeoutMs".into(), json!(t));
        }
        if let Some(ts) = req.get("sinceTimestamp").and_then(Value::as_u64) {
            args.insert("sinceTimestamp".into(), json!(ts));
        }
        let ctrl_tool = tools::name(state, inst, Tool::Control);
        match call_and_unwrap(state, inst, ctrl_tool, Value::Object(args), rpc_timeout) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_bridge_action(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(port) = req
            .get("port")
            .and_then(Value::as_u64)
            .filter(|p| (1..=65535).contains(p))
            .map(|p| p as u16)
        else {
            return Some(json!({"ok": false, "error": "port bridge invalide"}));
        };
        let op = req_str(req, "op").unwrap_or("status");
        if op == "send" && !req.get("async").and_then(Value::as_bool).unwrap_or(false) {
            let Some(msg) = req_str(req, "message").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "message bridge requis"}));
            };
            let job_id =
                jobs::start_job(state, "bridge_send", &format!("bridge:{port}"), None, &msg);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] bridge POST /send sur 127.0.0.1:{port} ({job_id})"),
            );
            let st = Arc::clone(state);
            let jid = job_id.clone();
            let payload_owned = req.clone();
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let res = call_bridge_loopback(port, "send", Some(&payload_owned), 120_000);
                jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
            });
            json!({"ok": true, "job_id": job_id})
        } else {
            match call_bridge_loopback(port, op, Some(req), 8_000) {
                Ok(data) => json!({"ok": true, "data": data}),
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
    })
}

pub(super) fn sanitize_parallel_tasks(
    raw: &[Value],
    allow_archetype_verify: bool,
) -> Result<Vec<Value>, String> {
    const COMMON_ALLOWED: &[&str] = &[
        "agentName",
        "autoResume",
        "config",
        "model",
        "path",
        "prompt",
        "provider",
        "runner",
        "sessionId",
        "taskId",
    ];
    let mut out = Vec::with_capacity(raw.len());
    for (idx, item) in raw.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Err(format!("tâche #{} invalide (objet attendu)", idx + 1));
        };
        let runner = obj
            .get("runner")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("tâche #{}: runner manquant", idx + 1))?;
        validate_runner_name(runner).map_err(|e| format!("tâche #{}: {e}", idx + 1))?;
        let prompt = obj
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("tâche #{}: prompt manquant", idx + 1))?;
        let mut clean = Map::new();
        for &k in COMMON_ALLOWED {
            if let Some(v) = obj.get(k) {
                if !v.is_null() {
                    if let Some(s) = v.as_str() {
                        let t = s.trim();
                        if !t.is_empty() {
                            clean.insert(k.to_string(), json!(t));
                        }
                    } else {
                        clean.insert(k.to_string(), v.clone());
                    }
                }
            }
        }
        if allow_archetype_verify {
            if let Some(arch) = obj
                .get("archetype")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clean.insert("archetype".into(), json!(arch));
            }
            if let Some(ver) = obj.get("verify").and_then(Value::as_bool) {
                clean.insert("verify".into(), json!(ver));
            }
        }
        clean.insert("runner".into(), json!(runner));
        clean.insert("prompt".into(), json!(prompt));
        out.push(Value::Object(clean));
    }
    Ok(out)
}
