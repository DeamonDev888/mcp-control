use super::*;

pub(super) fn do_toggle(state: &Arc<AppState>, action: &str, id: Option<String>) -> Value {
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    match action {
        "toggle" => {
            let now_enabled = {
                let mut servers = lockv(&state.servers);
                match servers.iter_mut().find(|s| s.id == id) {
                    Some(s) => {
                        s.enabled = !s.enabled;
                        s.state = if s.enabled {
                            SState::Down
                        } else {
                            SState::Disabled
                        };
                        if s.enabled {
                            s.start_cmd = start_cmd_for(s);
                            s.auto_restart = true;
                            if s.start_cmd.is_some() {
                                s.last_error = Some("démarrage en cours…".to_string());
                            }
                        } else {
                            s.auto_restart = false;
                        }
                        s.enabled
                    }
                    None => return json!({"ok": false, "error": "serveur inconnu"}),
                }
            };
            if let Err(e) = save_config_checked(state) {
                return json!({"ok": false, "error": format!("config non écrite : {e}")});
            }
            if !now_enabled {
                // OFF réel : tuer le SEUL process lancé par MCP Control
                // (identité vérifiée — jamais un process tiers qui
                // aurait pris le port).
                if let Some((sh, _port, Some(pid), os_hint)) = ssh_server_context(state, &id) {
                    let target = probe::SshTarget::from_host(&sh);
                    let _ = probe::ssh_kill_pids(&target, os_hint.as_deref(), &[pid], false);
                } else if let Some((pid, true)) = processus_lance(state, &id) {
                    probe::kill_tree(pid);
                }
                lockv(&state.children).remove(&id);
                let mut servers = lockv(&state.servers);
                if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
                    s.pid = None;
                }
            }
            add_log(
                state,
                "info",
                &format!(
                    "[{}] {}",
                    id,
                    if now_enabled {
                        "activé"
                    } else {
                        "désactivé"
                    }
                ),
            );
            if now_enabled {
                // ON réel : démarrer/sonder immédiatement sans attendre le backoff précédent
                reset_spawn_retry(state, &id);
                poll_one(state, &id);
            }
            json!({"ok": true, "enabled": now_enabled})
        }
        "refresh" => {
            poll_one(state, &id);
            json!({"ok": true})
        }
        "start_stdio" | "start" => {
            {
                let mut servers = lockv(&state.servers);
                match servers.iter_mut().find(|s| s.id == id) {
                    Some(s) => {
                        // Start explicite : réactive le serveur même désactivé
                        // (sinon poll_one sort sur !enabled et le bouton ne fait rien)
                        if !s.enabled {
                            s.enabled = true;
                            s.state = SState::Down;
                        }
                        if s.start_cmd.is_none() {
                            s.start_cmd = start_cmd_for(s);
                        }
                        s.auto_restart = true;
                        s.last_error = Some("démarrage en cours…".to_string());
                    }
                    None => return json!({"ok": false, "error": "serveur inconnu"}),
                }
            }
            reset_spawn_retry(state, &id);
            if let Err(e) = save_config_checked(state) {
                return json!({"ok": false, "error": format!("config non écrite : {e}")});
            }
            poll_one(state, &id);
            json!({"ok": true})
        }
        "kill_stdio" | "kill" => {
            // Lot F point 5 : id inconnu = refus EXPLICITE.
            if !lockv(&state.servers).iter().any(|s| s.id == id) {
                return json!({"ok": false, "error": "serveur inconnu"});
            }
            if is_via_ssh_http(state, &id) {
                let Some((sh, port, pid_opt, os_hint)) = ssh_server_context(state, &id) else {
                    return json!({
                        "ok": false,
                        "error": "machine SSH non enregistrée — réenregistre-la dans Machines"
                    });
                };
                let target = probe::SshTarget::from_host(&sh);
                let listeners = probe::ssh_port_listeners(&target, os_hint.as_deref(), port);
                let pid_lance = pid_opt.unwrap_or(0);
                let vivant = pid_opt.is_some();
                let etrangers: Vec<(u32, String)> = listeners
                    .into_iter()
                    .filter(|(p, _)| !(vivant && *p == pid_lance))
                    .collect();
                if !etrangers.is_empty() {
                    let desc = decrire_processus(&etrangers);
                    add_log(
                                state,
                                "warn",
                                &format!(
                                    "[{id}] arrêt SSH refusé : port {port} tenu par {desc} — ce process n'a pas été lancé par l'application (action « arrêter quand même » pour forcer)"
                                ),
                            );
                    return json!({
                        "ok": false,
                        "error": format!(
                            "port {port} tenu par {desc} — process non lancé par l'application ; utilisez stop_server_force pour l'arrêter quand même"
                        ),
                        "needs_force": true,
                        "occupants": etrangers
                            .iter()
                            .map(|(p, i)| json!({"pid": p, "process": i}))
                            .collect::<Vec<_>>(),
                    });
                }
                if vivant {
                    let _ = probe::ssh_kill_pids(&target, os_hint.as_deref(), &[pid_lance], false);
                }
                let mut restants: Vec<(u32, String)> = Vec::new();
                for _ in 0..4 {
                    restants = probe::ssh_port_listeners(&target, os_hint.as_deref(), port);
                    if restants.is_empty() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                {
                    let mut servers = lockv(&state.servers);
                    if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
                        s.auto_restart = false;
                        s.pid = None;
                        s.state = SState::Down;
                    }
                }
                let _ = save_config_checked(state);
                if !restants.is_empty() {
                    let desc = decrire_processus(&restants);
                    add_log(
                        state,
                        "warn",
                        &format!("[{id}] port distant {port} toujours tenu par {desc} — non tué"),
                    );
                    return json!({
                        "ok": false,
                        "error": format!(
                            "le process est arrêté, mais le port {port} reste tenu par {desc} (non tué) ; utilisez stop_server_force pour l'arrêter quand même"
                        ),
                        "needs_force": true,
                        "occupants": restants
                            .iter()
                            .map(|(p, i)| json!({"pid": p, "process": i}))
                            .collect::<Vec<_>>(),
                    });
                }
                add_log(state, "info", &format!("[{id}] arrêté (SSH)"));
                return json!({"ok": true});
            }
            let local_port = local_port_of(state, &id);
            // AUDIT S4, point 1 : on ne tue QUE le process lancé par
            // l'application (pid enregistré au spawn, vérifié vivant ET
            // identique par sa date de création). Un process tiers qui
            // tient le port n'est jamais tué : refus motivé, avec le nom,
            // et action distincte `stop_server_force`.
            let (pid_lance, vivant) = processus_lance(state, &id).unwrap_or((0, false));
            if let Some(port) = local_port {
                let etrangers = etrangers_sur_port(port, pid_lance, vivant);
                if !etrangers.is_empty() {
                    let desc = decrire_processus(&etrangers);
                    add_log(
                                state,
                                "warn",
                                &format!(
                                    "[{id}] arrêt refusé : port {port} tenu par {desc} — ce process n'a pas été lancé par l'application (action « arrêter quand même » pour forcer)"
                                ),
                            );
                    return json!({
                        "ok": false,
                        "error": format!(
                            "port {port} tenu par {desc} — process non lancé par l'application ; utilisez stop_server_force pour l'arrêter quand même"
                        ),
                        "needs_force": true,
                        "occupants": etrangers
                            .iter()
                            .map(|(p, i)| json!({"pid": p, "process": i}))
                            .collect::<Vec<_>>(),
                    });
                }
            }
            // Arrêt du process de l'app (arbre compris : lanceur → serveur).
            if vivant {
                probe::kill_tree(pid_lance);
            }
            lockv(&state.children).remove(&id);
            // Attente bornée de la libération du port (le serveur réel met
            // 1-3 s à sortir) ; s'il reste tenu par un AUTRE process, on
            // le signale sans le tuer.
            let mut restants: Vec<(u32, String)> = Vec::new();
            if let Some(port) = local_port {
                for _ in 0..10 {
                    restants = probe::port_listeners(port);
                    if restants.is_empty() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            }
            {
                let mut servers = lockv(&state.servers);
                if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
                    s.auto_restart = false;
                    s.pid = None;
                    s.state = SState::Down;
                }
            }
            let _ = save_config_checked(state);
            if !restants.is_empty() {
                let desc = decrire_processus(&restants);
                add_log(
                            state,
                            "warn",
                            &format!("[{id}] port toujours tenu par {desc} — process non lancé par l'application, non tué"),
                        );
                return json!({
                    "ok": false,
                    "error": format!(
                        "le process de l'application est arrêté, mais le port reste tenu par {desc} (non tué) ; utilisez stop_server_force pour l'arrêter quand même"
                    ),
                    "needs_force": true,
                    "occupants": restants
                        .iter()
                        .map(|(p, i)| json!({"pid": p, "process": i}))
                        .collect::<Vec<_>>(),
                });
            }
            add_log(state, "info", &format!("[{id}] arrêté"));
            json!({"ok": true})
        }
        _ => unreachable!(),
    }
}

