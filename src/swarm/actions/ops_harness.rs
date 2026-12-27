use super::*;

pub(super) fn do_harness_action(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        // Cible distante SSH : transfère l'action complète vers le moteur `mcp-control`
        // de l'hôte distant afin de lire SES propres versions, profils et identifiants.
        if let Some(remote_host) = req_str(req, "host")
            .map(str::trim)
            .filter(|h| !h.is_empty() && *h != "local" && !crate::is_loopback_bind(h))
        {
            #[cfg(not(test))]
            {
                return Some(crate::manage::ssh_remote_action(state, remote_host, req));
            }
            #[cfg(test)]
            {
                return Some(json!({
                    "ok": true,
                    "host": remote_host,
                    "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                    "autoclaw": crate::swarm::harnesses::attach_update_info("autoclaw", crate::swarm::autoclaw::probe_meta()),
                    "hermes": crate::swarm::harnesses::probe_hermes_meta(),
                    "claude": crate::swarm::harnesses::probe_claude_meta(),
                    "opencode": crate::swarm::harnesses::probe_opencode_meta(),
                    "grokbot": crate::swarm::harnesses::probe_grokbot_meta(),
                }));
            }
        }
        let op = req_str(req, "op").unwrap_or("refresh").to_ascii_lowercase();
        let harness = req_str(req, "harness")
            .unwrap_or("all")
            .to_ascii_lowercase();
        match op.as_str() {
            "refresh" => {
                if harness == "all" || harness == "antigravity" {
                    let _ = refresh_antigravity_meta();
                }
                crate::swarm::harnesses::invalidate_cache(&harness);
                json!({
                    "ok": true,
                    "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                    "autoclaw": crate::swarm::harnesses::attach_update_info("autoclaw", crate::swarm::autoclaw::probe_meta()),
                    "hermes": crate::swarm::harnesses::probe_hermes_meta(),
                    "claude": crate::swarm::harnesses::probe_claude_meta(),
                    "opencode": crate::swarm::harnesses::probe_opencode_meta(),
                    "grokbot": crate::swarm::harnesses::probe_grokbot_meta(),
                })
            }
            "check_update" => {
                let targets: Vec<&str> = if harness == "all" {
                    vec![
                        "autoclaw",
                        "hermes",
                        "antigravity",
                        "claude",
                        "opencode",
                        "grokbot",
                    ]
                } else {
                    vec![harness.as_str()]
                };
                let mut results = Map::new();
                for h in targets {
                    let meta = match h {
                        "autoclaw" => crate::swarm::autoclaw::probe_meta(),
                        "hermes" => crate::swarm::harnesses::probe_hermes_meta(),
                        "antigravity" => probe_antigravity_meta(),
                        "claude" => crate::swarm::harnesses::probe_claude_meta(),
                        "opencode" => crate::swarm::harnesses::probe_opencode_meta(),
                        "grokbot" => crate::swarm::harnesses::probe_grokbot_meta(),
                        _ => continue,
                    };
                    let cur = meta.get("version").and_then(Value::as_str);
                    results.insert(
                        h.into(),
                        crate::swarm::harnesses::check_harness_update(h, cur),
                    );
                }
                json!({
                    "ok": true,
                    "results": results,
                    "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                    "autoclaw": crate::swarm::harnesses::attach_update_info("autoclaw", crate::swarm::autoclaw::probe_meta()),
                    "hermes": crate::swarm::harnesses::probe_hermes_meta(),
                    "claude": crate::swarm::harnesses::probe_claude_meta(),
                    "opencode": crate::swarm::harnesses::probe_opencode_meta(),
                    "grokbot": crate::swarm::harnesses::probe_grokbot_meta(),
                })
            }
            "install" | "update" => {
                let verb = if op == "install" {
                    "installation"
                } else {
                    "mise à jour"
                };
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] {verb} du harnais {harness}"),
                );
                match crate::swarm::harnesses::run_harness_update(&harness) {
                    Ok(data) => {
                        if harness == "antigravity" {
                            let _ = refresh_antigravity_meta();
                        }
                        json!({
                            "ok": true,
                            "data": data,
                            "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                            "autoclaw": crate::swarm::harnesses::attach_update_info("autoclaw", crate::swarm::autoclaw::probe_meta()),
                            "hermes": crate::swarm::harnesses::probe_hermes_meta(),
                            "claude": crate::swarm::harnesses::probe_claude_meta(),
                            "opencode": crate::swarm::harnesses::probe_opencode_meta(),
                            "grokbot": crate::swarm::harnesses::probe_grokbot_meta(),
                        })
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
            "agy_login" => {
                let account = req_str(req, "account");
                manage::add_log(
                    state,
                    "info",
                    "[swarm] lancement connexion Antigravity (agy)",
                );
                agy_launch_login(account)
            }
            "agy_logout" => {
                manage::add_log(state, "info", "[swarm] déconnexion Antigravity (agy)");
                agy_perform_logout()
            }
            "agy_set_credentials" => agy_save_credentials(state, req),
            "harness_login_start" => {
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] démarrage connexion OAuth ({harness})"),
                );
                crate::swarm::login::start_harness_login(state, &harness, req)
            }
            "harness_login_poll" => {
                let Some(sid) = req_str(req, "session_id") else {
                    return Some(json!({"ok": false, "error": "session_id manquant"}));
                };
                let mut res = crate::swarm::login::poll_harness_login(sid);
                if res.get("status").and_then(Value::as_str) == Some("completed") {
                    let h = res
                        .get("harness")
                        .and_then(Value::as_str)
                        .unwrap_or(&harness)
                        .to_string();
                    if h == "antigravity" {
                        let _ = refresh_antigravity_meta();
                    }
                    crate::swarm::harnesses::invalidate_cache(&h);
                    if let Some(obj) = res.as_object_mut() {
                        obj.insert(
                            "antigravity".into(),
                            crate::swarm::harnesses::attach_update_info(
                                "antigravity",
                                probe_antigravity_meta(),
                            ),
                        );
                        obj.insert(
                            "claude".into(),
                            crate::swarm::harnesses::probe_claude_meta(),
                        );
                        obj.insert(
                            "autoclaw".into(),
                            crate::swarm::harnesses::attach_update_info(
                                "autoclaw",
                                crate::swarm::autoclaw::probe_meta(),
                            ),
                        );
                    }
                }
                res
            }
            "harness_login_code" => {
                let Some(sid) = req_str(req, "session_id") else {
                    return Some(json!({"ok": false, "error": "session_id manquant"}));
                };
                let Some(code) = req_str(req, "code") else {
                    return Some(json!({"ok": false, "error": "code OAuth manquant"}));
                };
                let mut res = crate::swarm::login::submit_harness_login_code(sid, code);
                if res.get("status").and_then(Value::as_str) == Some("completed") {
                    let h = res
                        .get("harness")
                        .and_then(Value::as_str)
                        .unwrap_or(&harness)
                        .to_string();
                    if h == "antigravity" {
                        let _ = refresh_antigravity_meta();
                    }
                    crate::swarm::harnesses::invalidate_cache(&h);
                    if let Some(obj) = res.as_object_mut() {
                        obj.insert(
                            "antigravity".into(),
                            crate::swarm::harnesses::attach_update_info(
                                "antigravity",
                                probe_antigravity_meta(),
                            ),
                        );
                        obj.insert(
                            "claude".into(),
                            crate::swarm::harnesses::probe_claude_meta(),
                        );
                        obj.insert(
                            "autoclaw".into(),
                            crate::swarm::harnesses::attach_update_info(
                                "autoclaw",
                                crate::swarm::autoclaw::probe_meta(),
                            ),
                        );
                    }
                }
                res
            }
            "harness_login_cancel" => {
                let Some(sid) = req_str(req, "session_id") else {
                    return Some(json!({"ok": false, "error": "session_id manquant"}));
                };
                crate::swarm::login::cancel_harness_login(sid)
            }
            "harness_logout" => {
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] déconnexion compte ({harness})"),
                );
                let mut res = crate::swarm::login::logout_harness(state, &harness, req);
                if harness == "antigravity" {
                    let _ = refresh_antigravity_meta();
                }
                crate::swarm::harnesses::invalidate_cache(&harness);
                if let Some(obj) = res.as_object_mut() {
                    obj.insert(
                        "antigravity".into(),
                        crate::swarm::harnesses::attach_update_info(
                            "antigravity",
                            probe_antigravity_meta(),
                        ),
                    );
                    obj.insert(
                        "claude".into(),
                        crate::swarm::harnesses::probe_claude_meta(),
                    );
                    obj.insert(
                        "autoclaw".into(),
                        crate::swarm::harnesses::attach_update_info(
                            "autoclaw",
                            crate::swarm::autoclaw::probe_meta(),
                        ),
                    );
                }
                res
            }
            other => {
                json!({"ok": false, "error": format!("op inconnue '{other}' (refresh | check_update | update | agy_login | agy_logout | agy_set_credentials | harness_login_start | harness_login_poll | harness_login_code | harness_login_cancel | harness_logout)")})
            }
        }
    })
}

