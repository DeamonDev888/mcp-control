use super::*;

pub(super) fn do_install_store(state: &Arc<AppState>, req: &Value) -> Value {
    let sid = req.get("id").and_then(|x| x.as_str()).unwrap_or("");
    match find_store_item(sid) {
        Some(it) => {
            // Les arguments officiels du catalogue (`it.args`) restent un
            // préfixe IMMUABLE : `req.args` ne peut qu'ajouter des arguments
            // positionnels supplémentaires (ex. URL PostgreSQL) sans jamais
            // détourner le paquet ou injecter un drapeau d'exécution (`-c`,
            // `--package`, `--from`…).
            let extra_args: Vec<String> = match req.get("args").and_then(|x| x.as_array()) {
                Some(a) => a
                    .iter()
                    .filter_map(|i| i.as_str().map(String::from))
                    .collect(),
                None => Vec::new(),
            };
            let mut args: Vec<String> = it.args.iter().map(|a| a.to_string()).collect();
            // BT-C01 : déduplication défensive si un appelant renvoie le préfixe `it.args`.
            let extra_slice = if extra_args.len() >= args.len()
                && extra_args.iter().zip(args.iter()).all(|(a, b)| a == b)
            {
                &extra_args[args.len()..]
            } else {
                &extra_args[..]
            };
            // BT-C02 : rejeter TOUT flag `-*` dans `extra_args` (uniquement des
            // arguments positionnels tels qu'une URL PostgreSQL sont autorisés,
            // bloquant `--python=...`, `-f`, `--find-links`, `--config-file`, etc.).
            for arg in extra_slice {
                let trimmed = arg.trim();
                if trimmed.starts_with('-') {
                    return json!({
                        "ok": false,
                        "error": format!(
                            "argument boutique interdit « {trimmed} » : seuls les arguments positionnels sont autorisés"
                        )
                    });
                }
            }
            args.extend(extra_slice.iter().cloned());
            ensure_npx_latest_args(it.program, &mut args);
            // BT-C04 : attribuer un dossier de travail dédié `<config_dir>/data/<id>`
            // pour que les serveurs utilisant un chemin relatif (`sqlite` → `test.db`,
            // `at-memex` → `--repo .`) ne plantent jamais sous autostart (`System32`).
            let id = format!("store-{}", it.id);
            let store_workdir = if !state.config_path.trim().is_empty() {
                std::path::Path::new(&state.config_path)
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(|p| {
                        let d = p.join("data").join(&id);
                        let _ = std::fs::create_dir_all(&d);
                        d.to_string_lossy().to_string()
                    })
            } else {
                None
            };
            // env additionnel optionnel {"CLÉ": "valeur"} (lot A) : des
            // items du catalogue ont besoin d'un jeton (GITHUB_TOKEN…).
            // Mêmes garanties que l'import (lot 3) : les valeurs
            // n'atteignent que le process lancé (StartCmd.env → spawn) —
            // jamais l'API (noms seuls via server_json), le gateway
            // (résultat sans env) ni le journal.
            let env = env_from_json(req);
            if let Some(http_spec) = find_http_store_spec(it.id) {
                let reconfigure = req
                    .get("reconfigure")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !reconfigure && lockv(&state.servers).iter().any(|s| s.id == id) {
                    return json!({"ok": true, "added": 0, "note": "déjà installé"});
                }
                if http_spec.id == "obsidian"
                    && req
                        .get("install_plugin")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                {
                    return install_obsidian_plugin_action(state, req, it.name);
                }
                let req_vault = req
                    .get("vault_path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let has_manual_input = req
                    .get("config")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
                    || req.get("config").is_some_and(Value::is_object)
                    || req
                        .get("api_key")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty())
                    || !headers_from_json(req).is_empty()
                    || !env.is_empty();

                let mut resolved_opt: Option<ResolvedHttpEndpoint> = None;
                let mut auto_ver: Option<String> = None;
                if http_spec.id == "obsidian" && !has_manual_input {
                    let (_, vaults) = crate::manage::obsidian::discover_local_vaults(true);
                    if let Some(vault) = crate::manage::obsidian::pick_vault(&vaults, req_vault) {
                        if let Some(key) = vault.api_key() {
                            let (port, tls) = vault.effective_endpoint();
                            resolved_opt = Some(ResolvedHttpEndpoint {
                                host: "127.0.0.1".to_string(),
                                port,
                                path: crate::manage::obsidian::OBSIDIAN_MCP_PATH.to_string(),
                                tls,
                                headers: vec![(
                                    http_spec.auth_header.to_string(),
                                    format!("{}{}", http_spec.auth_prefix, key),
                                )],
                                has_explicit_auth: true,
                            });
                            auto_ver = vault.plugin_version.clone();
                        }
                    }
                }

                let ResolvedHttpEndpoint {
                    host,
                    port,
                    path,
                    tls,
                    headers,
                    ..
                } = match resolved_opt {
                    Some(v) => v,
                    None => match resolve_http_store_config(http_spec, req) {
                        Ok(v) => v,
                        Err(e) => return json!({"ok": false, "error": e}),
                    },
                };
                let initial_version = auto_ver
                    .or_else(|| cached_store_version(it.id))
                    .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string()));
                let (updated, st) = match upsert_obsidian_store_server(
                    state,
                    it.name,
                    ObsidianEndpoint {
                        host,
                        port,
                        path,
                        tls,
                        headers,
                    },
                    initial_version.clone(),
                ) {
                    Ok(v) => v,
                    Err(e) => return json!({"ok": false, "error": e}),
                };
                add_log(
                    state,
                    "info",
                    &format!(
                        "[boutique] {} : {}",
                        if updated { "reconfiguré" } else { "installé" },
                        it.name
                    ),
                );
                return json!({
                    "ok": true,
                    "added": if updated { 0 } else { 1 },
                    "updated": updated,
                    "id": id,
                    "state": st,
                    "version": initial_version,
                });
            }
            // Serveur distribué en binaire natif via GitHub Releases (ex. swarm-control) :
            // télécharge la dernière release pour l'OS courant, vérifie le SHA-256 et
            // enregistre le serveur en HTTP local géré par MCP Control.
            if let Some(rel_spec) = find_github_release(it.id) {
                {
                    let servers = lockv(&state.servers);
                    if servers.iter().any(|s| s.id == id) {
                        return json!({"ok": true, "added": 0, "note": "déjà installé"});
                    }
                }
                let bin_dir = store_workdir
                    .as_deref()
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::env::temp_dir().join("mcp-control").join(&id));
                #[cfg(not(test))]
                let (bin_path, downloaded_version) =
                    match download_store_release_binary(rel_spec, &bin_dir) {
                        Ok((p, v)) => (p, Some(v)),
                        Err(e) => {
                            return json!({
                                "ok": false,
                                "error": format!("téléchargement {} impossible : {e}", it.name)
                            });
                        }
                    };
                #[cfg(test)]
                let (bin_path, downloaded_version): (
                    std::path::PathBuf,
                    Option<String>,
                ) = (
                    bin_dir.join(release_local_bin_name(rel_spec, std::env::consts::OS)),
                    None,
                );
                let port = {
                    let servers = lockv(&state.servers);
                    (rel_spec.default_port..=rel_spec.port_end)
                                .find(|&p| {
                                    let in_cfg = servers.iter().any(|s| {
                                        matches!(s.transport, Transport::Http { port: sp, .. } if sp == p)
                                    });
                                    if in_cfg {
                                        return false;
                                    }
                                    // Vérifie aussi que le port n'est pas déjà occupé sur l'OS
                                    // (ex. service systemd `tradingview-mcp.service` déjà actif sur :3145).
                                    // En test, le résultat ne dépend pas des
                                    // ports occupés sur la machine.
                                    cfg!(test) || std::net::TcpListener::bind(("127.0.0.1", p)).is_ok()
                                })
                                .unwrap_or(rel_spec.default_port)
                };
                let mut rel_args = rel_spec.port_args(port);
                rel_args.extend(extra_slice.iter().cloned());
                let program_str = bin_path.to_string_lossy().to_string();
                let already = {
                    let mut servers = lockv(&state.servers);
                    let already = servers.iter().any(|s| s.id == id);
                    if !already {
                        servers.push(Server {
                            id: id.clone(),
                            label: it.name.to_string(),
                            transport: Transport::Http {
                                host: None,
                                port,
                                path: rel_spec.mcp_path.to_string(),
                                tls: false,
                                headers: Vec::new(),
                            },
                            origin: Origin::Manual,
                            enabled: true,
                            state: SState::Down,
                            auto_restart: true,
                            favorite: false,
                            pid: None,
                            bound_host: None,
                            server_name: None,
                            version: downloaded_version.clone(),
                            protocol: None,
                            sse: false,
                            sse_endpoint: false,
                            ws: false,
                            lang: Some("Rust".to_string()),
                            framework: Some("litemcp".to_string()),
                            in_container: false,
                            container_name: None,
                            via_ssh: false,
                            tools: vec![],
                            latency_ms: None,
                            last_seen_ts: None,
                            last_error: None,
                            start_cmd: Some(StartCmd {
                                program: program_str,
                                args: rel_args,
                                workdir: store_workdir,
                                env,
                            }),
                            tools_disabled: vec![],
                        });
                    }
                    already
                };
                if already {
                    return json!({"ok": true, "added": 0, "note": "déjà installé"});
                }
                if let Err(e) = save_config_checked(state) {
                    let mut servers = lockv(&state.servers);
                    servers.retain(|s| s.id != id);
                    return json!({"ok": false, "error": format!("config non écrite : {e}")});
                }
                let ver_log = downloaded_version
                    .as_deref()
                    .map(|v| format!(" (v{v})"))
                    .unwrap_or_default();
                add_log(
                    state,
                    "info",
                    &format!("[boutique] installé : {}{ver_log}", it.name),
                );
                #[cfg(not(test))]
                cycle_via_pool(state, std::slice::from_ref(&id));
                let st = {
                    let servers = lockv(&state.servers);
                    servers
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| s.state.as_str().to_string())
                        .unwrap_or_default()
                };
                return json!({
                    "ok": true,
                    "added": 1,
                    "id": id,
                    "state": st,
                    "version": downloaded_version,
                });
            }
            let initial_version = cached_store_version(it.id)
                .or_else(|| extract_pinned_version(it.args))
                .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string()));
            let already = {
                let mut servers = lockv(&state.servers);
                let already = servers.iter().any(|s| s.id == id);
                if !already {
                    servers.push(Server {
                        id: id.clone(),
                        label: it.name.to_string(),
                        transport: Transport::Stdio {
                            program: it.program.to_string(),
                            args: args.clone(),
                            workdir: store_workdir.clone(),
                            env: env.clone(),
                        },
                        origin: Origin::Manual,
                        enabled: true,
                        state: SState::Down,
                        auto_restart: true,
                        favorite: false,
                        pid: None,
                        bound_host: None,
                        server_name: None,
                        version: initial_version.clone(),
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
                            program: it.program.to_string(),
                            args,
                            workdir: store_workdir,
                            env,
                        }),
                        tools_disabled: vec![],
                    });
                }
                already
            };
            if already {
                return json!({"ok": true, "added": 0, "note": "déjà installé"});
            }
            if let Err(e) = save_config_checked(state) {
                let mut servers = lockv(&state.servers);
                servers.retain(|s| s.id != id);
                return json!({"ok": false, "error": format!("config non écrite : {e}")});
            }
            add_log(state, "info", &format!("[boutique] installé : {}", it.name));
            // Démarrage asynchrone via le pool de workers (ne bloque jamais
            // le fil HTTP pendant 300 s sur un premier téléchargement npx/uvx,
            // et n'exécute aucun téléchargement externe en test unitaire).
            #[cfg(not(test))]
            cycle_via_pool(state, std::slice::from_ref(&id));
            let st = {
                let servers = lockv(&state.servers);
                servers
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.state.as_str().to_string())
                    .unwrap_or_default()
            };
            json!({"ok": true, "added": 1, "id": id, "state": st, "version": initial_version})
        }
        None => json!({"ok": false, "error": "item inconnu"}),
    }
}

