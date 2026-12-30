use super::*;

pub(super) fn do_open_path(req: &Value) -> Value {
    // « Ouvrir dans l'explorateur » (menu contextuel de l'explorateur).
    // Chemin local passé en ARGUMENT (jamais via un shell) ; un fichier
    // est sélectionné dans son dossier, un dossier est ouvert.
    let path = req
        .get("path")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let path_norm = path.replace('/', "\\");
    if path.is_empty()
        || path_norm.starts_with("\\\\")
        || path_norm.starts_with("\\??\\")
        || path.chars().any(|c| c.is_control())
    {
        return json!({"ok": false, "error": "chemin invalide"});
    }
    let pb = std::path::PathBuf::from(&path);
    if !pb.exists() {
        return json!({"ok": false, "error": "chemin introuvable"});
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new(probe::system_tool("explorer"));
        if pb.is_file() && !path.contains(',') {
            c.arg(format!("/select,{}", pb.display()));
        } else if pb.is_file() {
            c.arg(pb.parent().unwrap_or(&pb));
        } else {
            c.arg(&pb);
        }
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        if pb.is_file() {
            c.arg("-R").arg(&pb);
        } else {
            c.arg(&pb);
        }
        c
    };
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg("--");
        if pb.is_file() {
            c.arg(pb.parent().unwrap_or(&pb));
        } else {
            c.arg(&pb);
        }
        c
    };
    probe::hidden(&mut cmd);
    match cmd.spawn() {
        Ok(_) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e.to_string()}),
    }
}

pub(super) fn do_set_settings(state: &Arc<AppState>, req: &Value) -> Value {
    // Réglages principaux du client (dialog ⚙) : sondage, scan, réseau.
    // Validation stricte : whitelist du bind, clamps, ports 1-65535,
    // scan_from <= scan_to. ui_bind est figé au boot (listener) : un
    // changement s'applique au prochain démarrage.
    let mut st = lockv(&state.settings);
    let mut changed: Vec<&str> = Vec::new();
    if let Some(x) = req.get("refresh_secs").and_then(|x| x.as_u64()) {
        let v = x.clamp(5, 3600);
        if st.refresh_secs != v {
            st.refresh_secs = v;
            changed.push("refresh");
        }
    }
    if let (Some(f), Some(t)) = (
        req.get("scan_from").and_then(|x| x.as_u64()),
        req.get("scan_to").and_then(|x| x.as_u64()),
    ) {
        let f = f.clamp(1, 65535) as u16;
        let t = t.clamp(1, 65535) as u16;
        let (f, t) = (f.min(t), f.max(t));
        if st.scan_from != f || st.scan_to != t {
            st.scan_from = f;
            st.scan_to = t;
            changed.push("scan");
        }
    }
    if let Some(b) = req.get("ui_bind").and_then(|x| x.as_str()) {
        let b = match b {
            "0.0.0.0" => "0.0.0.0",
            _ => "127.0.0.1",
        };
        if st.ui_bind != b {
            st.ui_bind = b.to_string();
            changed.push("ui_bind");
        }
    }
    if let Some(en) = req.get("network_enabled").and_then(|x| x.as_bool()) {
        if st.network_enabled != en {
            st.network_enabled = en;
            changed.push("network");
        }
    }
    if let Some(ports) = req.get("network_ports").and_then(|x| x.as_array()) {
        let v: Vec<u16> = ports
            .iter()
            .filter_map(|p| p.as_u64())
            .filter(|p| (1..=65535).contains(p))
            .map(|p| p as u16)
            .collect();
        if !v.is_empty() && st.network_ports != v {
            st.network_ports = v;
            changed.push("network_ports");
        }
    }
    // Découverte locale (lot S4, point 3) : « ne sonder que ces ports »
    // et « exclure ces ports ». Validation identique au chargement
    // (1-65535, doublons retirés, 512 max) ; un tableau VIDE efface le
    // réglage, contrairement à network_ports.
    if let Some(arr) = req.get("discovery_ports_only").and_then(|x| x.as_array()) {
        let v = parse_port_list(arr, 512);
        if st.discovery_ports_only != v {
            st.discovery_ports_only = v;
            changed.push("discovery_ports_only");
        }
    }
    if let Some(arr) = req
        .get("discovery_ports_excluded")
        .and_then(|x| x.as_array())
    {
        let v = parse_port_list(arr, 512);
        if st.discovery_ports_excluded != v {
            st.discovery_ports_excluded = v;
            changed.push("discovery_ports_excluded");
        }
    }
    drop(st);
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[réglages] {}",
            if changed.is_empty() {
                "aucun changement".to_string()
            } else {
                changed.join(", ")
            }
        ),
    );
    json!({"ok": true, "changed": changed})
}

