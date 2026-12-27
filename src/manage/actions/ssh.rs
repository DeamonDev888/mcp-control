use super::*;

pub(super) fn do_ssh_save(state: &Arc<AppState>, req: &Value) -> Value {
    let (ip, user) = match (
        req.get("ip").and_then(|x| x.as_str()),
        req.get("user").and_then(|x| x.as_str()),
    ) {
        (Some(i), Some(u)) if !i.trim().is_empty() && !u.trim().is_empty() => {
            let Some(safe_ip) = probe::ssh_safe(i.trim()) else {
                return json!({"ok": false, "error": "hôte SSH invalide"});
            };
            let Some(safe_user) = probe::ssh_safe(u.trim()) else {
                return json!({"ok": false, "error": "utilisateur SSH invalide"});
            };
            (safe_ip, safe_user)
        }
        _ => return json!({"ok": false, "error": "ip et user requis"}),
    };
    let port_opt = match parse_optional_ssh_port(req) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let key_opt = match parse_optional_ssh_key(req) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let auto_opt = req.get("auto_install_cli").and_then(|x| x.as_bool());
    let mut st = lockv(&state.settings);
    if let Some(h) = st.ssh_hosts.iter_mut().find(|h| h.ip == ip) {
        h.user = user;
        if let Some(p) = port_opt {
            h.port = p;
        }
        if let Some(k) = key_opt {
            h.identity_file = k;
        }
        if let Some(a) = auto_opt {
            h.auto_install_cli = a;
        }
    } else {
        st.ssh_hosts.push(crate::types::SshHost {
            ip,
            user,
            port: port_opt.flatten(),
            identity_file: key_opt.flatten(),
            auto_install_cli: auto_opt.unwrap_or(true),
        });
    }
    drop(st);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(state, "info", "[machines] machine enregistrée");
    json!({"ok": true})
}

pub(super) fn do_ssh_forget(state: &Arc<AppState>, req: &Value) -> Value {
    let ip = req
        .get("ip")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let remove_servers = req
        .get("remove_servers")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let removed = {
        let mut st = lockv(&state.settings);
        let before = st.ssh_hosts.len();
        st.ssh_hosts.retain(|h| h.ip != ip);
        before != st.ssh_hosts.len()
    };
    if !removed {
        return json!({"ok": false, "error": "machine SSH inconnue"});
    }
    let mut removed_servers = 0usize;
    if remove_servers {
        let mut removed_ids = Vec::new();
        {
            let mut srvs = lockv(&state.servers);
            srvs.retain(|s| {
                let on_host = s.via_ssh
                    && matches!(
                        &s.transport,
                        crate::types::Transport::Http { host: Some(h), .. } if h == &ip
                    );
                if on_host {
                    removed_ids.push(s.id.clone());
                }
                !on_host
            });
        }
        removed_servers = removed_ids.len();
        if !removed_ids.is_empty() {
            lockv(&state.settings)
                .server_order
                .retain(|x| !removed_ids.iter().any(|r| r == x));
            save_cache(state);
        }
    }
    clear_ssh_status_one(state, &ip);
    lockv(&state.peers).remove(&ip);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    json!({"ok": true, "removed_servers": removed_servers})
}

pub(super) fn do_ssh_discover(state: &Arc<AppState>, req: &Value) -> Value {
    let ip = req
        .get("ip")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if ip.is_empty() {
        let hosts = lockv(&state.settings).ssh_hosts.clone();
        if hosts.is_empty() {
            return json!({"ok": false, "error": "utilisateur SSH requis (ou enregistre la machine)"});
        }
        let st = state.clone();
        let count = hosts.len();
        std::thread::spawn(move || {
            for h in hosts {
                ssh_discover_host(&st, &h);
            }
        });
        return json!({
            "ok": true,
            "started": true,
            "count": count,
            "note": "découverte SSH lancée sur toutes les machines — vois le journal, l'état se recharge"
        });
    }
    let host_cfg = match resolve_ssh_host_from_req(state, req, ip, false) {
        Ok(c) => c,
        Err(err_json) => return err_json,
    };
    // l'action peut prendre ~30 s (netstat distant + sonde des ports) :
    // on la détache pour ne pas bloquer le serveur HTTP, l'UI suit via
    // le journal et un rechargement d'état.
    let st = state.clone();
    std::thread::spawn(move || {
        ssh_discover_host(&st, &host_cfg);
    });
    json!({"ok": true, "started": true, "note": "découverte SSH lancée — vois le journal, l'état se recharge"})
}

