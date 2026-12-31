// Builders JSON de l API : état, détail, runtime + décision LAN.
// (split v0.7.20 : manage.rs reste la racine — API stable via réexport)
use super::*;

pub(super) fn now_compact() -> u64 {
    // MC-C14 : compteur monotone anti-collision sur imports rapides dans la même ms.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64 % 100_000_000)
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1000;
    base.saturating_mul(1000).saturating_add(seq)
}

pub fn start_cmd_for(srv: &Server) -> Option<StartCmd> {
    match &srv.transport {
        Transport::Stdio {
            program,
            args,
            workdir,
            env,
        } => Some(StartCmd {
            program: program.clone(),
            args: args.clone(),
            workdir: workdir.clone(),
            env: env.clone(),
        }),
        Transport::Http { .. } => srv.start_cmd.clone(),
    }
}

// ---------- sérialisation UI ----------

fn effective_container(s: &Server) -> (bool, Option<String>) {
    let (cmd_in_c, cmd_name) = crate::probe::server_cmd_in_container(s);
    let in_c = s.in_container || cmd_in_c;
    let name = if in_c {
        s.container_name.clone().or(cmd_name)
    } else {
        None
    };
    (in_c, name)
}

/// Résout `(store_id, remote_id)` pour un serveur local OU SSH.
/// - Local : `s.id = "store-<id>"` → `(Some(<id>), None)`
/// - SSH/distant : recherche dans l'instantané du pair `peers[host]` par port
///   (ou nom annoncé), sinon correspondance heuristique (ex. `swarm-control`,
///   nom exact d'un item de la Boutique).
fn resolve_store_meta(
    s: &Server,
    peers: Option<&std::collections::HashMap<String, crate::types::Peer>>,
    swarm: Option<&crate::swarm::SwarmMeta>,
) -> (Option<String>, Option<String>) {
    if let Some(sid) = s.id.strip_prefix("store-") {
        return (Some(sid.to_string()), None);
    }
    if let Transport::Http {
        host: Some(ref h),
        port,
        ..
    } = s.transport
    {
        if !crate::is_loopback_bind(h) {
            if let Some(peer_map) = peers {
                if let Some(peer) = peer_map.get(h) {
                    if let Some(arr) = peer.servers.get("servers").and_then(Value::as_array) {
                        let matched = arr
                            .iter()
                            .find(|ps| {
                                ps.get("transport").and_then(Value::as_str) == Some("http")
                                    && ps
                                        .get("transport_info")
                                        .and_then(|t| t.get("port"))
                                        .and_then(Value::as_u64)
                                        == Some(port as u64)
                            })
                            .or_else(|| {
                                let sn = s.server_name.as_deref()?;
                                arr.iter().find(|ps| {
                                    ps.get("server_name")
                                        .and_then(Value::as_str)
                                        .is_some_and(|n| n.eq_ignore_ascii_case(sn))
                                })
                            });
                        if let Some(ps) = matched {
                            if let Some(rid) = ps.get("id").and_then(Value::as_str) {
                                if let Some(sid) = rid.strip_prefix("store-") {
                                    return (Some(sid.to_string()), Some(rid.to_string()));
                                }
                                return (None, Some(rid.to_string()));
                            }
                        }
                    }
                }
            }
        }
    }
    if swarm.is_some_and(|m| m.kind == crate::swarm::SwarmKind::Instance) {
        return (Some("swarm-control".to_string()), None);
    }
    if let Some(sn) = s
        .server_name
        .as_deref()
        .map(str::trim)
        .filter(|x| !x.is_empty())
    {
        let sn_norm = sn.to_ascii_lowercase().replace('_', "-");
        if let Some(it) = super::store::find_store_item(&sn_norm) {
            if !s.via_ssh || super::store::find_github_release(it.id).is_some() {
                return (Some(it.id.to_string()), None);
            }
        }
    }
    (None, None)
}

#[cfg(test)]
pub(super) fn server_json(s: &Server, managed: bool) -> Value {
    server_json_with_meta(s, managed, None, None)
}