pub(super) fn do_stop_server_force(state: &Arc<AppState>, id: Option<String>) -> Value {
    let Some(id) = id else {
        return json!({"ok": false, "error": "id manquant"});
    };
    if !lockv(&state.servers).iter().any(|s| s.id == id) {
        return json!({"ok": false, "error": "serveur inconnu"});
    }
    if is_via_ssh_http(state, &id) {
        let Some((sh, port, pid_opt, os_hint)) = ssh_server_context(state, &id) else {
            return json!({
                "ok": false,
                "error": "machine SSH non enregistrée — réenregistre-la dans Machines"
            });
        };
        let target = probe::SshTarget::from_host(&sh);
        let mut occupants = probe::ssh_port_listeners(&target, os_hint.as_deref(), port);
        if let Some(pid) = pid_opt {
            if !occupants.iter().any(|(p, _)| *p == pid) {
                occupants.push((pid, "remote".to_string()));
            }
        }
        let pids: Vec<u32> = occupants.iter().map(|(p, _)| *p).collect();
        if let Err(e) = probe::ssh_kill_pids(&target, os_hint.as_deref(), &pids, true) {
            return json!({"ok": false, "error": e});
        }
        {
            let mut servers = lockv(&state.servers);
            if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
                s.auto_restart = false;
                s.pid = None;
                s.state = SState::Down;
            }
        }
        let _ = save_config_checked(state);
        add_log(
            state,
            "warn",
            &format!(
                "[{id}] arrêt FORCÉ (SSH) : port {port} — {} process tué(s) : {}",
                pids.len(),
                decrire_processus(&occupants)
            ),
        );
        return json!({
            "ok": true,
            "forced": true,
            "port": port,
            "killed": occupants
                .iter()
                .map(|(p, i)| json!({"pid": p, "process": i}))
                .collect::<Vec<_>>(),
        });
    }
    let Some(port) = local_port_of(state, &id) else {
        return json!({
            "ok": false,
            "error": "serveur sans port local : aucun process à arrêter"
        });
    };
    let occupants = probe::port_listeners(port);
    let pids: Vec<u32> = occupants.iter().map(|(p, _)| *p).collect();
    if !pids.is_empty() {
        probe::kill_pids(&pids);
    }
    // le handle éventuel de l'app ne correspond plus au process du port
    lockv(&state.children).remove(&id);
    {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
            s.auto_restart = false;
            s.pid = None;
            s.state = SState::Down;
        }
    }
    let _ = save_config_checked(state);
    add_log(
        state,
        "warn",
        &format!(
            "[{id}] arrêt FORCÉ : port {port} — {} process tué(s) : {}",
            pids.len(),
            decrire_processus(&occupants)
        ),
    );
    json!({
        "ok": true,
        "forced": true,
        "port": port,
        "killed": occupants
            .iter()
            .map(|(p, i)| json!({"pid": p, "process": i}))
            .collect::<Vec<_>>(),
    })
}