/// Met `neuf` à la place de `cible` (même volume). L'ancien binaire est écarté puis
/// remis si le renommage échoue : à la sortie, `cible` est toujours exécutable.
pub(super) fn remplacer_binaire(
    neuf: &std::path::Path,
    cible: &std::path::Path,
) -> Result<(), String> {
    let ancien = cible.with_extension("ancien");
    let _ = std::fs::remove_file(&ancien);
    let existait = cible.exists();
    if existait {
        // Windows garde l'exécutable verrouillé un instant après la fin du processus.
        let mut essais = 0;
        while let Err(e) = std::fs::rename(cible, &ancien) {
            essais += 1;
            if essais >= 20 {
                return Err(format!("binaire en cours d'utilisation : {e}"));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    if let Err(e) = std::fs::rename(neuf, cible) {
        if existait {
            std::fs::rename(&ancien, cible)
                .map_err(|e2| format!("{e} ; ancien binaire resté dans {ancien:?} : {e2}"))?;
        }
        return Err(format!("remplacement du binaire : {e}"));
    }
    let _ = std::fs::remove_file(&ancien);
    Ok(())
}

pub(super) fn do_update_store(state: &Arc<AppState>, req: &Value) -> Value {
    let raw_id = req
        .get("id")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("");
    if raw_id.is_empty() {
        return json!({"ok": false, "error": "id manquant"});
    }
    let item_id = raw_id.strip_prefix("store-").unwrap_or(raw_id);
    let Some(it) = find_store_item(item_id) else {
        return json!({"ok": false, "error": "item inconnu"});
    };
    let sid = format!("store-{}", it.id);
    let existing_cmd: Option<(String, Vec<String>, Option<String>)> = {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == sid) else {
            return json!({"ok": false, "error": "serveur non installé"});
        };
        match &s.transport {
            Transport::Stdio {
                program,
                args,
                workdir,
                ..
            } => Some((program.clone(), args.clone(), workdir.clone())),
            _ => s
                .start_cmd
                .as_ref()
                .map(|c| (c.program.clone(), c.args.clone(), c.workdir.clone())),
        }
    };
    // Arrêt propre du processus en cours avant remplacement du binaire / purge du cache.
    let arreter = || {
        if let Some((pid_lance, vivant)) = processus_lance(state, &sid) {
            if vivant {
                probe::kill_tree(pid_lance);
                for _ in 0..15 {
                    let exited = lockv(&state.children)
                        .get(&sid)
                        .map(|h| lockv(&h.exit).is_some())
                        .unwrap_or(true);
                    if exited {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
        lockv(&state.children).remove(&sid);
        lockv(&state.spawn_fails).remove(&sid);
        lockv(&state.spawning).remove(&sid);
    };

    let new_version: Option<String> = if let Some(rel_spec) = find_github_release(it.id) {
        let bin_dir = existing_cmd
            .as_ref()
            .and_then(|(prog, _, wd)| {
                wd.as_deref().map(std::path::PathBuf::from).or_else(|| {
                    std::path::Path::new(prog)
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(std::path::Path::to_path_buf)
                })
            })
            .or_else(|| {
                (!state.config_path.trim().is_empty()).then(|| {
                    std::path::Path::new(&state.config_path)
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.join("data").join(&sid))
                        .unwrap_or_else(|| std::env::temp_dir().join("mcp-control").join(&sid))
                })
            })
            .unwrap_or_else(|| std::env::temp_dir().join("mcp-control").join(&sid));
        #[cfg(not(test))]
        let (bin_path, downloaded_version) = {
            // Télécharger et vérifier d'abord : le serveur (et les agents qu'il
            // porte) tourne jusqu'à ce que le nouveau binaire soit prêt.
            let attente = bin_dir.join(format!(".maj-{}", std::process::id()));
            let resultat =
                download_store_release_binary(rel_spec, &attente).and_then(|(neuf, v)| {
                    arreter();
                    let cible = bin_dir.join(neuf.file_name().unwrap_or_default());
                    remplacer_binaire(&neuf, &cible).map(|()| (cible, v))
                });
            let _ = std::fs::remove_dir_all(&attente);
            match resultat {
                Ok((p, v)) => (p, Some(v)),
                Err(e) => {
                    // L'ancien binaire est en place : le relancer s'il a été arrêté
                    // (sans effet sur un serveur resté en marche).
                    cycle_via_pool(state, std::slice::from_ref(&sid));
                    return json!({
                        "ok": false,
                        "error": format!(
                            "mise à jour {} impossible, version actuelle conservée : {e}",
                            it.name
                        )
                    });
                }
            }
        };
        #[cfg(test)]
        arreter();
        #[cfg(test)]
        let (bin_path, downloaded_version): (std::path::PathBuf, Option<String>) = (
            bin_dir.join(release_local_bin_name(rel_spec, std::env::consts::OS)),
            cached_store_version(it.id)
                .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string())),
        );
        let program_str = bin_path.to_string_lossy().to_string();
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
            s.version = downloaded_version.clone();
            s.state = SState::Down;
            s.pid = None;
            s.last_error = Some("redémarrage après mise à jour…".to_string());
            if let Some(ref mut sc) = s.start_cmd {
                sc.program = program_str;
            }
        }
        downloaded_version
    } else if find_http_store_spec(it.id).is_some() {
        arreter();
        #[cfg(not(test))]
        let _ = refresh_store_versions(Some(&[it.id.to_string()]));
        let mut target_ver = cached_store_version(it.id)
            .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string()));
        if it.id == "obsidian" {
            let (_, vaults) = crate::manage::obsidian::discover_local_vaults(true);
            if let Some(v) = vaults.iter().find(|v| v.plugin_installed) {
                if let Ok(inst) =
                    crate::manage::obsidian::install_obsidian_plugin_in_vault(&v.path, None)
                {
                    target_ver = Some(inst.version);
                }
            }
        }
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
            if let Some(ref tv) = target_ver {
                s.version = Some(tv.clone());
            }
            s.state = SState::Down;
            s.last_error = Some("vérification de la connexion…".to_string());
        }
        target_ver
    } else {
        arreter();
        if let Some((prog, args, _)) = &existing_cmd {
            let _ = purge_store_package_files(prog, args);
        }
        #[cfg(not(test))]
        let _ = refresh_store_versions(Some(&[it.id.to_string()]));
        let target_ver = cached_store_version(it.id)
            .or_else(|| extract_pinned_version(it.args))
            .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string()));
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
            if let Transport::Stdio {
                ref program,
                ref mut args,
                ..
            } = s.transport
            {
                ensure_npx_latest_args(program, args);
            }
            if let Some(ref mut sc) = s.start_cmd {
                ensure_npx_latest_args(&sc.program, &mut sc.args);
            }
            s.version = target_ver.clone();
            s.state = SState::Down;
            s.pid = None;
            s.last_error = Some(if s.auto_restart {
                "redémarrage après mise à jour…".to_string()
            } else {
                "mis à jour — cliquez Démarrer pour relancer".to_string()
            });
        }
        target_ver
    };
    reset_spawn_retry(state, &sid);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    save_cache(state);
    let ver_log = new_version
        .as_deref()
        .map(|v| format!(" (v{v})"))
        .unwrap_or_default();
    add_log(
        state,
        "info",
        &format!("[boutique] mis à jour : {}{ver_log}", it.name),
    );
    #[cfg(not(test))]
    cycle_via_pool(state, std::slice::from_ref(&sid));
    json!({
        "ok": true,
        "id": sid,
        "version": new_version,
    })
}