fn server_json_with_meta(
    s: &Server,
    managed: bool,
    swarm_class: Option<&str>,
    peers: Option<&std::collections::HashMap<String, crate::types::Peer>>,
) -> Value {
    let (ttype, extra) = match &s.transport {
        Transport::Http {
            host,
            port,
            path,
            tls,
            headers,
        } => (
            "http",
            json!({
                "host": host,
                "port": port,
                "path": path,
                "tls": tls,
                // noms SEULS : les valeurs d'en-têtes (ex. Authorization) ne sortent jamais par l'API.
                "headers": crate::types::header_names(headers),
            }),
        ),
        Transport::Stdio {
            program,
            args,
            workdir,
            env,
        } => (
            "stdio",
            json!({
                "program": program, "args": args, "workdir": workdir,
                // noms SEULS (lot 3) : les valeurs d'env ne sortent jamais par
                // /api/state ni /api/detail.
                "env": crate::types::env_names(env),
            }),
        ),
    };
    let origin = s.origin.as_str();
    let auth = crate::auth::net::server_auth_status(s);
    let (in_container, container_name) = effective_container(s);
    let start_cmd_val = s.start_cmd.as_ref().map(|c| {
        json!({
            "program": c.program, "args": c.args, "workdir": c.workdir,
            // noms SEULS (lot 3) : les valeurs d'env ne sortent jamais par l'API.
            "env": crate::types::env_names(&c.env),
        })
    });
    let mut obj = match json!({
        "id": s.id, "label": s.label, "transport": ttype, "transport_info": extra,
        "origin": origin, "enabled": s.enabled, "state": s.state.as_str(),
        "pid": s.pid, "bound_host": s.bound_host,
        "server_name": s.server_name, "version": s.version, "protocol": s.protocol,
        "tools_count": tools_actifs(s), "tools_total": s.tools.len(),
        "tools_disabled": s.tools_disabled,
        "latency_ms": s.latency_ms,
        "last_seen": s.last_seen_ts, "last_error": s.last_error,
        "can_start": s.start_cmd.is_some(), "auto_restart": s.auto_restart,
        "favorite": s.favorite,
        "sse": s.sse, "sse_endpoint": s.sse_endpoint, "ws": s.ws, "lang": s.lang,
        "framework": s.framework,
        "locked": auth.locked,
        "paired": auth.paired,
        "auth_keyid": auth.keyid,
        "auth_public_key": auth.public_key,
        "auth_fingerprint": auth.fingerprint,
        "hybrid_path": if matches!(s.transport, Transport::Stdio { .. })
            || s.via_ssh
            || matches!(&s.transport, Transport::Http { tls, headers, .. } if *tls || !headers.is_empty())
        {
            Some(format!("/mcp/s/{}", s.id))
        } else {
            None
        },
        "direct_stdio_blocked": matches!(s.transport, Transport::Stdio { .. }),
        "via_ssh": s.via_ssh,
        // contrôle du process : maintenu par CE moteur MCP Control (children) ?
        "managed": managed,
        // commande de lancement (Start/Stop) — panneau Démarrage de l'UI
        "start_cmd": start_cmd_val,
    }) {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    let swarm = crate::swarm::detect_server(s);
    obj.insert("in_container".into(), json!(in_container));
    obj.insert("container_name".into(), json!(container_name));
    obj.insert(
        "swarm_kind".into(),
        json!(swarm.as_ref().map(|m| m.kind.as_str())),
    );
    obj.insert(
        "swarm_agent".into(),
        json!(swarm.as_ref().and_then(|m| m.agent.as_deref())),
    );
    obj.insert("swarm_class".into(), json!(swarm_class));
    obj.insert(
        "swarm_instance".into(),
        json!(swarm.as_ref().and_then(|m| m.instance.as_deref())),
    );
    obj.insert(
        "swarm_bridge_port".into(),
        json!(swarm.as_ref().and_then(|m| m.bridge_port)),
    );
    obj.insert(
        "swarm_workspace".into(),
        json!(swarm.as_ref().and_then(|m| m.workspace.as_deref())),
    );
    let (store_id, remote_id) = resolve_store_meta(s, peers, swarm.as_ref());
    obj.insert("store_id".into(), json!(store_id));
    obj.insert("remote_id".into(), json!(remote_id));
    if let Some(ref sid) = store_id {
        if let Some(it) = super::store::find_store_item(sid) {
            obj.insert("store_env_vars".into(), json!(it.env_vars));
            let http_conn = super::store::find_http_store_spec(it.id).map(|c| {
                json!({
                    "default_url": c.default_url,
                    "auth_header": c.auth_header,
                    "setup_steps": c.setup_steps,
                })
            });
            obj.insert("store_http_connector".into(), json!(http_conn));
        }
    }
    Value::Object(obj)
}

/// Ids des process actuellement maintenus par MCP Control (copie —
/// évite d'imbriquer le lock children sous le lock servers).
pub(super) fn managed_ids(state: &Arc<AppState>) -> std::collections::HashSet<String> {
    lockv(&state.children).keys().cloned().collect()
}

/// Décision pure « le LAN est-il joignable ? » — testable sans réseau.
/// Un VPN fait répondre SA passerelle alors que le LAN est coupé : si tous les
/// serveurs distants échouent en réseau, on conclut LAN coupé même si le ping
/// de la passerelle passe.
pub fn lan_decision(gw: Option<bool>, distants_ko: bool) -> Option<bool> {
    match (gw, distants_ko) {
        (Some(true), true) => Some(false),
        (None, true) => Some(false),
        (g, _) => g,
    }
}

/// Mesure si le LAN répond et publie le résultat.
/// Deux signaux, car un VPN fait répondre SA passerelle tout en coupant le LAN :
/// 1. ping des passerelles par défaut (aucune ne répond = réseau coupé) ;
/// 2. état des serveurs DISTANTS : s'ils échouent tous avec une erreur réseau
///    (ssh/connect/timeout/injoignable), c'est le LAN qui est coupé, pas eux.
pub fn refresh_lan_state(state: &Arc<AppState>) {
    // P1 rang 4 : aucun serveur distant (hors loopback) ET découverte réseau
    // coupée → inutile de lancer `ipconfig.exe` + `ping.exe` toutes les 30 s.
    let net_enabled = lockv(&state.settings).network_enabled;
    let distants: Vec<(bool, Option<String>)> = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .filter(|s| {
                s.enabled
                    && matches!(
                        &s.transport,
                        Transport::Http { host: Some(h), .. } if !crate::is_loopback_bind(h)
                    )
            })
            .map(|s| (s.state == SState::Up, s.last_error.clone()))
            .collect()
    };
    if distants.is_empty() && !net_enabled {
        *lockv(&state.lan_ok) = None;
        return;
    }
    let gw = probe::lan_reachable();
    let distants_ko = !distants.is_empty()
        && distants.iter().all(|(up, err)| {
            !up && err
                .as_deref()
                .map(|e| {
                    let e = e.to_lowercase();
                    e.contains("ssh")
                        || e.contains("connect")
                        || e.contains("timed out")
                        || e.contains("injoignable")
                        || e.contains("unreachable")
                })
                .unwrap_or(false)
        });
    let reachable = lan_decision(gw, distants_ko);
    let mut slot = lockv(&state.lan_ok);
    let changed = *slot != reachable;
    *slot = reachable;
    drop(slot);
    if changed {
        match reachable {
            Some(false) => add_log(
                state,
                "warn",
                "réseau local injoignable (passerelle muette et serveurs distants en échec réseau) — \
                 VPN actif ou connexion coupée : les serveurs distants ne peuvent pas être sondés",
            ),
            Some(true) => add_log(state, "info", "réseau local joignable"),
            None => {}
        }
    }
}