pub(super) fn do_add(state: &Arc<AppState>, req: &Value) -> Value {
    let transport = req
        .get("transport")
        .and_then(|x| x.as_str())
        .unwrap_or("http");
    let srv = if transport == "stdio" {
        let program = req.get("program").and_then(|x| x.as_str()).unwrap_or("");
        if program.is_empty() {
            return json!({"ok": false, "error": "program manquant"});
        }
        let sargs: Vec<String> = req
            .get("args")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|i| i.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let sworkdir = req
            .get("workdir")
            .and_then(|x| x.as_str())
            .map(String::from);
        // env additionnel optionnel {"CLÉ": "valeur"} (lot 3, audit 03
        // constat 5) : atteint le process lancé via StartCmd.env —
        // jamais l'API (noms seuls via server_json).
        let senv = env_from_json(req);
        Server {
            id: format!("manual-stdio-{}", now_compact()),
            label: req
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or(program)
                .to_string(),
            transport: Transport::Stdio {
                program: program.to_string(),
                args: sargs.clone(),
                workdir: sworkdir.clone(),
                env: senv.clone(),
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Down,
            pid: None,
            bound_host: None,
            server_name: None,
            version: None,
            protocol: None,
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            via_ssh: false,
            tools: vec![],
            latency_ms: None,
            last_seen_ts: None,
            last_error: None,
            start_cmd: Some(StartCmd {
                program: program.to_string(),
                args: sargs,
                workdir: sworkdir,
                env: senv,
            }),
            auto_restart: true,
            favorite: false,
            tools_disabled: vec![],
        }
    } else {
        let port = match req.get("port").and_then(|x| x.as_u64()) {
            Some(p) if (1..=65535).contains(&p) => p as u16,
            _ => return json!({"ok": false, "error": "port invalide"}),
        };
        // commande de lancement optionnelle → MCP Control peut Start/Stop ce HTTP
        let sstart = {
            let program = req
                .get("program")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if program.is_empty() {
                None
            } else {
                Some(StartCmd {
                    program,
                    args: req
                        .get("args")
                        .and_then(|x| x.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|i| i.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                    workdir: req
                        .get("workdir")
                        .and_then(|x| x.as_str())
                        .map(String::from),
                    env: env_from_json(req),
                })
            }
        };
        let host_val = req
            .get("host")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let via_ssh = host_val.is_some()
            && req
                .get("via_ssh")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
        let tls = req.get("tls").and_then(|x| x.as_bool()).unwrap_or(false);
        if tls && !crate::auth::net::tls_compiled() {
            return json!({"ok": false, "error": "TLS non supporté : binaire compilé sans la feature tls"});
        }
        let headers = headers_from_json(req);
        Server {
            id: format!("manual-http-{}", now_compact()),
            label: req
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            transport: Transport::Http {
                host: host_val,
                port,
                path: req
                    .get("path")
                    .and_then(|x| x.as_str())
                    .unwrap_or("/mcp")
                    .to_string(),
                tls,
                headers,
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Down,
            pid: None,
            bound_host: None,
            server_name: None,
            version: None,
            protocol: None,
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            via_ssh,
            tools: vec![],
            latency_ms: None,
            last_seen_ts: None,
            last_error: None,
            start_cmd: sstart,
            auto_restart: true,
            favorite: false,
            tools_disabled: vec![],
        }
    };
    let label = srv.label.clone();
    let sid = srv.id.clone();
    lockv(&state.servers).push(srv);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!("[+] serveur ajouté : {} ({})", label, sid),
    );
    json!({"ok": true, "id": sid})
}

pub(super) fn do_remove(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    // durable = « Retirer durablement » sur un seed : l'id est consigné
    // dans settings.removed_seeds pour ne pas être réinjecté au boot
    let durable = req
        .get("durable")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    // (lot 3, audit 03 constat 9 / lot S4 point 1) un serveur lancé par
    // l'app via un lanceur qui détache son enfant (bin/launch.cjs)
    // survit au kill_tree. On arrête le process que l'app a lancé
    // (identité vérifiée) ; si le port reste tenu par un AUTRE process,
    // il n'est PAS tué — supprimer une entrée ne doit jamais tuer un
    // tiers, même pour libérer le port (action explicite
    // stop_server_force).
    if let Some((sh, _port, Some(pid), os_hint)) = ssh_server_context(state, &id) {
        let target = probe::SshTarget::from_host(&sh);
        let _ = probe::ssh_kill_pids(&target, os_hint.as_deref(), &[pid], false);
    }
    let (pid_lance, vivant) = processus_lance(state, &id).unwrap_or((0, false));
    let local_port = local_port_of(state, &id);
    if vivant {
        probe::kill_tree(pid_lance);
    }
    lockv(&state.children).remove(&id);
    if let Some(p) = local_port {
        // Attente utile seulement si un process vient d'être arrêté : celui d'un
        // tiers garde son port, l'attendre bloquerait la suppression pour rien.
        for _ in 0..if vivant { 20 } else { 0 } {
            if probe::port_listeners(p).is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let restants = probe::port_listeners(p);
        if !restants.is_empty() {
            add_log(
                        state,
                        "warn",
                        &format!(
                            "[{}] port {} toujours tenu par {} après suppression — process non lancé par l'application, non tué",
                            id,
                            p,
                            decrire_processus(&restants)
                        ),
                    );
        }
    }
    let removed = {
        let mut servers = lockv(&state.servers);
        let before = servers.len();
        servers.retain(|s| s.id != id);
        before != servers.len()
    };
    if durable && removed {
        let mut st = lockv(&state.settings);
        if !st.removed_seeds.iter().any(|x| x == &id) {
            st.removed_seeds.push(id.clone());
        }
    }
    if removed {
        lockv(&state.settings).server_order.retain(|x| x != &id);
        if id == "store-obsidian" {
            crate::manage::obsidian::set_native_obsidian_dismissed(true);
        }
    }
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    save_cache(state);
    add_log(
        state,
        "info",
        &format!(
            "[-] serveur supprimé : {} ({}){}",
            id,
            if removed { "ok" } else { "introuvable" },
            if durable && removed {
                " — retiré durablement (non réinjecté au boot)"
            } else {
                ""
            }
        ),
    );
    if !removed {
        // Lot F point 5 : l'interface ne peut afficher qu'un « échec »
        // générique sur un {ok:false} sans `error` — motif explicite.
        return json!({"ok": false, "error": "serveur inconnu"});
    }
    json!({"ok": true})
}

pub(super) fn do_set_all_tools(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    // UI-C02 : active ou coupe tous les outils d'un serveur en UNE
    // requête HTTP et UNE écriture `config.json` (évite 200+ `toggle_tool`
    // simultanés dépassant `MAX_CONNS_PER_IP = 16`).
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let enable = req.get("enable").and_then(|x| x.as_bool()).unwrap_or(true);
    let updated = {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
            if enable {
                s.tools_disabled.clear();
            } else {
                s.tools_disabled = s.tools.iter().map(|t| t.name.clone()).collect();
            }
            Some(s.tools_disabled.len())
        } else {
            None
        }
    };
    match updated {
        Some(n_disabled) => {
            if let Err(e) = save_config_checked(state) {
                return json!({"ok": false, "error": format!("config non écrite : {e}")});
            }
            crate::gateway::notify_change();
            json!({"ok": true, "disabled_count": n_disabled})
        }
        None => json!({"ok": false, "error": "serveur inconnu"}),
    }
}

pub(super) fn do_set_start_cmd(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    // Un serveur local sans commande de lancement (découvert par scan de
    // ports) n'a ni Start/Stop ni autoboot : l'utilisateur peut poser la
    // commande à la main ici. Seeds refusés (la config par défaut
    // réécraserait) et serveurs distants non-SSH refusés (le process appartient
    // à sa machine hôte, pas au moteur local). Les serveurs via_ssh dont
    // la machine est enregistrée dans ssh_hosts sont autorisés.
    // `program` null/absent/chaîne vide = RETRAIT de la commande (lot A :
    // le schéma gateway est nullable depuis le lot 1 — le dispatcher
    // répondait « program manquant » au lieu de retirer) ; l'autoboot
    // est désactivé puisque le serveur n'a plus rien à lancer.
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let program = req
        .get("program")
        .and_then(|x| x.as_str())
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let args: Vec<String> = req
        .get("args")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|i| i.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let workdir = req
        .get("workdir")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let ssh_ips: Vec<String> = lockv(&state.settings)
        .ssh_hosts
        .iter()
        .map(|sh| sh.ip.clone())
        .collect();
    let mut servers = lockv(&state.servers);
    let Some(srv) = servers.iter_mut().find(|s| s.id == id) else {
        return json!({"ok": false, "error": "serveur inconnu"});
    };
    if srv.origin == Origin::Seed {
        return json!({"ok": false, "error": "serveur seed : commande non modifiable (retirez-le durablement puis rajoutez-le)"});
    }
    if let Transport::Http { host: Some(h), .. } = &srv.transport {
        // un hôte local explicite (import de `http://127.0.0.1:…`) reste cette machine
        let local = crate::is_loopback_bind(h);
        if !local && !(srv.via_ssh && ssh_ips.iter().any(|ip| ip == h)) {
            return json!({"ok": false, "error": "serveur distant : la commande de lancement appartient à sa machine hôte"});
        }
    }
    let Some(program) = program else {
        // RETRAIT : plus de commande → plus d'autoboot (un
        // auto-restart sans commande ne spawnerait rien de vivant).
        // Le process DÉJÀ lancé n'est pas tué : le retrait de la
        // commande ne vaut pas un Stop (bouton dédié).
        srv.start_cmd = None;
        srv.auto_restart = false;
        drop(servers);
        if let Err(e) = save_config_checked(state) {
            return json!({"ok": false, "error": format!("config non écrite : {e}")});
        }
        add_log(
            state,
            "info",
            &format!("[set_start_cmd] {id} : commande retirée (autoboot désactivé)"),
        );
        return json!({"ok": true, "removed": true});
    };
    // l'env existant est PRÉSERVÉ : set_start_cmd édite programme/args/
    // workdir, pas les variables (les effacer couperait la clé d'API
    // importée — lot 3).
    let env = srv
        .start_cmd
        .as_ref()
        .map(|c| c.env.clone())
        .unwrap_or_default();
    srv.start_cmd = Some(StartCmd {
        program: program.clone(),
        args: args.clone(),
        workdir: workdir.clone(),
        env: env.clone(),
    });
    // [H-13] : synchroniser aussi `Transport::Stdio` pour que `detail_json`
    // et `bridge`/lancements reflètent la nouvelle commande.
    if let Transport::Stdio {
        program: ref mut tp,
        args: ref mut ta,
        workdir: ref mut tw,
        ..
    } = srv.transport
    {
        *tp = program.clone();
        *ta = args;
        *tw = workdir;
    }
    // Un serveur découvert (scan) n'est PAS persisté (redétecté au boot).
    // Donner une commande = l'utilisateur le revendique : promotion en
    // manual pour que commande et boutons survivent au redémarrage.
    srv.origin = Origin::Manual;
    drop(servers);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!("[set_start_cmd] {} : {}", id, program),
    );
    json!({"ok": true})
}

pub(super) fn do_set_host(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    // Glisser-déposer d'une ligne sur l'en-tête d'un groupe machine :
    // le host du transport devient la clé du groupe (re-host sans
    // réimporter). Un stdio n'a pas de host (toujours local) — refus.
    let id = match id {
        Some(i) => i,
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let host_arg = match req.get("host").and_then(|x| x.as_str()) {
        Some(h) if !h.trim().is_empty() => h.trim().to_string(),
        _ => {
            return json!({"ok": false, "error": "host requis (IP ou hostname de la machine)"});
        }
    };
    // [M-13] : garde SSRF sur set_host (rejette caractères de contrôle,
    // 0.0.0.0/::, link-local 169.254.0.0/16 & fe80::/10, multicast).
    let bare_host = host_arg
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&host_arg);
    if bare_host.is_empty()
        || bare_host.len() > 253
        || bare_host
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '/')
    {
        return json!({"ok": false, "error": "hôte invalide"});
    }
    if let Ok(ip) = bare_host.parse::<std::net::IpAddr>() {
        let forbidden = match ip.to_canonical() {
            std::net::IpAddr::V4(v4) => {
                v4.is_unspecified() || v4.is_link_local() || v4.is_multicast() || v4.is_broadcast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_unspecified() || v6.is_multicast() || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if forbidden {
            return json!({"ok": false, "error": "adresse hôte interdite (link-local, multicast ou non spécifiée)"});
        }
    }
    let mut servers = lockv(&state.servers);
    let Some(srv) = servers.iter_mut().find(|s| s.id == id) else {
        return json!({"ok": false, "error": "serveur inconnu"});
    };
    if !matches!(srv.transport, Transport::Http { .. }) {
        return json!({"ok": false, "error": "set_host : serveurs stdio non concernés (toujours locaux)"});
    }
    if srv.origin == Origin::Seed {
        drop(servers);
        add_log(
            state,
            "warn",
            &format!("[set_host] refusé sur seed : {}", id),
        );
        return json!({"ok": false, "error": "serveur seed : host non modifiable (retirez-le durablement puis rajoutez-le)"});
    }
    let old = match &mut srv.transport {
        Transport::Http { host, .. } => {
            let prev = host.clone();
            *host = Some(host_arg.clone());
            prev
        }
        _ => unreachable!(),
    };
    drop(servers);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[set_host] {} : {} -> {}",
            id,
            old.as_deref().unwrap_or("local"),
            host_arg
        ),
    );
    json!({"ok": true, "old_host": old})
}