pub(super) fn do_ssh_bootstrap(state: &Arc<AppState>, req: &Value) -> Value {
    let ip = req
        .get("ip")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if ip.is_empty() {
        return json!({"ok": false, "error": "ip requise"});
    }
    let force_update = req.get("update").and_then(Value::as_bool).unwrap_or(false);
    let host_cfg = match resolve_ssh_host_from_req(state, req, ip, true) {
        Ok(c) => c,
        Err(err_json) => return err_json,
    };
    let st = state.clone();
    std::thread::spawn(move || {
        ssh_bootstrap_opts(&st, &host_cfg, true, force_update);
    });
    json!({
        "ok": true,
        "started": true,
        "update": force_update,
        "note": if force_update {
            "mise à jour CLI SSH lancée — vois le journal, l'état se recharge"
        } else {
            "bootstrap CLI SSH lancé — vois le journal, l'état se recharge"
        }
    })
}

pub(super) fn do_ssh_test(state: &Arc<AppState>, req: &Value) -> Value {
    let ip = req
        .get("ip")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if ip.is_empty() {
        return json!({"ok": false, "error": "ip requise"});
    }
    let Some(safe_ip) = probe::ssh_safe(&ip) else {
        return json!({"ok": false, "error": "hôte SSH invalide"});
    };
    let host_cfg = match resolve_ssh_host_from_req(state, req, safe_ip, false) {
        Ok(c) => c,
        Err(err_json) => return err_json,
    };
    ssh_test_host(state, &host_cfg)
}

pub(super) fn do_ssh_cli_control(state: &Arc<AppState>, req: &Value) -> Value {
    let ip = req
        .get("ip")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if ip.is_empty() {
        return json!({"ok": false, "error": "ip requise"});
    }
    let op = req
        .get("op")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if op.is_empty() {
        return json!({"ok": false, "error": "op requise (start | restart | stop | dedup)"});
    }
    let host_cfg = match resolve_ssh_host_from_req(state, req, ip, false) {
        Ok(c) => c,
        Err(err_json) => return err_json,
    };
    ssh_cli_control(state, &host_cfg, &op)
}

pub(super) fn do_server_auth_env(state: &Arc<AppState>, req: &Value) -> Value {
    let sid = match req.get("id").and_then(|x| x.as_str()) {
        Some(x) if !x.is_empty() => x.to_string(),
        _ => return json!({"ok": false, "error": "id manquant"}),
    };
    let enable = req.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    let ident = {
        let st = lockv(&state.settings);
        st.auth
            .server
            .as_ref()
            .map(|i| (i.keyid.clone(), i.public_key.clone()))
    };
    let Some((srv_keyid, srv_pub)) = ident else {
        return json!({"ok": false, "error": "identité Ed25519 de MCP Control indisponible"});
    };
    let keys_to_manage = ["MCC_AUTH_KEYID", "MCC_AUTH_PUBKEY", "LITEMCP_TRUSTED_KEYS"];
    let mut found = false;
    let mut updated_any = false;
    {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
            found = true;
            let auth_st = crate::auth::net::server_auth_status(s);
            let trusted_val = match (auth_st.keyid.as_deref(), auth_st.public_key.as_deref()) {
                (Some(ck), Some(cp)) => format!("{srv_keyid}={srv_pub},{ck}={cp}"),
                _ => format!("{srv_keyid}={srv_pub}"),
            };
            let apply_env = |env: &mut Vec<(String, String)>| {
                env.retain(|(k, _)| !keys_to_manage.contains(&k.as_str()));
                if enable {
                    env.push(("MCC_AUTH_KEYID".into(), srv_keyid.clone()));
                    env.push(("MCC_AUTH_PUBKEY".into(), srv_pub.clone()));
                    env.push(("LITEMCP_TRUSTED_KEYS".into(), trusted_val.clone()));
                }
            };
            if let Some(ref mut sc) = s.start_cmd {
                apply_env(&mut sc.env);
                updated_any = true;
            }
            if let Transport::Stdio { ref mut env, .. } = s.transport {
                apply_env(env);
                updated_any = true;
            }
        }
    }
    if !found {
        return json!({"ok": false, "error": "serveur inconnu"});
    }
    if !updated_any {
        return json!({
            "ok": false,
            "error": "ce serveur n'a pas de commande locale gérée (utilise « Copier l'identité Ed25519 »)"
        });
    }
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": e});
    }
    add_log(
        state,
        "info",
        &format!(
            "[auth] variables d'identité Ed25519 {} pour {sid}",
            if enable { "activées" } else { "retirées" }
        ),
    );
    json!({"ok": true, "id": sid, "enabled": enable})
}