/// Pairs du LAN, au format de l'écran.
fn pairs_json(peers: &std::collections::HashMap<String, crate::types::Peer>) -> Vec<Value> {
    peers
        .values()
        .map(|p| {
            json!({
                "ip": p.ip, "ui_port": p.ui_port, "last_seen": p.last_seen,
                "via_ssh": p.via_ssh,
                "stats": p.servers.get("stats"),
                "servers": p.servers.get("servers"),
            })
        })
        .collect()
}

/// `list_peers` du gateway : les pairs seuls, sans bâtir l'état complet.
pub fn peers_json(state: &Arc<AppState>) -> Value {
    let peers = pairs_json(&lockv(&state.peers));
    json!({ "peers": peers, "lan_ok": *lockv(&state.lan_ok) })
}

/// Nombre d'annonces LiteMCP non suivies. L'interface interroge l'état toutes les
/// secondes : le dossier n'est relu (et chaque PID sondé) que toutes les 3 s.
fn annonces_non_suivies(state: &Arc<AppState>) -> usize {
    let compter = || {
        litemcp_announcements(state)["announcements"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter(|a| a.get("followed").and_then(Value::as_bool) == Some(false))
                    .count()
            })
            .unwrap_or(0)
    };
    // Les tests changent le dossier d'annonces entre deux appels.
    if cfg!(test) {
        return compter();
    }
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, usize)>> =
        std::sync::Mutex::new(None);
    let mut cache = lockv(&CACHE);
    if let Some((lu, n)) = *cache {
        if lu.elapsed() < std::time::Duration::from_secs(3) {
            return n;
        }
    }
    let n = compter();
    *cache = Some((std::time::Instant::now(), n));
    n
}

