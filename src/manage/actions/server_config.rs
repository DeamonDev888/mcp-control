use super::*;

pub(super) fn do_set_http_config(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let store_id = id.strip_prefix("store-").unwrap_or(&id).to_string();
    let spec = find_http_store_spec(&store_id);
    let current = {
        let servers = lockv(&state.servers);
        let Some(srv) = servers.iter().find(|s| s.id == id) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        if srv.origin == Origin::Seed {
            return json!({"ok": false, "error": "serveur seed non modifiable"});
        }
        match &srv.transport {
            Transport::Http {
                host,
                port,
                path,
                tls,
                headers,
            } => {
                let scheme = if *tls { "https" } else { "http" };
                let h = host
                    .as_deref()
                    .or(srv.bound_host.as_deref())
                    .unwrap_or("127.0.0.1");
                (
                    format!("{scheme}://{h}:{port}{path}"),
                    headers.clone(),
                    false,
                )
            }
            Transport::Stdio { .. } => {
                if let Some(http_spec) = spec {
                    (http_spec.default_url.to_string(), Vec::new(), true)
                } else {
                    return json!({"ok": false, "error": "set_http_config : réservé aux serveurs HTTP/HTTPS"});
                }
            }
        }
    };
    let auth_header = spec.map(|s| s.auth_header).unwrap_or("Authorization");
    let auth_prefix = spec.map(|s| s.auth_prefix).unwrap_or("Bearer ");
    let ResolvedHttpEndpoint {
        host,
        port,
        path,
        tls,
        mut headers,
        has_explicit_auth,
    } = match resolve_http_endpoint_config(&current.0, &store_id, auth_header, auth_prefix, req) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    if !has_explicit_auth && headers.is_empty() {
        headers = current.1;
    }
    if current.2 {
        if let Some((pid_lance, vivant)) = processus_lance(state, &id) {
            if vivant {
                probe::kill_tree(pid_lance);
            }
        }
        lockv(&state.children).remove(&id);
        lockv(&state.spawning).remove(&id);
    }
    let upgraded_version = if current.2 {
        find_store_item(&store_id)
            .filter(|it| !it.version.is_empty())
            .map(|it| it.version.to_string())
    } else {
        None
    };
    {
        let mut servers = lockv(&state.servers);
        let Some(srv) = servers.iter_mut().find(|s| s.id == id) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        srv.transport = Transport::Http {
            host: Some(host),
            port,
            path,
            tls,
            headers,
        };
        if current.2 {
            srv.start_cmd = None;
            srv.pid = None;
            if let Some(v) = upgraded_version {
                srv.version = Some(v);
            }
        }
        srv.bound_host = None;
        srv.state = SState::Down;
        srv.last_error = Some("reconfiguration en cours…".to_string());
    }
    reset_spawn_retry(state, &id);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[http] {} : {id}",
            if current.2 {
                "connecteur migré vers HTTPS natif"
            } else {
                "configuration mise à jour"
            }
        ),
    );
    #[cfg(not(test))]
    cycle_via_pool(state, std::slice::from_ref(&id));
    json!({"ok": true, "id": id, "upgraded": current.2})
}