pub(super) fn do_reorder(state: &Arc<AppState>, req: &Value) -> Value {
    // glisser-déposer de l'explorateur : nouvel ordre d'affichage et de
    // priorité de sondage. Ids inconnus filtrés, manquants ajoutés en fin.
    let Some(ids) = req.get("ids").and_then(|x| x.as_array()) else {
        return json!({"ok": false, "error": "ids requis"});
    };
    let mut new_order: Vec<String> = ids
        .iter()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let known: Vec<String> = {
        let servers = lockv(&state.servers);
        servers.iter().map(|s| s.id.clone()).collect()
    };
    new_order.retain(|id| known.contains(id));
    for id in &known {
        if !new_order.contains(id) {
            new_order.push(id.clone());
        }
    }
    lockv(&state.settings).server_order = new_order.clone();
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[ordre] {} serveur(s) réordonné(s) (préférence / priorité de sondage)",
            new_order.len()
        ),
    );
    json!({"ok": true, "count": new_order.len()})
}

pub(super) fn do_reset_runtime(state: &Arc<AppState>) -> Value {
    // Effacer l'historique runtime (crashs, redémarrages) et les
    // compteurs d'échec — utile quand un serveur a été réparé à la
    // main et que l'app doit repartir sur des bases propres.
    let mut rt = lockv(&state.runtime);
    let n = rt.len();
    rt.clear();
    drop(rt);
    lockv(&state.spawn_fails).clear();
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!("[runtime] historique effac\u{e9} ({n} serveur(s))"),
    );
    json!({"ok": true, "cleared": n})
}