pub fn state_json(state: &Arc<AppState>) -> Value {
    let managed = managed_ids(state);
    let latest = lockv(&state.update_latest).clone();
    let cli_target_ver = super::peers::engine_reference_version(state);
    // chaque verrou est pris et relâché isolément pour éviter de maintenir
    // 5 mutex simultanément (réduit la contention et tout risque d'inversion d'ordre).
    let (order, autostart, settings_val) = {
        let settings = lockv(&state.settings);
        (
            settings.server_order.clone(),
            settings.autostart,
            json!({
                "refresh_secs": settings.refresh_secs,
                "ui_port": settings.ui_port,
                "ui_bind": settings.ui_bind,
                "scan_from": settings.scan_from,
                "scan_to": settings.scan_to,
                "network_enabled": settings.network_enabled,
                "network_ports": settings.network_ports,
                "discovery_ports_only": settings.discovery_ports_only,
                "discovery_ports_excluded": settings.discovery_ports_excluded,
                "ssh_hosts": settings.ssh_hosts.iter().map(|h| {
                    let mut v = ssh_host_json(h);
                    if let (Value::Object(ref mut o), Some(st)) = (&mut v, get_ssh_status(state, &h.ip)) {
                        let up_to_date = super::peers::engine_up_to_date(&st, &cli_target_ver);
                        let cli_upd = st.cli_installed && up_to_date == Some(false);
                        o.insert("status".into(), json!({
                            "os": st.os,
                            "arch": st.arch,
                            "cli_installed": st.cli_installed,
                            "cli_path": st.cli_path,
                            "cli_version": st.cli_version,
                            "cli_running": st.cli_running,
                            "cli_port": st.cli_port,
                            "engine_up_to_date": up_to_date,
                            "engine_reference_version": cli_target_ver.as_str(),
                            "cli_update_available": cli_upd,
                            "cli_latest_version": if cli_upd { Some(cli_target_ver.as_str()) } else { None },
                            "last_check_ts": st.last_check_ts,
                            "last_error": st.last_error,
                            "latency_ms": st.latency_ms,
                            "mcp_proc_count": st.mcp_proc_count,
                            "swarm_proc_count": st.swarm_proc_count,
                            "systemd_active": st.systemd_active,
                        }));
                    }
                    v
                }).collect::<Vec<_>>(),
                // config des notifications (toast/webhook) : l'UI locale en a
                // besoin pour son panneau Réglages → Notifications. JAMAIS
                // exposée au gateway MCP, et les en-têtes ne sortent JAMAIS
                // ici (ils peuvent porter un Authorization) : seul un booléen
                // `headers_set` est rendu (audit 05 #5 : /api/state était
                // lisible sans code en loopback).
                "notify": crate::notify::to_api_json(&settings.notify),
                "tls": {
                    "compiled": crate::auth::net::tls_compiled(),
                    "active": !settings.auth.tls_fp.is_empty(),
                    "fingerprint": settings.auth.tls_fp,
                    "bind_refused": settings.auth.tls_bind_refused,
                    "notice": settings.auth.tls_notice,
                },
            }),
        )
    };
    let peers_snapshot = lockv(&state.peers).clone();
    let swarm_classes = crate::swarm::snapshot_swarm_classes(state);
    let (list, up, total, tools, swarm_instances, swarm_residents, swarm_up) = {
        let servers = lockv(&state.servers);
        // affichage : ordre préféré (glisser-déposer), non listés en dernier (stable)
        let mut list: Vec<(usize, Value)> = servers
            .iter()
            .map(|s| {
                let pos = order.iter().position(|x| x == &s.id).unwrap_or(usize::MAX);
                let cls = crate::swarm::resolve_server_swarm_class(s, &swarm_classes);
                (
                    pos,
                    server_json_with_meta(s, managed.contains(&s.id), cls, Some(&peers_snapshot)),
                )
            })
            .collect();
        list.sort_by_key(|(pos, _)| *pos);
        let list: Vec<Value> = list.into_iter().map(|(_, v)| v).collect();
        let up = servers.iter().filter(|s| s.state == SState::Up).count();
        let total = servers.len();
        // ne compte que les tools des serveurs effectivement UP (les tools mis en
        // cache d'un serveur DOWN/PORT-ONLY restent visibles dans le panneau détail
        // mais ne gonflent pas le compteur d'outils disponibles).
        let tools: usize = servers
            .iter()
            .filter(|s| s.state == SState::Up)
            .map(tools_actifs)
            .sum();
        let mut sw_inst = 0usize;
        let mut sw_res = 0usize;
        let mut sw_up = 0usize;
        let mut sw_ver: Option<String> = None;
        for s in servers.iter() {
            if let Some(m) = crate::swarm::detect_server(s) {
                match m.kind {
                    crate::swarm::SwarmKind::Instance => sw_inst += 1,
                    crate::swarm::SwarmKind::Resident => sw_res += 1,
                }
                if s.state == SState::Up {
                    sw_up += 1;
                    if sw_ver.is_none() {
                        if let Some(ref v) = s.version {
                            if !v.trim().is_empty() {
                                sw_ver = Some(v.clone());
                            }
                        }
                    }
                }
            }
        }
        if let Some(v) = sw_ver {
            crate::swarm::logos::notify_detected_version(state, &v);
        }
        (list, up, total, tools, sw_inst, sw_res, sw_up)
    };
    let logarr: Vec<Value> = {
        let log = lockv(&state.log);
        log.iter()
            .rev()
            .take(80)
            .map(|e| {
                json!({
                    "ts": e.ts, "level": e.level, "msg": e.msg
                })
            })
            .collect()
    };
    let peers_arr = pairs_json(&peers_snapshot);
    let lan = *lockv(&state.lan_ok);
    // Écran « Accès » (lot M3) : compteurs SEULEMENT — le bandeau de l'UI a
    // besoin de savoir qu'une demande attend, sans transporter de texte venu
    // d'un client par ce canal (le détail vit dans `access_list`, action
    // locale). Aucun verrou de réglages n'est tenu ici (pair::list le prend).
    let access = crate::auth::confirm::summary(state);
    // Annonces LiteMCP non suivies : lecture seule (aucune adoption ni écriture).
    let announcements_count = annonces_non_suivies(state);
    // Compteur seul : jamais de jeton, cookie ni secret de session ici.
    let sessions_active = crate::auth::session::active_count();
    // Identité publique Ed25519 de MCP Control (clé publique seule, jamais privée)
    // pour l'intégration rapide sur les sous-serveurs depuis le menu clic droit.
    let server_identity = {
        let st = lockv(&state.settings);
        st.auth.server.as_ref().map(|ident| {
            json!({
                "keyid": ident.keyid,
                "public_key": ident.public_key,
                "fingerprint": crate::auth::registry::fingerprint_of(&ident.public_key).unwrap_or_default(),
                "fingerprint_court": crate::auth::registry::short_fingerprint_of(&ident.public_key).unwrap_or_default(),
            })
        })
    };
    json!({
        "servers": list, "log": logarr,
        "latest_version": latest,
        "update_available": latest.is_some(),
        "update_status": current_update_status(),
        "autostart": autostart,
        // None = pas encore mesuré ; false = réseau local coupé (VPN le plus souvent)
        "lan_ok": lan,
        "stats": {"up": up, "total": total, "tools": tools},
        "swarm_stats": {"instances": swarm_instances, "residents": swarm_residents, "up": swarm_up},
        "swarm_logos_rev": crate::swarm::logos::revision(),
        "settings": settings_val,
        "peers": peers_arr,
        "access": access,
        "announcements_count": announcements_count,
        "sessions_active": sessions_active,
        "server_identity": server_identity,
        "local_client": crate::auth::net::local_client_status(state),
        "bridge_command": current_bridge_command(),
    })
}