pub(super) fn do_set_notify(state: &Arc<AppState>, req: &Value) -> Value {
    // Configuration des notifications (dialog Réglages) :
    // - desktop : toast Windows
    // - webhook : URL + en-têtes (une par ligne "K: V") + méthode
    //   - états notifiés (DOWN, PORT-ONLY par défaut)
    //   - délai minimum entre deux notifications du même serveur
    let mut c = lockv(&state.settings).notify.clone();
    if let Some(b) = req.get("desktop").and_then(|x| x.as_bool()) {
        c.desktop = b;
    }
    if let Some(u) = req.get("webhook_url").and_then(|x| x.as_str()) {
        let u = u.trim();
        if !u.is_empty() && !crate::notify::valid_webhook_url(u) {
            // LOT B point 3 : motif PRÉCIS du refus (https:// est refusé
            // depuis le lot 5 — l'ancien message générique citait encore
            // https:// comme une forme valide).
            let motif = crate::notify::webhook_url_reject_reason(u)
                .unwrap_or_else(|| "URL de webhook invalide".to_string());
            return json!({"ok": false, "error": motif});
        }
        c.webhook_url = u.to_string();
    }
    if let Some(m) = req.get("method").and_then(|x| x.as_str()) {
        let m = m.trim().to_uppercase();
        if m == "POST" || m == "PUT" {
            c.method = m;
        }
    }
    if let Some(h) = req.get("headers").and_then(|x| x.as_str()) {
        c.headers = h.to_string();
    }
    if let Some(arr) = req.get("states").and_then(|x| x.as_array()) {
        let v: Vec<String> = arr
            .iter()
            .filter_map(|x| x.as_str())
            .map(|x| x.trim().to_uppercase())
            .filter(|x| !x.is_empty())
            .collect();
        if !v.is_empty() {
            c.states = v;
        }
    }
    if let Some(i) = req.get("min_interval_secs").and_then(|x| x.as_u64()) {
        c.min_interval_secs = i.clamp(0, 86400);
    }
    lockv(&state.settings).notify = c.clone();
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(state, "info", "[notif] configuration enregistrée");
    // LOT B point 2 : la réponse porte la forme MASQUÉE (to_api_json) —
    // les en-têtes du webhook ne sortent JAMAIS en clair, pas même à
    // l'appelant qui vient d'enregistrer (même surface que /api/state).
    json!({"ok": true, "notify": crate::notify::to_api_json(&c)})
}

pub(super) fn do_test_notify(state: &Arc<AppState>) -> Value {
    // Bouton « Tester » du panneau Notifications (dialog Réglages) :
    // émet une notification de test sur chaque canal ACTIVÉ et rend le
    // résultat par canal. Non exposé au gateway (déclenche un toast /
    // une requête réseau vers l'URL configurée — surface de confiance).
    let cfg = lockv(&state.settings).notify.clone();
    if !cfg.desktop && cfg.webhook_url.trim().is_empty() {
        return json!({
            "ok": false,
            "error": "aucun canal actif : activez le toast desktop ou renseignez une URL de webhook"
        });
    }
    // Canaux testés en même temps : un webhook muet (8 s) n'attend pas le toast.
    let (desktop, webhook) = std::thread::scope(|scope| {
        let desktop = scope.spawn(|| {
            if cfg.desktop {
                Some(
                    match crate::notify::desktop_toast(
                        "MCP Control",
                        "notification de test — le canal desktop fonctionne",
                    ) {
                        Ok(()) => json!({"ok": true}),
                        Err(e) => json!({"ok": false, "error": e}),
                    },
                )
            } else {
                None
            }
        });
        let webhook = if !cfg.webhook_url.trim().is_empty() {
            Some(
                match crate::notify::send_webhook(
                    &cfg,
                    "test",
                    "TEST",
                    "notification de test émise depuis Réglages → Notifications",
                ) {
                    Ok(()) => json!({"ok": true}),
                    Err(e) => json!({"ok": false, "error": e}),
                },
            )
        } else {
            None
        };
        let desktop = desktop
            .join()
            .unwrap_or_else(|_| Some(json!({"ok": false, "error": "échec interne du toast"})));
        (desktop, webhook)
    });
    add_log(state, "info", "[notif] test émis depuis les réglages");
    json!({"ok": true, "desktop": desktop, "webhook": webhook})
}