pub(super) fn do_set_auto_restart(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    let Some(id) = id else {
        return json!({"ok": false, "error": "id manquant"});
    };
    let enable = req.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    let (label, found) = {
        let mut servers = lockv(&state.servers);
        match servers.iter_mut().find(|s| s.id == id) {
            Some(srv) => {
                srv.auto_restart = enable;
                (srv.label.clone(), true)
            }
            None => (String::new(), false),
        }
    };
    if !found {
        return json!({"ok": false, "error": "serveur inconnu"});
    }
    // [H-13] : réactiver l'autoboot remet à zéro le compteur d'échecs et
    // le backoff dans `state.runtime` (hors verrou `servers`).
    if enable {
        reset_spawn_retry(state, &id);
    }
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[{}] autoboot {}",
            label,
            if enable {
                "activé (relance au démarrage et après crash)"
            } else {
                "désactivé (ne sera pas relancé automatiquement)"
            }
        ),
    );
    json!({"ok": true, "id": id, "auto_restart": enable})
}

pub(super) fn do_set_favorite(state: &Arc<AppState>, req: &Value, id: Option<String>) -> Value {
    // Favori (⭐) par serveur : la ligne est épinglée en haut de sa
    // section dans l'explorateur, quel que soit le tri. Persisté dans
    // config.json, indépendant de l'autoboot et de l'ordre posé au
    // glisser-déposer (l'épingle s'applique À L'AFFICHAGE).
    let Some(id) = id else {
        return json!({"ok": false, "error": "id manquant"});
    };
    let enable = req.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    let (label, found) = {
        let mut servers = lockv(&state.servers);
        match servers.iter_mut().find(|s| s.id == id) {
            Some(srv) => {
                srv.favorite = enable;
                (srv.label.clone(), true)
            }
            None => (String::new(), false),
        }
    };
    if !found {
        return json!({"ok": false, "error": "serveur inconnu"});
    }
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[{}] favori {}",
            label,
            if enable { "épinglé" } else { "retiré" }
        ),
    );
    json!({"ok": true, "id": id, "favorite": enable})
}