pub fn detail_json(state: &Arc<AppState>, id: &str) -> Value {
    let managed = managed_ids(state);
    let peers_snapshot = lockv(&state.peers).clone();
    let swarm_classes = crate::swarm::snapshot_swarm_classes(state);
    let servers = lockv(&state.servers);
    match servers.iter().find(|s| s.id == id) {
        Some(s) => {
            let cls = crate::swarm::resolve_server_swarm_class(s, &swarm_classes);
            let mut o =
                match server_json_with_meta(s, managed.contains(&s.id), cls, Some(&peers_snapshot))
                {
                    Value::Object(o) => o,
                    _ => Map::new(),
                };
            let tools: Vec<Value> = s
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name, "desc": t.desc,
                        "input_schema": t.input_schema,
                        "disabled": s.tools_disabled.contains(&t.name),
                    })
                })
                .collect();
            o.insert("tools_list".into(), json!(tools));
            Value::Object(o)
        }
        None => json!({"ok": false, "error": "serveur inconnu"}),
    }
}

/// Variante légère de `state_json` pour `gateway::list_servers` (P1 rang 5) :
/// évite de sérialiser `log`, `peers`, `settings`, `access` et de parcourir le
/// disque (`litemcp_announcements`), filtre avant sérialisation et ne clone pas
/// le tableau `servers`.
pub fn servers_summary_json(state: &Arc<AppState>, state_filter: Option<&str>) -> Value {
    let managed = managed_ids(state);
    let order = lockv(&state.settings).server_order.clone();
    let swarm_classes = crate::swarm::snapshot_swarm_classes(state);
    let (list, up, total, tools) = {
        let servers = lockv(&state.servers);
        let up = servers.iter().filter(|s| s.state == SState::Up).count();
        let total = servers.len();
        let tools: usize = servers
            .iter()
            .filter(|s| s.state == SState::Up)
            .map(tools_actifs)
            .sum();
        let mut ordered: Vec<(usize, &Server)> = servers
            .iter()
            .filter(|s| match state_filter {
                Some(want) => s.state.as_str() == want,
                None => true,
            })
            .map(|s| {
                let pos = order.iter().position(|x| x == &s.id).unwrap_or(usize::MAX);
                (pos, s)
            })
            .collect();
        ordered.sort_by_key(|(pos, _)| *pos);
        let list: Vec<Value> = ordered
            .into_iter()
            .map(|(_, s)| {
                let cls = crate::swarm::resolve_server_swarm_class(s, &swarm_classes);
                server_json_with_meta(s, managed.contains(&s.id), cls, None)
            })
            .collect();
        (list, up, total, tools)
    };
    let lan = *lockv(&state.lan_ok);
    json!({
        "stats": {"up": up, "total": total, "tools": tools},
        "lan_ok": lan,
        "servers": list,
    })
}