pub(super) fn do_check_update(state: &Arc<AppState>) -> Value {
    // Re-vérification forcée de la release GitHub — le thread de fond
    // ne tourne qu'au boot puis chaque heure. Le bouton « Vérifier » du
    // dialog Réglages obtient un résultat immédiat ET honnête :
    // `checked:false` = le check a échoué (réseau) — l'UI ne doit PAS
    // afficher « à jour » dans ce cas (c'était le clic mort d'avant).
    let verdict = check_update(state);
    let latest = lockv(&state.update_latest).clone();
    let checked = !matches!(verdict, UpdateCheck::Unreachable);
    let sha256 =
        check_update_sha256_json(checked, latest.as_deref(), running_asset(), expected_sha256);
    json!({
        "ok": true,
        "checked": checked,
        "current": env!("CARGO_PKG_VERSION"),
        "latest": latest,
        "update_available": latest.is_some(),
        "sha256": sha256,
    })
}

pub(super) fn do_open_release_page() -> Value {
    // Ouvre la page des releases dans le navigateur par défaut de la
    // machine qui fait tourner le moteur — FIX du clic mort : dans la
    // webview Tauri (desktop), `window.open` est neutralisé, donc le
    // badge « mise à jour » et le bouton des réglages passent par ici.
    // URL FIXE sans argument : aucune surface d'injection ; non exposé
    // au gateway (le serveur n'a pas à ouvrir des navigateurs).
    const RELEASES_URL: &str = "https://github.com/DeamonDev888/mcp-control/releases/latest";
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new(probe::system_tool("rundll32"));
        c.args(["url.dll,FileProtocolHandler", RELEASES_URL]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(RELEASES_URL);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(RELEASES_URL);
        c
    };
    let opened = {
        #[cfg(any(windows, target_os = "macos", all(unix, not(target_os = "macos"))))]
        {
            probe::probe_hidden_cmd(&mut cmd);
            cmd.spawn().is_ok()
        }
        #[cfg(not(any(windows, target_os = "macos", all(unix, not(target_os = "macos")))))]
        {
            false
        }
    };
    if opened {
        json!({"ok": true, "url": RELEASES_URL})
    } else {
        json!({
            "ok": false,
            "url": RELEASES_URL,
            "error": "pas de navigateur lançable sur cette machine — ouvrez l'URL à la main",
        })
    }
}

pub(super) fn do_download_update(state: &Arc<AppState>, req: &Value) -> Value {
    // Bouton « ⬆ Mettre à jour » : téléchargement DIRECT du BON asset
    // (installateur desktop ou CLI, pour le BON OS) au lieu de la page
    // des releases. Détection : l'OS vient de la requête quand l'UI
    // connaît celui du NAVIGATEUR (la machine où atterrit le fichier —
    // cas UI servie par un moteur distant), sinon l'OS du binaire qui
    // tourne ; le type (desktop/cli) suit le binaire courant. L'URL est
    // construite UNIQUEMENT depuis la table blanche `release_asset` —
    // jamais depuis la requête. Non exposé au gateway (ouvre un
    // téléchargement).
    let kind = match std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_lowercase()))
    {
        Some(exe) if exe.contains("desktop") => "desktop",
        _ => "cli",
    };
    let os = match req.get("os").and_then(Value::as_str) {
        Some(o @ ("windows" | "macos" | "linux")) => o,
        // os fourni mais hors whitelist → refus net : JAMAIS un
        // téléchargement pour une plateforme différente de celle
        // demandée (le repli silencieux sur le moteur serait une
        // surprise) ; aucun effet de bord avant ce contrôle.
        Some(other) => {
            return json!({
                "ok": false,
                "error": format!("os inconnu : {other} (windows, macos ou linux attendus)"),
            });
        }
        None => engine_os(),
    };
    let Some(asset) = release_asset(kind, os) else {
        return json!({
            "ok": false,
            "error": format!("plateforme inconnue : {kind}/{os}"),
        });
    };
    let url =
        format!("https://github.com/DeamonDev888/mcp-control/releases/latest/download/{asset}");
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new(probe::system_tool("rundll32"));
        c.args(["url.dll,FileProtocolHandler", &url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(&url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&url);
        c
    };
    let opened = {
        #[cfg(any(windows, target_os = "macos", all(unix, not(target_os = "macos"))))]
        {
            probe::probe_hidden_cmd(&mut cmd);
            cmd.spawn().is_ok()
        }
        #[cfg(not(any(windows, target_os = "macos", all(unix, not(target_os = "macos")))))]
        {
            false
        }
    };
    add_log(
        state,
        "info",
        &format!("[maj] téléchargement {kind} pour {os} : {asset}"),
    );
    if opened {
        json!({"ok": true, "url": url, "asset": asset, "kind": kind, "os": os})
    } else {
        // l'URL reste rendue : l'UI (vrai navigateur) fait le repli
        // window.open elle-même
        json!({
            "ok": false,
            "url": url,
            "asset": asset,
            "kind": kind,
            "os": os,
            "error": "pas de navigateur lançable sur cette machine — ouvrez l'URL à la main",
        })
    }
}