pub(super) fn do_uninstall_store(state: &Arc<AppState>, req: &Value) -> Value {
    let raw_id = req
        .get("id")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("");
    if raw_id.is_empty() {
        return json!({"ok": false, "error": "id manquant"});
    }
    let sid = if raw_id.starts_with("store-") {
        raw_id.to_string()
    } else {
        format!("store-{raw_id}")
    };
    let cmd_info: Option<(String, Vec<String>)> = {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == sid) else {
            return json!({"ok": false, "error": "serveur inconnu"});
        };
        match &s.transport {
            Transport::Stdio { program, args, .. } => Some((program.clone(), args.clone())),
            _ => s
                .start_cmd
                .as_ref()
                .map(|c| (c.program.clone(), c.args.clone())),
        }
    };
    if let Some((pid_lance, vivant)) = processus_lance(state, &sid) {
        if vivant {
            probe::kill_tree(pid_lance);
            for _ in 0..15 {
                let exited = lockv(&state.children)
                    .get(&sid)
                    .map(|h| lockv(&h.exit).is_some())
                    .unwrap_or(true);
                if exited {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    lockv(&state.children).remove(&sid);
    lockv(&state.spawn_fails).remove(&sid);
    lockv(&state.spawning).remove(&sid);
    lockv(&state.runtime).remove(&sid);
    {
        let mut servers = lockv(&state.servers);
        servers.retain(|s| s.id != sid);
    }
    lockv(&state.settings).server_order.retain(|x| x != &sid);
    if sid == "store-obsidian" {
        crate::manage::obsidian::set_native_obsidian_dismissed(true);
    }
    let pkg_key = cmd_info.as_ref().and_then(|(p, a)| store_package_key(p, a));
    let cache_shared = if let Some(ref key) = pkg_key {
        let servers = lockv(&state.servers);
        servers.iter().any(|s| {
            let other_cmd = match &s.transport {
                Transport::Stdio { program, args, .. } => Some((program.as_str(), args.as_slice())),
                _ => s
                    .start_cmd
                    .as_ref()
                    .map(|c| (c.program.as_str(), c.args.as_slice())),
            };
            other_cmd
                .and_then(|(p, a)| store_package_key(p, a))
                .as_ref()
                == Some(key)
        })
    } else {
        false
    };
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    save_cache(state);
    let mut report = match (cache_shared, &cmd_info) {
        (false, Some((prog, args))) => purge_store_package_files(prog, args),
        _ => PurgeReport::default(),
    };
    // Supprimer aussi le binaire téléchargé pour les items GitHub Releases (ex. swarm-control).
    if let Some(rel_spec) = find_github_release(sid.strip_prefix("store-").unwrap_or(&sid)) {
        if let Some((prog, _)) = &cmd_info {
            let bin_path = std::path::Path::new(prog);
            let expected_name = release_local_bin_name(rel_spec, std::env::consts::OS);
            if bin_path.is_file()
                && bin_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(&expected_name))
            {
                match std::fs::remove_file(bin_path) {
                    Ok(()) => report.removed_paths.push(prog.clone()),
                    Err(e) => report
                        .warnings
                        .push(format!("suppression binaire {prog} impossible : {e}")),
                }
            }
        }
    }
    add_log(
        state,
        "info",
        &format!(
            "[-] boutique désinstallée : {sid} ({} élément(s) disque supprimé(s){})",
            report.removed_paths.len(),
            if report.uv_cache_cleaned {
                ", cache uv nettoyé"
            } else {
                ""
            }
        ),
    );
    json!({
        "ok": true,
        "id": sid,
        "removed_paths": report.removed_paths,
        "removed_count": report.removed_paths.len(),
        "uv_cache_cleaned": report.uv_cache_cleaned,
        "cache_shared": cache_shared,
        "warnings": report.warnings,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn un_remplacement_rate_garde_l_ancien_binaire() {
        let dir = std::env::temp_dir().join(format!("mcc-remplacer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (neuf, cible) = (dir.join("neuf.exe"), dir.join("outil.exe"));
        std::fs::write(&cible, "v1").unwrap();
        assert!(
            super::remplacer_binaire(&neuf, &cible).is_err(),
            "rien à installer"
        );
        assert_eq!(std::fs::read_to_string(&cible).unwrap(), "v1");
        std::fs::write(&neuf, "v2").unwrap();
        super::remplacer_binaire(&neuf, &cible).unwrap();
        assert_eq!(std::fs::read_to_string(&cible).unwrap(), "v2");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "aucun reste");
        std::fs::remove_file(&cible).unwrap();
        std::fs::write(&neuf, "v3").unwrap();
        super::remplacer_binaire(&neuf, &cible).unwrap();
        assert_eq!(
            std::fs::read_to_string(&cible).unwrap(),
            "v3",
            "première pose"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