/// Hash d'un serveur pour ETag `/api/state` et `/api/detail` (hors champs
/// volatils `latency_ms` et `last_seen_ts` qui changent à chaque sonde).
fn hash_server_visible<H: std::hash::Hasher>(
    s: &Server,
    managed: bool,
    swarm_class: Option<&str>,
    include_tools_list: bool,
    h: &mut H,
) {
    use std::hash::Hash;
    s.id.hash(h);
    s.label.hash(h);
    match &s.transport {
        Transport::Http {
            host,
            port,
            path,
            tls,
            headers,
        } => {
            0u8.hash(h);
            host.hash(h);
            port.hash(h);
            path.hash(h);
            tls.hash(h);
            headers.len().hash(h);
            for (k, _) in headers {
                k.hash(h);
            }
        }
        Transport::Stdio {
            program,
            args,
            workdir,
            env,
        } => {
            1u8.hash(h);
            program.hash(h);
            args.hash(h);
            workdir.hash(h);
            env.len().hash(h);
            for (k, _) in env {
                k.hash(h);
            }
        }
    }
    s.origin.as_str().hash(h);
    s.enabled.hash(h);
    s.state.as_str().hash(h);
    s.pid.hash(h);
    s.bound_host.hash(h);
    s.server_name.hash(h);
    s.version.hash(h);
    s.protocol.hash(h);
    tools_actifs(s).hash(h);
    s.tools.len().hash(h);
    s.tools_disabled.hash(h);
    s.last_error.hash(h);
    s.auto_restart.hash(h);
    s.favorite.hash(h);
    s.sse.hash(h);
    s.sse_endpoint.hash(h);
    s.ws.hash(h);
    s.lang.hash(h);
    s.framework.hash(h);
    crate::swarm::detect_server(s).hash(h);
    swarm_class.hash(h);
    let (in_container, container_name) = effective_container(s);
    in_container.hash(h);
    container_name.hash(h);
    let auth = crate::auth::net::server_auth_status(s);
    auth.locked.hash(h);
    auth.paired.hash(h);
    auth.keyid.hash(h);
    auth.public_key.hash(h);
    auth.fingerprint.hash(h);
    s.via_ssh.hash(h);
    managed.hash(h);
    match &s.start_cmd {
        Some(c) => {
            true.hash(h);
            c.program.hash(h);
            c.args.hash(h);
            c.workdir.hash(h);
            c.env.len().hash(h);
            for (k, _) in &c.env {
                k.hash(h);
            }
        }
        None => false.hash(h),
    }
    if include_tools_list {
        for t in &s.tools {
            t.name.hash(h);
            t.desc.hash(h);
            if let Some(ref sc) = t.input_schema {
                sc.to_string().hash(h);
            }
        }
    }
}