pub(super) fn do_reset_state(state: &Arc<AppState>, req: &Value) -> Value {
    // Réinitialisation depuis le dialog Réglages :
    // - placement : ordre des serveurs (server_order vidé)
    // - detection : découverts + imports natifs litemcp retirés (ils
    //   reviendront à la prochaine annonce/sonde), pairs oubliés
    // - oublis   : seeds retirés durablement RÉINJECTÉS tout de suite
    //   (comme au boot) + machines SSH enregistrées oubliées
    let what = req.get("what").and_then(|x| x.as_str()).unwrap_or("");
    let mut removed_servers = 0usize;
    let mut reinjected = 0usize;
    let mut cleared: Vec<&str> = Vec::new();
    if what == "placement" || what == "tout" {
        lockv(&state.settings).server_order.clear();
        cleared.push("placement");
    }
    if what == "detection" || what == "tout" {
        {
            let mut servers = lockv(&state.servers);
            let before = servers.len();
            servers.retain(|s| s.origin != Origin::Discovered && !s.id.starts_with("litemcp-"));
            removed_servers += before - servers.len();
        }
        lockv(&state.peers).clear();
        cleared.push("detection");
    }
    if what == "oublis" || what == "tout" {
        let removed = {
            let mut st = lockv(&state.settings);
            st.ssh_hosts.clear();
            let removed = st.removed_seeds.clone();
            st.removed_seeds.clear();
            removed
        };
        clear_ssh_status_all(state);
        // réinjection immédiate (même logique que le boot) : les
        // seeds retirés durablement redeviennent visibles sans
        // attendre un redémarrage
        {
            let mut servers = lockv(&state.servers);
            for s in default_servers() {
                if removed.contains(&s.id) && !servers.iter().any(|x| x.id == s.id) {
                    servers.push(s);
                    reinjected += 1;
                }
            }
        }
        cleared.push("oublis");
    }
    if cleared.is_empty() {
        return json!({"ok": false, "error": "what inconnu (placement | detection | oublis | tout)"});
    }
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    add_log(
        state,
        "info",
        &format!(
            "[reset] {} — {} serveur(s) retiré(s), {} seed(s) réinjecté(s)",
            cleared.join("+"),
            removed_servers,
            reinjected
        ),
    );
    json!({
        "ok": true,
        "cleared": cleared,
        "removed": removed_servers,
        "reinjected": reinjected,
    })
}

pub(super) fn do_set_autostart(state: &Arc<AppState>, req: &Value) -> Value {
    let enable = req.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    let confirm = req
        .get("confirm")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    // AUDIT S4, point 6 : une instance qui n'est PAS l'installation
    // enregistrée (build de dev, autre dossier, instance de test) ne
    // réécrit pas l'entrée Run d'une autre installation sans geste
    // explicite (`confirm:true`).
    let current = std::env::current_exe()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    let recorded = autostart_recorded_path();
    if autostart_needs_confirm(recorded.as_deref(), &current) && !confirm {
        return json!({
            "ok": false,
            "needs_confirm": true,
            "recorded": recorded,
            "error": "l'entrée de démarrage appartient à une autre installation : confirmez pour la réécrire (confirm:true)",
        });
    }
    if let Err(e) = apply_autostart(state, enable) {
        return json!({
            "ok": false,
            "autostart": lockv(&state.settings).autostart,
            "active": autostart_active(),
            "error": e,
        });
    }
    lockv(&state.settings).autostart = enable;
    if let Err(e) = save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }
    json!({"ok": true, "autostart": enable, "active": autostart_active()})
}