pub(super) fn do_set_env(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let is_valid_env_key = |k: &str| -> bool {
        !k.is_empty()
            && k.len() <= 128
            && !k
                .chars()
                .any(|c| c.is_whitespace() || c == '=' || c.is_control() || c == '\0')
    };
    let is_valid_env_val =
        |v: &str| -> bool { !v.chars().any(|c| c == '\0' || c == '\r' || c == '\n') };
    let mut updates: Vec<(String, String)> = Vec::new();
    let mut push_update = |raw_k: &str, raw_v: &str| -> Result<(), String> {
        let k = raw_k.trim();
        let v = raw_v.trim();
        if !is_valid_env_key(k) {
            return Err(format!("nom de variable invalide : « {k} »"));
        }
        if v.is_empty() {
            return Ok(());
        }
        if !is_valid_env_val(v) {
            return Err(format!("valeur invalide pour {k} (CR/LF/NUL interdits)"));
        }
        if let Some(pos) = updates.iter().position(|(ek, _)| ek == k) {
            updates[pos].1 = v.to_string();
        } else {
            updates.push((k.to_string(), v.to_string()));
        }
        Ok(())
    };
    if let Some(obj) = req.get("env").and_then(Value::as_object) {
        for (k, v) in obj {
            // Une valeur ignorée en silence laisserait croire qu'elle est enregistrée.
            let Some(vs) = v.as_str() else {
                return json!({"ok": false, "error": format!("valeur invalide pour {k} (texte attendu)")});
            };
            if let Err(e) = push_update(k, vs) {
                return json!({"ok": false, "error": e});
            }
        }
    }
    if let Some(raw) = req.get("raw").and_then(Value::as_str) {
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return json!({"ok": false, "error": "ligne env invalide (format CLÉ=valeur attendu)"});
            };
            if let Err(e) = push_update(k, v) {
                return json!({"ok": false, "error": e});
            }
        }
    }
    let mut unset: Vec<String> = Vec::new();
    match req.get("unset") {
        None | Some(Value::Null) => {}
        Some(Value::Array(arr)) => {
            for x in arr {
                // Nom comparé tel quel : un nom importé peut contenir une espace,
                // et doit rester supprimable.
                match x.as_str().filter(|k| !k.is_empty()) {
                    Some(k) => unset.push(k.to_string()),
                    None => {
                        return json!({"ok": false, "error": "unset : nom de variable invalide"});
                    }
                }
            }
        }
        Some(_) => return json!({"ok": false, "error": "unset : liste de noms attendue"}),
    }
    if updates.is_empty() && unset.is_empty() {
        return json!({"ok": false, "error": "aucune variable d'environnement fournie"});
    }
    {
        let servers = lockv(&state.servers);
        let Some(srv) = servers.iter().find(|s| s.id == id) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        if srv.origin == Origin::Seed {
            return json!({"ok": false, "error": "serveur seed non modifiable"});
        }
        // Refus AVANT d'arrêter le process : sans commande de lancement, il n'y a
        // aucun environnement à modifier.
        if matches!(srv.transport, Transport::Http { .. }) && srv.start_cmd.is_none() {
            return json!({"ok": false, "error": "ce serveur n'a pas de commande de lancement : aucune variable à modifier"});
        }
    }
    if let Some((sh, _port, Some(pid), os_hint)) = ssh_server_context(state, &id) {
        let target = probe::SshTarget::from_host(&sh);
        let _ = probe::ssh_kill_pids(&target, os_hint.as_deref(), &[pid], false);
    } else if let Some((pid_lance, vivant)) = processus_lance(state, &id) {
        if vivant {
            probe::kill_tree(pid_lance);
        }
    }
    lockv(&state.children).remove(&id);
    lockv(&state.spawning).remove(&id);
    let merge_env = |target: &mut Vec<(String, String)>| {
        if !unset.is_empty() {
            target.retain(|(k, _)| !unset.iter().any(|u| u == k));
        }
        for (k, v) in &updates {
            if let Some(pos) = target.iter().position(|(ek, _)| ek == k) {
                target[pos].1 = v.clone();
            } else {
                target.push((k.clone(), v.clone()));
            }
        }
    };
    let env_names_out = {
        let mut servers = lockv(&state.servers);
        let Some(srv) = servers.iter_mut().find(|s| s.id == id) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        if let Transport::Stdio { ref mut env, .. } = srv.transport {
            merge_env(env);
        }
        if let Some(ref mut sc) = srv.start_cmd {
            merge_env(&mut sc.env);
        }
        srv.pid = None;
        srv.state = SState::Down;
        srv.last_error = Some("redémarrage avec les nouveaux identifiants…".to_string());
        match &srv.transport {
            Transport::Stdio { env, .. } => crate::types::env_names(env),
            _ => srv
                .start_cmd
                .as_ref()
                .map(|c| crate::types::env_names(&c.env))
                .unwrap_or_default(),
        }
    };
    reset_spawn_retry(state, &id);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    let total_changed = updates.len() + unset.len();
    add_log(
        state,
        "info",
        &format!("[env] variables mises à jour : {id} ({total_changed} clé(s))"),
    );
    #[cfg(not(test))]
    cycle_via_pool(state, std::slice::from_ref(&id));
    json!({"ok": true, "id": id, "env_names": env_names_out})
}

pub(super) fn do_call_tool(state: &Arc<AppState>, req: &Value) -> Value {
    let sid = match req.get("id").and_then(|x| x.as_str()) {
        Some(x) if !x.is_empty() => x.to_string(),
        _ => return json!({"ok": false, "error": "id manquant"}),
    };
    let tool = match req.get("tool").and_then(|x| x.as_str()) {
        Some(x) if !x.is_empty() => x.to_string(),
        _ => return json!({"ok": false, "error": "tool manquant"}),
    };
    let arguments = match req.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => {
            return json!({"ok": false, "error": "arguments doit être un objet JSON"});
        }
    };
    let target = {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == sid) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        if s.state != SState::Up {
            return json!({"ok": false, "error": "serveur hors ligne (UP requis)"});
        }
        if s.tools_disabled.iter().any(|t| t == &tool) {
            return json!({"ok": false, "error": "outil désactivé"});
        }
        match &s.transport {
            Transport::Http {
                host,
                port,
                path,
                tls,
                headers,
            } => {
                let h = s
                    .bound_host
                    .as_deref()
                    .or(host.as_deref())
                    .unwrap_or("127.0.0.1")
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
                    return json!({"ok": false, "error": "serveur stdio SSH non supporté"});
                }
                (None, true)
            }
        }
    };
    let timeout_ms: u64 = 15_000;
    add_log(state, "info", &format!("[ui] call_tool {sid}.{tool}"));
    let res = if let Some((host, port, path, tls, headers, proto, via_ssh)) = target.0 {
        if via_ssh {
            let sh = lockv(&state.settings)
                .ssh_hosts
                .iter()
                .find(|x| x.ip == host)
                .cloned();
            match sh {
                Some(cfg) => probe::ssh_call_tool_opts(
                    &probe::SshTarget::from_host(&cfg),
                    port,
                    &path,
                    proto.as_deref(),
                    &tool,
                    arguments,
                    15,
                    tls,
                    &headers,
                ),
                None => {
                    Err("machine SSH non enregistrée — réenregistre-la dans Machines".to_string())
                }
            }
        } else {
            probe::call_http_tool_with_opts(
                &host,
                port,
                &path,
                proto.as_deref(),
                &tool,
                arguments,
                timeout_ms,
                tls,
                &headers,
            )
        }
    } else {
        let rpc = lockv(&state.children).get(&sid).and_then(|h| h.rpc.clone());
        match rpc {
            Some(rpc) => probe::call_stdio_tool(&rpc, &tool, arguments, timeout_ms),
            None => Err("pont stdio hybride non prêt — redémarrez ou sondez le serveur".into()),
        }
    };
    match res {
        Ok((res, elapsed_ms)) => {
            json!({"ok": true, "result": res, "elapsed_ms": elapsed_ms})
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}