/// Empreinte stable (ETag) de `/api/state` hors horodatages volatils
/// (`latency_ms`, `last_seen_ts`, `peers[].last_seen`). Permet de répondre
/// `304 Not Modified` sans sérialiser le JSON quand rien de visible n'a changé
/// (P1 rang 3).
pub fn state_etag(state: &Arc<AppState>) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let managed = managed_ids(state);
    let (order, ssh_ips) = {
        let settings = lockv(&state.settings);
        settings.refresh_secs.hash(&mut h);
        settings.ui_port.hash(&mut h);
        settings.ui_bind.hash(&mut h);
        settings.scan_from.hash(&mut h);
        settings.scan_to.hash(&mut h);
        settings.network_enabled.hash(&mut h);
        settings.network_ports.hash(&mut h);
        settings.discovery_ports_only.hash(&mut h);
        settings.discovery_ports_excluded.hash(&mut h);
        settings.ssh_hosts.len().hash(&mut h);
        let mut ips = Vec::with_capacity(settings.ssh_hosts.len());
        for sh in &settings.ssh_hosts {
            sh.ip.hash(&mut h);
            sh.user.hash(&mut h);
            sh.port.hash(&mut h);
            sh.identity_file.hash(&mut h);
            sh.auto_install_cli.hash(&mut h);
            ips.push(sh.ip.clone());
        }
        settings.server_order.hash(&mut h);
        settings.autostart.hash(&mut h);
        settings.notify.desktop.hash(&mut h);
        settings.notify.webhook_url.hash(&mut h);
        if let Some(ref ident) = settings.auth.server {
            ident.keyid.hash(&mut h);
            ident.public_key.hash(&mut h);
        }
        settings.notify.method.hash(&mut h);
        settings.notify.min_interval_secs.hash(&mut h);
        settings.notify.states.hash(&mut h);
        settings.notify.headers.trim().is_empty().hash(&mut h);
        settings.auth.tls_fp.hash(&mut h);
        settings.auth.tls_bind_refused.hash(&mut h);
        settings.auth.tls_notice.hash(&mut h);
        (settings.server_order.clone(), ips)
    };
    for ip in &ssh_ips {
        if let Some(st) = get_ssh_status(state, ip) {
            true.hash(&mut h);
            st.os.hash(&mut h);
            st.arch.hash(&mut h);
            st.cli_installed.hash(&mut h);
            st.cli_path.hash(&mut h);
            st.cli_version.hash(&mut h);
            st.cli_running.hash(&mut h);
            st.cli_port.hash(&mut h);
            st.last_error.hash(&mut h);
        } else {
            false.hash(&mut h);
        }
    }
    {
        let swarm_classes = crate::swarm::snapshot_swarm_classes(state);
        let servers = lockv(&state.servers);
        servers.len().hash(&mut h);
        let mut idxs: Vec<(usize, usize)> = servers
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let pos = order.iter().position(|x| x == &s.id).unwrap_or(usize::MAX);
                (pos, i)
            })
            .collect();
        idxs.sort_by_key(|(pos, _)| *pos);
        for (_, i) in idxs {
            let s = &servers[i];
            let cls = crate::swarm::resolve_server_swarm_class(s, &swarm_classes);
            hash_server_visible(s, managed.contains(&s.id), cls, false, &mut h);
        }
    }
    {
        let log = lockv(&state.log);
        log.len().hash(&mut h);
        if let Some(last) = log.back() {
            last.ts.hash(&mut h);
            last.level.hash(&mut h);
            last.msg.hash(&mut h);
        }
        if let Some(first) = log.front() {
            first.ts.hash(&mut h);
            first.msg.hash(&mut h);
        }
    }
    {
        let peers = lockv(&state.peers);
        let mut keys: Vec<&String> = peers.keys().collect();
        keys.sort();
        keys.len().hash(&mut h);
        for k in keys {
            if let Some(p) = peers.get(k) {
                p.ip.hash(&mut h);
                p.ui_port.hash(&mut h);
                p.via_ssh.hash(&mut h);
                if let Some(st) = p.servers.get("stats") {
                    st.to_string().hash(&mut h);
                }
                if let Some(arr) = p.servers.get("servers").and_then(Value::as_array) {
                    arr.len().hash(&mut h);
                }
            }
        }
    }
    lockv(&state.update_latest).hash(&mut h);
    update_status_hash(&mut h);
    (*lockv(&state.lan_ok)).hash(&mut h);
    let access = crate::auth::confirm::summary(state);
    access.to_string().hash(&mut h);
    let announcements_count = annonces_non_suivies(state);
    announcements_count.hash(&mut h);
    crate::auth::session::active_count().hash(&mut h);
    format!("\"s-{:016x}\"", h.finish())
}

/// Empreinte stable (ETag) de `/api/detail?id=...` hors horodatages volatils.
pub fn detail_etag(state: &Arc<AppState>, id: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let managed = managed_ids(state);
    let swarm_classes = crate::swarm::snapshot_swarm_classes(state);
    let servers = lockv(&state.servers);
    match servers.iter().find(|s| s.id == id) {
        Some(s) => {
            true.hash(&mut h);
            let cls = crate::swarm::resolve_server_swarm_class(s, &swarm_classes);
            hash_server_visible(s, managed.contains(&s.id), cls, true, &mut h);
        }
        None => {
            false.hash(&mut h);
            id.hash(&mut h);
        }
    }
    format!("\"d-{:016x}\"", h.finish())
}
