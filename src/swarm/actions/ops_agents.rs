use super::*;

pub(super) fn do_create_agent(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let prompt = req_str(req, "prompt");
        let template = req_str(req, "template");
        if prompt.is_none() && template.is_none() {
            return Some(json!({"ok": false, "error": "prompt ou template requis"}));
        }
        // Un runner générique (gemini, opencode, runners/<nom>.json…) n'a ni profil,
        // ni résidence, ni pairs : swarm-control refuse d'en créer l'agent. On le dit
        // ici, avant l'appel, plutôt que de laisser remonter son refus.
        if let Some(r) = req_str(req, "runner") {
            if !NATIVE_RUNNERS.contains(&r) {
                return Some(json!({
                    "ok": false,
                    "error": format!(
                        "runner « {r} » : create_agent n'accepte que les runners natifs \
                         (claude, hermes, antigravity, autoclaw) ; un runner générique \
                         se lance par run_agent, sans profil ni résidence"
                    )
                }));
            }
        }
        let wanted_class = normalize_swarm_class(req_str(req, "class"));
        let mut args = Map::new();
        args.insert("name".into(), json!(name));
        if let Some(p) = prompt {
            args.insert("prompt".into(), json!(p));
        }
        if let Some(t) = template {
            args.insert("template".into(), json!(t));
        }
        let create_tool = tools::name(state, inst, Tool::CreateAgent);
        let req_runner = req_str(req, "runner");
        let is_autoclaw_req = req_runner == Some("autoclaw");
        let wanted_resident = !is_autoclaw_req
            && req
                .get("resident")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let mut agy_env = Map::new();
        for (req_k, env_k) in [
            ("agyEffort", "AGY_EFFORT"),
            ("agyMode", "AGY_MODE"),
            ("agyAccount", "AGY_ACCOUNT"),
            ("agyAgent", "AGY_AGENT"),
            ("agyProject", "AGY_PROJECT"),
            ("agyPrintTimeout", "AGY_PRINT_TIMEOUT"),
            ("agyJsonSchema", "AGY_JSON_SCHEMA"),
            ("agyAddDirs", "AGY_ADD_DIRS"),
        ] {
            if let Some(v) = req_str(req, req_k) {
                agy_env.insert(env_k.into(), json!(v));
            }
        }
        if req.get("agySandbox").and_then(Value::as_bool) == Some(true) {
            agy_env.insert("AGY_SANDBOX".into(), json!("1"));
        }
        if req.get("agySkipPermissions").and_then(Value::as_bool) == Some(false) {
            agy_env.insert("AGY_SKIP_PERMISSIONS".into(), json!("0"));
        }
        if req.get("agyDisableSlash").and_then(Value::as_bool) == Some(true) {
            agy_env.insert("AGY_DISABLE_SLASH_COMMANDS".into(), json!("1"));
        }
        if req.get("agyRemoteAgent").and_then(Value::as_bool) == Some(true) {
            agy_env.insert("AGY_REMOTE_AGENT".into(), json!("1"));
        }
        if req.get("agyRemoteControl").and_then(Value::as_bool) == Some(true) {
            agy_env.insert("AGY_REMOTE_CONTROL".into(), json!("1"));
        }
        let mut oc_env = Map::new();
        for (req_k, env_k) in [
            ("ocVariant", "OPENCODE_VARIANT"),
            ("ocAgent", "OPENCODE_AGENT"),
            ("ocFallbackModels", "OPENCODE_FALLBACK_MODELS"),
            ("ocAttach", "OPENCODE_ATTACH"),
            ("ocTitle", "OPENCODE_TITLE"),
        ] {
            if let Some(v) = req_str(req, req_k) {
                oc_env.insert(env_k.into(), json!(v));
            }
        }
        if req.get("ocAutoApprove").and_then(Value::as_bool) == Some(false) {
            oc_env.insert("OPENCODE_AUTO_APPROVE".into(), json!("0"));
        }
        let has_post_create_cfg = req_str(req, "skill").is_some()
            || ((req_runner.is_none() || req_runner == Some("antigravity")) && !agy_env.is_empty())
            || (req_runner == Some("opencode") && !oc_env.is_empty());
        let defer_resident = wanted_resident && has_post_create_cfg;

        for k in [
            "runner",
            "model",
            "provider",
            "copyEnvFrom",
            "cloneFrom",
            "config",
        ] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        if let Some(am) = req_str(req, "authMode") {
            if server_tool_accepts_prop(state, inst, create_tool, "authMode") {
                args.insert("authMode".into(), json!(am));
            }
        }
        if is_autoclaw_req {
            args.insert("resident".into(), json!(false));
        } else {
            for k in ["resident", "executable", "unit"] {
                if let Some(b) = req.get(k).and_then(Value::as_bool) {
                    let val = if k == "resident" && defer_resident {
                        false
                    } else {
                        b
                    };
                    args.insert(k.into(), json!(val));
                }
            }
        }
        // Envoyer `class` uniquement si l'instance cible l'accepte dans son schéma `.strict()`.
        if let Some(ref cls) = wanted_class {
            if server_tool_accepts_prop(state, inst, create_tool, "class") {
                args.insert("class".into(), json!(cls));
            }
        }
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {create_tool} '{name}' sur {inst}"),
        );
        match call_and_unwrap(state, inst, create_tool, Value::Object(args), 25_000) {
            Ok((mut data, elapsed_ms)) => {
                invalidate_templates_cache(inst);
                let runner_owned = req_runner
                    .map(String::from)
                    .or_else(|| data.get("runner").and_then(Value::as_str).map(String::from));
                let runner_str = runner_owned.as_deref();
                let req_config = req_str(req, "config");
                let cfg_tool = tools::name(state, inst, Tool::ConfigSet);
                if let Some(skill_md) = req_str(req, "skill") {
                    let mut cfg_args = Map::new();
                    if cfg_tool == tools::AGENT_CONFIG {
                        cfg_args.insert("action".into(), json!("set"));
                    }
                    cfg_args.insert("name".into(), json!(name));
                    if let Some(r) = runner_str {
                        cfg_args.insert("runner".into(), json!(r));
                    }
                    if let Some(c) = req_config {
                        cfg_args.insert("config".into(), json!(c));
                    }
                    cfg_args.insert("file".into(), json!("skill.md"));
                    cfg_args.insert("content".into(), json!(skill_md));
                    if let Err(e) =
                        call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                    {
                        if let Some(obj) = data.as_object_mut() {
                            obj.insert("skillError".into(), json!(e));
                        }
                    }
                }
                if runner_str == Some("antigravity") && !agy_env.is_empty() {
                    let mut cfg_args = Map::new();
                    if cfg_tool == tools::AGENT_CONFIG {
                        cfg_args.insert("action".into(), json!("set"));
                    }
                    cfg_args.insert("name".into(), json!(name));
                    cfg_args.insert("runner".into(), json!("antigravity"));
                    if let Some(c) = req_config {
                        cfg_args.insert("config".into(), json!(c));
                    }
                    cfg_args.insert("env".into(), Value::Object(agy_env));
                    if let Err(e) =
                        call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                    {
                        if let Some(obj) = data.as_object_mut() {
                            obj.insert("profileError".into(), json!(e));
                        }
                    }
                }
                if runner_str == Some("opencode") && !oc_env.is_empty() {
                    let mut cfg_args = Map::new();
                    if cfg_tool == tools::AGENT_CONFIG {
                        cfg_args.insert("action".into(), json!("set"));
                    }
                    cfg_args.insert("name".into(), json!(name));
                    cfg_args.insert("runner".into(), json!("opencode"));
                    if let Some(c) = req_config {
                        cfg_args.insert("config".into(), json!(c));
                    }
                    cfg_args.insert("env".into(), Value::Object(oc_env));
                    if let Err(e) =
                        call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                    {
                        if let Some(obj) = data.as_object_mut() {
                            obj.insert("profileError".into(), json!(e));
                        }
                    }
                }
                if runner_str == Some("autoclaw") {
                    if let Some(ac_mode) = req_str(req, "autoclawMode") {
                        let mut cfg_args = Map::new();
                        if cfg_tool == tools::AGENT_CONFIG {
                            cfg_args.insert("action".into(), json!("set"));
                        }
                        cfg_args.insert("name".into(), json!(name));
                        cfg_args.insert("runner".into(), json!("autoclaw"));
                        if let Some(c) = req_config {
                            cfg_args.insert("config".into(), json!(c));
                        }
                        cfg_args.insert("mode".into(), json!(ac_mode));
                        if let Err(e) =
                            call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                        {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("profileError".into(), json!(e));
                            }
                        }
                    }
                    crate::swarm::autoclaw::invalidate_cache();
                }
                if defer_resident {
                    let res_tool = tools::name(state, inst, Tool::ResidentStart);
                    let mut res_args = Map::new();
                    if res_tool == tools::AGENT_RESIDENT {
                        res_args.insert("action".into(), json!("start"));
                    }
                    res_args.insert("name".into(), json!(name));
                    if let Some(r) = runner_str {
                        res_args.insert("runner".into(), json!(r));
                    }
                    if let Some(c) = req_config {
                        res_args.insert("config".into(), json!(c));
                    }
                    match call_and_unwrap(state, inst, res_tool, Value::Object(res_args), 20_000) {
                        Ok((res_data, _)) => {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("resident".into(), res_data);
                            }
                        }
                        Err(e) => {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("residentError".into(), json!(e));
                            }
                        }
                    }
                }
                let effective_cls = wanted_class.or_else(|| {
                    normalize_swarm_class(
                        data.get("class")
                            .or_else(|| data.get("template").and_then(|t| t.get("class")))
                            .and_then(Value::as_str),
                    )
                });
                if let Some(ref cls) = effective_cls {
                    set_agent_class_by_name(state, name, Some(cls));
                }
                let followed_id = data.get("resident").and_then(|r| {
                    let url = r.get("url")?.as_str()?;
                    let lbl = r.get("name").and_then(Value::as_str);
                    auto_follow_resident_url(state, inst, url, name, lbl, effective_cls.as_deref())
                });
                json!({
                    "ok": true,
                    "data": data,
                    "elapsed_ms": elapsed_ms,
                    "followed_id": followed_id,
                })
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_delete_agent(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let mut args = Map::new();
        args.insert("name".into(), json!(name));
        for k in ["runner", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        let del_tool = tools::name(state, inst, Tool::DeleteAgent);
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {del_tool} '{name}' sur {inst}"),
        );
        let first = call_and_unwrap(state, inst, del_tool, Value::Object(args.clone()), 15_000);
        let outcome = match first {
            Err(ref e)
                if e.contains("résident")
                    || e.contains(tools::AGENT_RESIDENT)
                    || e.contains(tools::AGENT_STOP) =>
            {
                let stop_tool = tools::name(state, inst, Tool::ResidentStop);
                let mut stop_args = args.clone();
                if stop_tool == tools::AGENT_RESIDENT {
                    stop_args.insert("action".into(), json!("stop"));
                }
                let _ = call_and_unwrap(state, inst, stop_tool, Value::Object(stop_args), 15_000);
                call_and_unwrap(state, inst, del_tool, Value::Object(args), 15_000)
            }
            other => other,
        };
        match outcome {
            Ok((data, elapsed_ms)) => {
                set_agent_class_by_name(state, name, None);
                // Si un serveur résident suivi sur la MÊME machine correspondait à cet agent supprimé, le retirer proprement.
                let (inst_host, _) = instance_host_scope(state, inst);
                let stale_ids: Vec<String> = {
                    let servers = lockv(&state.servers);
                    servers
                        .iter()
                        .filter_map(|s| {
                            let m = detect_server(s)?;
                            let (sh, _) = server_host_scope(s);
                            if sh == inst_host
                                && m.kind == SwarmKind::Resident
                                && m.agent
                                    .as_deref()
                                    .is_some_and(|a| a.eq_ignore_ascii_case(name))
                            {
                                Some(s.id.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                for sid in &stale_ids {
                    let _ = manage::handle_action(
                        state,
                        &json!({"action": "remove", "id": sid}).to_string(),
                    );
                }
                json!({
                    "ok": true,
                    "data": data,
                    "elapsed_ms": elapsed_ms,
                    "removed_residents": stale_ids,
                })
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_get_configs(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let cfg_tool = tools::name(state, inst, Tool::ConfigGet);
        let mut args = Map::new();
        if cfg_tool == tools::AGENT_CONFIG {
            args.insert("action".into(), json!("get"));
        }
        args.insert("name".into(), json!(name));
        for k in ["runner", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        match call_and_unwrap(state, inst, cfg_tool, Value::Object(args), 10_000) {
            Ok((data, elapsed_ms)) => {
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_update_config(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let cfg_tool = tools::name(state, inst, Tool::ConfigSet);
        let mut args = Map::new();
        if cfg_tool == tools::AGENT_CONFIG {
            args.insert("action".into(), json!("set"));
        }
        args.insert("name".into(), json!(name));
        for k in ["runner", "model", "prompt", "mode", "file", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        for k in ["provider", "authMode"] {
            if let Some(v) = req_str(req, k) {
                if server_tool_accepts_prop(state, inst, cfg_tool, k) {
                    args.insert(k.into(), json!(v));
                }
            }
        }
        if let Some(v) = req.get("content").and_then(Value::as_str) {
            args.insert("content".into(), json!(v));
        }
        if args.contains_key("file") != args.contains_key("content") {
            return Some(json!({
                "ok": false,
                "error": "file et content doivent être fournis ensemble"
            }));
        }
        let class_arg = req.get("class").and_then(Value::as_str);
        if let Some(cls) = class_arg {
            if server_tool_accepts_prop(state, inst, cfg_tool, "class") {
                args.insert("class".into(), json!(cls));
            }
        }
        if let Some(arr) = req.get("mcpServers").and_then(Value::as_array) {
            args.insert("mcpServers".into(), Value::Array(arr.clone()));
        }
        if let Some(obj) = req.get("env").and_then(Value::as_object) {
            args.insert("env".into(), Value::Object(obj.clone()));
        }
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {cfg_tool} '{name}' sur {inst}"),
        );
        match call_and_unwrap(state, inst, cfg_tool, Value::Object(args), 15_000) {
            Ok((data, elapsed_ms)) => {
                if let Some(cls) = class_arg {
                    let trimmed = cls.trim();
                    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
                        set_agent_class_by_name(state, name, None);
                    } else if let Some(norm) = normalize_swarm_class(Some(trimmed)) {
                        set_agent_class_by_name(state, name, Some(&norm));
                    }
                }
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_agent_start(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let res_tool = tools::name(state, inst, Tool::ResidentStart);
        let mut args = Map::new();
        if res_tool == tools::AGENT_RESIDENT {
            args.insert("action".into(), json!("start"));
        }
        args.insert("name".into(), json!(name));
        for k in ["runner", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {res_tool} start '{name}' sur {inst}"),
        );
        match call_and_unwrap(state, inst, res_tool, Value::Object(args), 20_000) {
            Ok((data, elapsed_ms)) => {
                let saved_cls = snapshot_swarm_classes(state)
                    .get(&agent_class_key(name))
                    .cloned();
                let followed_id = if req.get("follow").and_then(Value::as_bool).unwrap_or(false) {
                    data.get("url").and_then(Value::as_str).and_then(|url| {
                        auto_follow_resident_url(
                            state,
                            inst,
                            url,
                            name,
                            data.get("name").and_then(Value::as_str),
                            saved_cls.as_deref(),
                        )
                    })
                } else {
                    None
                };
                json!({
                    "ok": true,
                    "data": data,
                    "elapsed_ms": elapsed_ms,
                    "followed_id": followed_id,
                })
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_agent_stop(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        let Some(name) = req_str(req, "name") else {
            return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
        };
        let res_tool = tools::name(state, inst, Tool::ResidentStop);
        let mut args = Map::new();
        if res_tool == tools::AGENT_RESIDENT {
            args.insert("action".into(), json!("stop"));
        }
        args.insert("name".into(), json!(name));
        for k in ["runner", "config"] {
            if let Some(v) = req_str(req, k) {
                args.insert(k.into(), json!(v));
            }
        }
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {res_tool} stop '{name}' sur {inst}"),
        );
        match call_and_unwrap(state, inst, res_tool, Value::Object(args), 15_000) {
            Ok((data, elapsed_ms)) => {
                let (inst_host, _) = instance_host_scope(state, inst);
                let matching_ids: Vec<String> = {
                    let servers = lockv(&state.servers);
                    servers
                        .iter()
                        .filter_map(|s| {
                            let m = detect_server(s)?;
                            let (sh, _) = server_host_scope(s);
                            if sh == inst_host
                                && m.kind == SwarmKind::Resident
                                && m.agent
                                    .as_deref()
                                    .is_some_and(|a| a.eq_ignore_ascii_case(name))
                            {
                                Some(s.id.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                for sid in &matching_ids {
                    let _ = manage::handle_action(
                        state,
                        &json!({"action": "refresh", "id": sid}).to_string(),
                    );
                }
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}

pub(super) fn do_set_agent_class(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let cls_raw = req.get("class").and_then(Value::as_str).map(str::trim);
        let clear = cls_raw.is_none_or(|s| s.is_empty() || s == "auto");
        let valid = if clear {
            None
        } else {
            let Some(c) = normalize_swarm_class(cls_raw) else {
                return Some(json!({"ok": false, "error": "classe d'agent invalide"}));
            };
            Some(c)
        };
        let agent = req_str(req, "agent").map(ToOwned::to_owned);
        let sid = req_str(req, "server_id").map(ToOwned::to_owned);
        if agent.is_none() && sid.is_none() {
            return Some(json!({"ok": false, "error": "agent ou server_id requis"}));
        }
        let mut target_agent = agent.clone();
        if let Some(ref ag) = agent {
            set_agent_class_by_name(state, ag, valid.as_deref());
        }
        if let Some(ref id) = sid {
            set_swarm_class(state, id, valid.as_deref());
            if target_agent.is_none() {
                let inferred = {
                    let servers = lockv(&state.servers);
                    servers
                        .iter()
                        .find(|s| &s.id == id)
                        .and_then(|s| detect_server(s).and_then(|m| m.agent))
                };
                if let Some(ag) = inferred {
                    set_agent_class_by_name(state, &ag, valid.as_deref());
                    target_agent = Some(ag);
                }
            }
        }
        if let Some(ref ag_name) = target_agent {
            let runner_arg = req_str(req, "runner");
            let inst_id = req_str(req, "instance_id")
                .map(ToOwned::to_owned)
                .or_else(|| {
                    let servers = lockv(&state.servers);
                    servers.iter().find_map(|s| {
                        let m = detect_server(s)?;
                        if s.state == SState::Up && m.kind == SwarmKind::Instance {
                            Some(s.id.clone())
                        } else {
                            None
                        }
                    })
                });
            if let Some(ref iid) = inst_id {
                let cfg_tool = tools::name(state, iid, Tool::ConfigSet);
                if server_tool_accepts_prop(state, iid, cfg_tool, "class") {
                    let mut cfg_args = json!({
                        "name": ag_name,
                        "class": valid.as_deref().unwrap_or("auto"),
                    });
                    if let Some(r) = runner_arg {
                        if server_tool_accepts_prop(state, iid, cfg_tool, "runner") {
                            cfg_args["runner"] = json!(r);
                        }
                    }
                    if cfg_tool == tools::AGENT_CONFIG {
                        cfg_args["action"] = json!("set");
                    }
                    let _ = call_and_unwrap(state, iid, cfg_tool, cfg_args, 8_000);
                }
            }
        }
        json!({"ok": true, "class": valid})
    })
}

pub(super) fn do_list_templates(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        let Some(inst) = req_str(req, "instance_id") else {
            return Some(json!({"ok": false, "error": "instance_id manquant"}));
        };
        if let Some(cfg) = req_str(req, "config") {
            let tpl_tool = tools::name(state, inst, Tool::Templates);
            let tpl_args = if tpl_tool == tools::LIST_AGENTS {
                json!({"templates": true, "config": cfg})
            } else {
                json!({"config": cfg})
            };
            match call_and_unwrap(state, inst, tpl_tool, tpl_args, 10_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        } else {
            match cached_list_templates(state, inst, None, true) {
                Ok((templates, elapsed_ms)) => {
                    let count = templates.len();
                    json!({
                        "ok": true,
                        "data": {"count": count, "templates": templates},
                        "elapsed_ms": elapsed_ms,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
    })
}