pub(super) fn do_toggle_tool(state: &Arc<AppState>, req: &Value) -> Value {
    let sid = match req.get("id").and_then(|x| x.as_str()) {
        Some(x) => x.to_string(),
        None => return json!({"ok": false, "error": "id manquant"}),
    };
    let tool = match req.get("tool").and_then(|x| x.as_str()) {
        Some(x) => x.to_string(),
        None => return json!({"ok": false, "error": "tool manquant"}),
    };
    let (now_disabled, count) = {
        let mut servers = lockv(&state.servers);
        match servers.iter_mut().find(|s| s.id == sid) {
            Some(s) => {
                if let Some(pos) = s.tools_disabled.iter().position(|t| t == &tool) {
                    s.tools_disabled.remove(pos);
                    (false, tools_actifs(s))
                } else {
                    s.tools_disabled.push(tool.clone());
                    (true, tools_actifs(s))
                }
            }
            None => return json!({"ok": false, "error": "serveur inconnu"}),
        }
    };
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[{}] tool '{}' {} ({} actifs)",
            sid,
            tool,
            if now_disabled {
                "DÉSACTIVÉ"
            } else {
                "réactivé"
            },
            count
        ),
    );
    json!({"ok": true, "disabled": now_disabled, "tools_actifs": count})
}