pub(super) fn do_sync_logos(state: &Arc<AppState>) -> Option<Value> {
    Some({
        let detected_ver = {
            let servers = lockv(&state.servers);
            servers.iter().find_map(|s| {
                if s.state == SState::Up && detect_server(s).is_some() {
                    s.version.clone().filter(|v| !v.trim().is_empty())
                } else {
                    None
                }
            })
        };
        let rep = crate::swarm::logos::sync_now(state, detected_ver.as_deref());
        if rep.busy {
            json!({"ok": false, "error": "synchronisation des logos déjà en cours"})
        } else {
            manage::add_log(
                state,
                "info",
                &format!(
                    "[swarm] sync logos manuelle : {} mis à jour, {} inchangés, {} erreur(s)",
                    rep.updated, rep.unchanged, rep.errors
                ),
            );
            json!({
                "ok": true,
                "updated": rep.updated,
                "unchanged": rep.unchanged,
                "errors": rep.errors,
                "rev": rep.rev,
            })
        }
    })
}

pub(super) fn do_autoclaw(state: &Arc<AppState>, req: &Value) -> Option<Value> {
    Some({
        // Harnais AutoClaw : relais vers l'outil `autoclaw_profile` de l'instance
        // (list · inspect · launch · stop · adopt · purge · models · doctor).
        // `op:"meta"` rend la sonde locale sans instance (binaire, moteur,
        // racine, profils, catalogue) ; `op:"list"` rafraîchit aussi le cache.
        let op = req_str(req, "op").unwrap_or("list").to_ascii_lowercase();
        if op == "meta" {
            return Some(json!({"ok": true, "data": crate::swarm::autoclaw::probe_meta()}));
        }
        if !matches!(
            op.as_str(),
            "list" | "inspect" | "launch" | "stop" | "adopt" | "purge" | "models" | "doctor"
        ) {
            return Some(json!({
                "ok": false,
                "error": "op AutoClaw invalide (list|inspect|launch|stop|adopt|purge|models|doctor|meta)"
            }));
        }
        let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
            return Some(json!({
                "ok": false,
                "error": "instance_id manquant (ou op:\"meta\" pour la sonde locale du harnais)"
            }));
        };
        let known_tools = {
            let servers = lockv(&state.servers);
            servers
                .iter()
                .find(|s| s.id == inst)
                .map(|s| !s.tools.is_empty() && !tools::has_tool(s, tools::AUTOCLAW_PROFILE))
                .unwrap_or(true)
        };
        if known_tools {
            return Some(json!({
                "ok": false,
                "error": "l'instance n'expose pas l'outil autoclaw_profile (swarm-control 0.7.0 \
                         requis) : mettez à jour l'instance, ou op:\"meta\" pour la sonde locale"
            }));
        }
        let mut args = Map::new();
        args.insert("action".into(), json!(op));
        if let Some(p) = req_str(req, "profile") {
            if !p.is_empty() {
                args.insert("profile".into(), json!(p));
            }
        }
        if let Some(cfg) = req_str(req, "config") {
            args.insert("config".into(), json!(cfg));
        }
        if let Some(f) = req.get("force").and_then(Value::as_bool) {
            args.insert("force".into(), json!(f));
        }
        let ac_tool = tools::name(state, &inst, Tool::AutoclawProfile);
        manage::add_log(
            state,
            "info",
            &format!("[swarm] {ac_tool} {{{} }} sur {inst}", op),
        );
        let timeout = if op == "list" || op == "doctor" {
            15_000
        } else {
            30_000
        };
        match call_and_unwrap(state, &inst, ac_tool, Value::Object(args), timeout) {
            Ok((data, elapsed_ms)) => {
                if matches!(op.as_str(), "list" | "launch" | "stop" | "adopt" | "purge") {
                    crate::swarm::autoclaw::invalidate_cache();
                }
                json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    })
}
