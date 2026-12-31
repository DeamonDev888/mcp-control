// Pairs MCP Control du LAN et machines distantes (SSH).
// (split v0.7.20 : manage.rs reste la racine — API stable via réexport)
use super::*;

fn ssh_status_slot() -> &'static std::sync::Mutex<
    std::collections::HashMap<(usize, String), crate::types::SshHostStatus>,
> {
    static SLOT: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(usize, String), crate::types::SshHostStatus>>,
    > = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn get_ssh_status(state: &Arc<AppState>, ip: &str) -> Option<crate::types::SshHostStatus> {
    let key = (Arc::as_ptr(state) as usize, ip.to_string());
    lockv(ssh_status_slot()).get(&key).cloned()
}

pub fn set_ssh_status(state: &Arc<AppState>, ip: &str, status: crate::types::SshHostStatus) {
    let key = (Arc::as_ptr(state) as usize, ip.to_string());
    lockv(ssh_status_slot()).insert(key, status);
}

pub fn clear_ssh_status_one(state: &Arc<AppState>, ip: &str) {
    let key = (Arc::as_ptr(state) as usize, ip.to_string());
    lockv(ssh_status_slot()).remove(&key);
    crate::ssh_pool::invalidate_host(ip);
}

pub fn clear_ssh_status_all(state: &Arc<AppState>) {
    let key_ptr = Arc::as_ptr(state) as usize;
    lockv(ssh_status_slot()).retain(|(ptr, _), _| *ptr != key_ptr);
}

fn ssh_host_lock_slot() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, std::sync::Arc<std::sync::Mutex<()>>>,
> {
    static SLOT: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn ssh_host_mutex(ip: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    let key = ip.trim().to_ascii_lowercase();
    let mut map = lockv(ssh_host_lock_slot());
    map.entry(key)
        .or_insert_with(|| std::sync::Arc::new(std::sync::Mutex::new(())))
        .clone()
}

/// Ne saute notre propre port UI QUE sur les adresses loopback locales — jamais
/// sur une IP distante du LAN (deux machines avec le même port 5090 par défaut).
pub(crate) fn should_skip_peer_port(ip: &str, port: u16, own_port: u16) -> bool {
    port == own_port && crate::is_loopback_bind(ip)
}

pub fn discover_peers(state: &Arc<AppState>) {
    if !lockv(&state.settings).network_enabled {
        return;
    }
    crate::auth::net::set_config_path(&state.config_path);
    let ports = lockv(&state.settings).network_ports.clone();
    let own_port = lockv(&state.settings).ui_port;
    let prefixes = network_prefixes();
    let my_ips: Vec<String> = crate::manage::local_ips();
    let mut hosts: Vec<String> = vec!["127.0.0.1".to_string()]; // autres instances locales
    if !super::scans::local_discovery_disabled() {
        for (prefix, self_ip) in &prefixes {
            for h in probe::arp_hosts(prefix, self_ip) {
                if !hosts.contains(&h) {
                    hosts.push(h);
                }
            }
        }
    }
    // une cible qui est une de NOS ips sur NOTRE port UI = nous-mêmes -> skip
    hosts.retain(|h| !(my_ips.contains(h)));
    // Pairs déjà appairés (`auth/clients/*.pin.json`) : sondés même s'ils ne
    // sont pas dans le cache ARP ou s'ils utilisent un port UI non standard.
    let pinned_targets =
        crate::auth::net::pinned_peer_targets(&crate::auth::net::current_config_dir());
    for (h, _) in &pinned_targets {
        if !hosts.contains(h) {
            hosts.push(h.clone());
        }
    }
    add_log(
        state,
        "info",
        &format!(
            "pairs : sondage {} cibles (ARP + loopback) sur ports UI {:?}",
            hosts.len(),
            ports
        ),
    );

    use std::sync::atomic::{AtomicU32, Ordering};
    let new_peers = std::sync::Arc::new(AtomicU32::new(0));
    // secret partagé : la sonde de pairs présente NOTRE code d'accès (le pair doit
    // avoir la même valeur dans son config.json pour accepter /api/state)
    let access = lockv(&state.settings).api_access.clone();
    let mut handles = Vec::new();
    for ip in hosts {
        let mut target_ports = ports.clone();
        for (ph, pp) in &pinned_targets {
            if ph == &ip && !target_ports.contains(pp) {
                target_ports.push(*pp);
            }
        }
        let my_ips = my_ips.clone();
        let state = state.clone();
        let new_peers = new_peers.clone();
        let access = access.clone();
        handles.push(std::thread::spawn(move || {
            for port in &target_ports {
                if should_skip_peer_port(&ip, *port, own_port)
                    || (*port == own_port && my_ips.contains(&ip))
                {
                    continue;
                } // ne jamais se sonder soi-même sur notre port
                let pr = probe::probe_peer(&ip, *port, access.as_deref());
                if pr.alive {
                    if let Some(servers) = pr.servers {
                        let count = servers
                            .get("stats")
                            .and_then(|s| s.get("total"))
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        let mut peers = lockv(&state.peers);
                        let is_new = !peers.contains_key(&ip);
                        let keep_via_ssh = peers.get(&ip).is_some_and(|p| p.via_ssh);
                        peers.insert(
                            ip.clone(),
                            crate::types::Peer {
                                ip: ip.clone(),
                                ui_port: *port,
                                last_seen: crate::types::now_ts(),
                                servers,
                                via_ssh: keep_via_ssh,
                            },
                        );
                        drop(peers);
                        if is_new {
                            new_peers.fetch_add(1, Ordering::Relaxed);
                        }
                        add_log(
                            &state,
                            "info",
                            &format!(
                                "[pairs] MCP Control détecté sur {}:{} ({} serveurs)",
                                ip, port, count
                            ),
                        );
                        break;
                    }
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let total = lockv(&state.peers).len();
    let nouveaux = new_peers.load(Ordering::Relaxed);
    add_log(
        state,
        "info",
        &format!(
            "pairs : {} peer(s) connu(s) ({} nouveau(x))",
            total, nouveaux
        ),
    );
}

/// Extrait une commande de lancement (`start_cmd`) assainie depuis un instantané
/// JSON de pair (sans jamais transporter de valeurs d'env secrètes).
pub(crate) fn extract_peer_start_cmd(s: &Value) -> Option<StartCmd> {
    let sc = s.get("start_cmd").and_then(Value::as_object)?;
    let program = sc
        .get("program")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())?
        .to_string();
    let args: Vec<String> = sc
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let workdir = sc
        .get("workdir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(String::from);
    Some(StartCmd {
        program,
        args,
        workdir,
        env: Vec::new(),
    })
}

/// Importe depuis un pair tous les serveurs HTTP qu'on n'a pas encore (host:ip).
#[allow(unused_must_use)]
pub fn import_peer(state: &Arc<AppState>, ip: &str) -> Value {
    let snapshot = {
        let peers = lockv(&state.peers);
        peers
            .get(ip)
            .map(|p| (p.ui_port, p.via_ssh, p.servers.clone()))
    };
    let (ui_port, peer_via_ssh, snapshot) = match snapshot {
        Some(x) => x,
        None => return json!({"ok": false, "error": "pair inconnu"}),
    };
    let in_ssh_hosts = lockv(&state.settings).ssh_hosts.iter().any(|h| h.ip == ip);
    let mut added = 0usize;
    if let Some(arr) = snapshot.get("servers").and_then(|x| x.as_array()) {
        for s in arr {
            if s.get("transport").and_then(|x| x.as_str()) != Some("http") {
                continue;
            }
            if s.get("enabled") == Some(&json!(false)) {
                continue;
            }
            if s.get("server_name")
                .and_then(|x| x.as_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("mcp-control"))
            {
                continue;
            }
            let (raw_host, port, path, tls, name, version) = (
                s.get("transport_info")
                    .and_then(|t| t.get("host"))
                    .and_then(|x| x.as_str())
                    .map(String::from),
                s.get("transport_info")
                    .and_then(|t| t.get("port"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0) as u16,
                s.get("transport_info")
                    .and_then(|t| t.get("path"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("/mcp")
                    .to_string(),
                s.get("transport_info")
                    .and_then(|t| t.get("tls"))
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                s.get("server_name")
                    .and_then(|x| x.as_str())
                    .map(String::from),
                s.get("version").and_then(|x| x.as_str()).map(String::from),
            );
            let in_container = s
                .get("in_container")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let container_name = s
                .get("container_name")
                .and_then(|x| x.as_str())
                .map(String::from);
            let peer_start_cmd = if peer_via_ssh || in_ssh_hosts {
                extract_peer_start_cmd(s)
            } else {
                None
            };
            if port == 0 {
                continue;
            }
            let is_local_on_peer = raw_host
                .as_deref()
                .map(|h| crate::is_loopback_bind(h) || matches!(h, "0.0.0.0" | "::" | "[::]" | "*"))
                .unwrap_or(true);
            // host local côté pair → réécrire vers l'IP du pair si ce n'est pas notre machine
            let host = if is_local_on_peer {
                if crate::is_loopback_bind(ip) {
                    continue; // même machine : localhost reste localhost
                }
                ip.to_string()
            } else {
                raw_host.unwrap_or_else(|| ip.to_string())
            };
            let import_via_ssh = peer_via_ssh || (is_local_on_peer && in_ssh_hosts);
            let mut servers = lockv(&state.servers);
            let already = servers.iter().any(|srv| {
                matches!(&srv.transport,
                Transport::Http { host: Some(h), port: p, .. } if h == &host && p == &port)
            });
            if already {
                continue;
            }
            let id = format!("net-{}.{}", host, port);
            if servers.iter().any(|s| s.id == id) {
                continue;
            }
            servers.push(Server {
                id,
                label: name.clone().unwrap_or_else(|| format!("{}:{}", host, port)),
                transport: Transport::Http {
                    host: Some(host.clone()),
                    port,
                    path,
                    tls,
                    headers: Vec::new(),
                },
                origin: Origin::Discovered,
                enabled: true,
                state: SState::Down,
                auto_restart: true,
                favorite: false,
                pid: None,
                bound_host: None,
                server_name: name,
                version,
                protocol: None,
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container,
                container_name,
                via_ssh: import_via_ssh,
                tools: vec![],
                latency_ms: None,
                last_seen_ts: None,
                last_error: None,
                start_cmd: peer_start_cmd,
                tools_disabled: vec![],
            });
            added += 1;
        }
    }
    drop(snapshot);
    save_config(state);
    add_log(
        state,
        "info",
        &format!(
            "[pairs] import depuis {} (UI {}) : {} serveur(s) ajouté(s)",
            ip, ui_port, added
        ),
    );
    json!({"ok": true, "added": added})
}

// ---------- découverte SSH et bootstrap CLI d'une machine distante ----------

/// Premier contact / bootstrap SSH avec une machine distante :
/// 1. Inspecte OS, architecture, présence et état du CLI `mcp-control` ;
/// 2. Si absent et `auto_install_cli` (ou `force_install`), télécharge et installe
///    le binaire CLI officiel vérifié par SHA-256 ;
/// 3. S'assure que le moteur CLI tourne sur la machine distante ;
/// 4. Remonte son catalogue dans `state.peers` (`via_ssh: true`).
pub fn ssh_bootstrap(
    state: &Arc<AppState>,
    host_cfg: &crate::types::SshHost,
    force_install: bool,
) -> Value {
    ssh_bootstrap_opts(state, host_cfg, force_install, false)
}

/// Variante avec `force_update` : permet aussi de mettre à jour un CLI déjà installé
/// vers la dernière release GitHub vérifiée par SHA-256 et de le redémarrer.
pub fn ssh_bootstrap_opts(
    state: &Arc<AppState>,
    host_cfg: &crate::types::SshHost,
    force_install: bool,
    force_update: bool,
) -> Value {
    let host_lock = ssh_host_mutex(&host_cfg.ip);
    let _host_guard = lockv(&host_lock);
    ssh_bootstrap_opts_locked(state, host_cfg, force_install, force_update)
}

/// Version de référence des moteurs `mcp-control` : dernière release connue, sinon
/// la version de ce moteur.
pub(super) fn engine_reference_version(state: &Arc<AppState>) -> String {
    lockv(&state.update_latest)
        .clone()
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// Le moteur distant est-il à jour ? `None` : version inconnue (moteur absent,
/// arrêté ou muet), donc aucun verdict.
pub(super) fn engine_up_to_date(
    status: &crate::types::SshHostStatus,
    reference: &str,
) -> Option<bool> {
    status
        .cli_version
        .as_deref()
        .map(|cur| !version_newer(reference, cur))
}

/// Journalise le verdict de version après un contact SSH réussi.
fn log_engine_version(state: &Arc<AppState>, ip: &str, status: &crate::types::SshHostStatus) {
    let reference = engine_reference_version(state);
    let Some(ok) = engine_up_to_date(status, &reference) else {
        return;
    };
    let cur = status.cli_version.as_deref().unwrap_or("?");
    if ok {
        add_log(
            state,
            "info",
            &format!("[ssh {ip}] moteur MCP Control à jour (v{cur})"),
        );
    } else {
        add_log(
            state,
            "warn",
            &format!("[ssh {ip}] moteur MCP Control obsolète : v{cur}, v{reference} disponible"),
        );
    }
}

fn status_from_env(env: &probe::RemoteEnvInfo, latency_ms: u64) -> crate::types::SshHostStatus {
    crate::types::SshHostStatus {
        os: Some(env.os.clone()),
        arch: Some(env.arch.clone()),
        cli_installed: env.cli_path.is_some(),
        cli_path: env.cli_path.clone(),
        cli_version: env.cli_version.clone(),
        cli_running: env.cli_running,
        cli_port: env.cli_port,
        last_check_ts: Some(crate::types::now_ts()),
        last_error: None,
        latency_ms: Some(latency_ms),
        mcp_proc_count: env.mcp_proc_count,
        swarm_proc_count: env.swarm_proc_count,
        systemd_active: env.systemd_active,
    }
}

fn status_json(st: &crate::types::SshHostStatus, ok: bool, ssh_ok: bool) -> Value {
    json!({
        "ok": ok,
        "ssh_ok": ssh_ok,
        "os": st.os,
        "arch": st.arch,
        "cli_installed": st.cli_installed,
        "cli_path": st.cli_path,
        "cli_version": st.cli_version,
        "cli_running": st.cli_running,
        "cli_port": st.cli_port,
        "latency_ms": st.latency_ms,
        "mcp_proc_count": st.mcp_proc_count,
        "swarm_proc_count": st.swarm_proc_count,
        "systemd_active": st.systemd_active,
        "error": st.last_error,
    })
}

/// Teste la connexion SSH d'une machine et collecte ses diagnostics complets
/// (latence, OS/arch, CLI, port, nombre de processus, service systemd) sans
/// rien installer ni redémarrer.
pub fn ssh_test_host(state: &Arc<AppState>, host_cfg: &crate::types::SshHost) -> Value {
    let host_lock = ssh_host_mutex(&host_cfg.ip);
    let _host_guard = lockv(&host_lock);
    let ip = host_cfg.ip.as_str();
    let user = host_cfg.user.as_str();
    let target = probe::SshTarget::from_host(host_cfg);
    let started = std::time::Instant::now();
    let env = match probe::ssh_inspect_remote(&target, 8) {
        Ok(e) => e,
        Err(e) => {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let st = crate::types::SshHostStatus {
                last_check_ts: Some(crate::types::now_ts()),
                last_error: Some(e.clone()),
                latency_ms: Some(elapsed_ms),
                ..Default::default()
            };
            set_ssh_status(state, ip, st.clone());
            add_log(
                state,
                "warn",
                &format!("[ssh {user}@{ip}] test échoué : {e}"),
            );
            return status_json(&st, false, false);
        }
    };
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let status = status_from_env(&env, elapsed_ms);
    set_ssh_status(state, ip, status.clone());
    add_log(
        state,
        "info",
        &format!(
            "[ssh {ip}] test OK ({}/{} — {} ms, CLI {})",
            env.os,
            env.arch,
            elapsed_ms,
            if status.cli_running {
                format!("actif :{}", status.cli_port.unwrap_or(5090))
            } else if status.cli_installed {
                "installé (arrêté)".to_string()
            } else {
                "absent".to_string()
            }
        ),
    );
    log_engine_version(state, ip, &status);
    status_json(&status, true, true)
}

/// Contrôle du daemon `mcp-control` distant via SSH (`start` | `restart` | `stop` | `dedup`).
pub fn ssh_cli_control(state: &Arc<AppState>, host_cfg: &crate::types::SshHost, op: &str) -> Value {
    if !matches!(op, "start" | "restart" | "stop" | "dedup") {
        return json!({"ok": false, "error": "opération CLI invalide (start | restart | stop | dedup)"});
    }
    let host_lock = ssh_host_mutex(&host_cfg.ip);
    let _host_guard = lockv(&host_lock);
    let ip = host_cfg.ip.as_str();
    let target = probe::SshTarget::from_host(host_cfg);
    let started = std::time::Instant::now();
    let env = match probe::ssh_inspect_remote(&target, 8) {
        Ok(e) => e,
        Err(e) => {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let st = crate::types::SshHostStatus {
                last_check_ts: Some(crate::types::now_ts()),
                last_error: Some(e.clone()),
                latency_ms: Some(elapsed_ms),
                ..Default::default()
            };
            set_ssh_status(state, ip, st.clone());
            return status_json(&st, false, false);
        }
    };

    let mut killed_dups: Option<u32> = None;
    let action_res: Result<(), String> = match op {
        "stop" => probe::ssh_stop_cli(&target, &env.os, env.cli_port, true),
        "start" => match env.cli_path.as_deref() {
            Some(p) => probe::ssh_ensure_cli_running(&target, &env.os, p).map(|_| ()),
            None => Err("CLI mcp-control non installé sur la machine distante".to_string()),
        },
        "restart" => match env.cli_path.as_deref() {
            Some(p) => probe::ssh_restart_cli(&target, &env.os, p, env.cli_port).map(|_| ()),
            None => Err("CLI mcp-control non installé sur la machine distante".to_string()),
        },
        "dedup" => match probe::ssh_dedup_cli(&target, &env.os, env.cli_port) {
            Ok(n) => {
                killed_dups = Some(n);
                Ok(())
            }
            Err(e) => Err(e),
        },
        _ => unreachable!(),
    };
    if let Err(e) = action_res {
        let mut st = status_from_env(&env, started.elapsed().as_millis() as u64);
        st.last_error = Some(e.clone());
        set_ssh_status(state, ip, st.clone());
        add_log(state, "warn", &format!("[ssh {ip}] CLI {op} échoué : {e}"));
        return status_json(&st, false, true);
    }

    // Re-inspecte pour retourner l'état réel (port actif, nombre de procs, systemd).
    let t2 = std::time::Instant::now();
    let final_status = match probe::ssh_inspect_remote(&target, 8) {
        Ok(env2) => status_from_env(&env2, t2.elapsed().as_millis() as u64),
        Err(e) => {
            let mut st = status_from_env(&env, started.elapsed().as_millis() as u64);
            st.last_error = Some(e);
            st
        }
    };
    set_ssh_status(state, ip, final_status.clone());
    if !final_status.cli_running {
        lockv(&state.peers).remove(ip);
    }
    add_log(state, "info", &format!("[ssh {ip}] CLI {op} effectué"));
    let mut out = status_json(&final_status, true, true);
    out["op"] = json!(op);
    if let Some(k) = killed_dups {
        out["killed"] = json!(k);
    }
    out
}

fn ssh_bootstrap_opts_locked(
    state: &Arc<AppState>,
    host_cfg: &crate::types::SshHost,
    force_install: bool,
    force_update: bool,
) -> Value {
    let ip = host_cfg.ip.as_str();
    let user = host_cfg.user.as_str();
    let target = probe::SshTarget::from_host(host_cfg);

    // Cache TTL 60 s : si la machine a déjà été inspectée récemment avec succès
    // (CLI actif, sans erreur) et qu'aucune install/MAJ forcée n'est demandée,
    // on évite une session SSH redondante avant `netstat` + `probe`.
    const INSPECT_CACHE_TTL_SECS: u64 = 60;
    if !force_install && !force_update {
        if let Some(cached) = get_ssh_status(state, ip) {
            let fresh = cached.last_check_ts.is_some_and(|ts| {
                crate::types::now_ts().saturating_sub(ts) < INSPECT_CACHE_TTL_SECS
            });
            if fresh && cached.last_error.is_none() && cached.cli_running {
                super::scans::ssh_host_record_ok(ip);
                return status_json(&cached, true, true);
            }
        }
    }

    add_log(
        state,
        "info",
        &format!("[ssh] connexion à {user}@{ip} — inspection de la machine et du CLI…"),
    );
    let started = std::time::Instant::now();
    // TODO(russh): Quand le pool `russh` sera actif, cet appel passera sur un
    // canal multiplexé sans handshake, et si le CLI distant répond déjà en HTTP
    // sur le tunnel `russh` (`direct-tcpip`), on pourra lire son statut directement.
    let env = match probe::ssh_inspect_remote(&target, 8) {
        Ok(e) => {
            super::scans::ssh_host_record_ok(ip);
            e
        }
        Err(e) => {
            super::scans::ssh_host_record_fail(ip);
            let st = crate::types::SshHostStatus {
                last_check_ts: Some(crate::types::now_ts()),
                last_error: Some(e.clone()),
                latency_ms: Some(started.elapsed().as_millis() as u64),
                ..Default::default()
            };
            set_ssh_status(state, ip, st);
            add_log(state, "warn", &e);
            return json!({"ok": false, "ssh_ok": false, "error": e});
        }
    };

    let mut status = status_from_env(&env, started.elapsed().as_millis() as u64);
    set_ssh_status(state, ip, status.clone());

    let was_running = status.cli_running;
    let prev_port = status.cli_port;
    let mut updated_cli = false;
    let mut engine_started = false;
    if force_update || (!status.cli_installed && (host_cfg.auto_install_cli || force_install)) {
        add_log(
            state,
            "info",
            &format!(
                "[ssh {ip}] {} ({}/{}) — recherche du binaire officiel…",
                if force_update && status.cli_installed {
                    "mise à jour du CLI mcp-control"
                } else {
                    "CLI mcp-control absent"
                },
                env.os,
                env.arch
            ),
        );
        match latest_cli_download(&env.os, &env.arch) {
            Ok((tag, url, sha256)) => {
                let target_ver = tag.strip_prefix('v').unwrap_or(&tag).to_string();
                let already_latest = force_update
                    && status.cli_installed
                    && status
                        .cli_version
                        .as_deref()
                        .is_some_and(|cur| !version_newer(&target_ver, cur));
                if already_latest {
                    add_log(
                        state,
                        "info",
                        &format!("[ssh {ip}] CLI mcp-control déjà à jour (v{target_ver})"),
                    );
                } else {
                    add_log(
                        state,
                        "info",
                        &format!(
                            "[ssh {ip}] {} du CLI mcp-control {tag} ({}/{}) avec vérification SHA-256…",
                            if status.cli_installed { "mise à jour" } else { "installation" },
                            env.os,
                            env.arch
                        ),
                    );
                    match probe::ssh_install_cli(&target, &env.os, &url, &sha256) {
                        Ok(installed_path) => {
                            status.cli_installed = true;
                            status.cli_path = Some(installed_path);
                            status.cli_version = Some(target_ver);
                            status.last_error = None;
                            updated_cli = true;
                            add_log(
                                state,
                                "info",
                                &format!(
                                    "[ssh {ip}] CLI mcp-control {tag} installé et vérifié ({})",
                                    status.cli_path.as_deref().unwrap_or("")
                                ),
                            );
                        }
                        Err(e) => {
                            status.last_error = Some(e.clone());
                            add_log(
                                state,
                                "warn",
                                &format!(
                                    "[ssh {ip}] installation/mise à jour auto du CLI échouée : {e}"
                                ),
                            );
                        }
                    }
                }
            }
            Err(e) => {
                status.last_error = Some(e.clone());
                add_log(
                    state,
                    "info",
                    &format!("[ssh {ip}] installation/mise à jour auto du CLI ignorée : {e}"),
                );
            }
        }
        status.last_check_ts = Some(crate::types::now_ts());
        set_ssh_status(state, ip, status.clone());
    }

    if let Some(ref cli_path) = status.cli_path.clone() {
        if updated_cli && was_running {
            match probe::ssh_restart_cli(&target, &env.os, cli_path, prev_port) {
                Ok(port) => {
                    engine_started = true;
                    status.cli_running = true;
                    status.cli_port = Some(port);
                    status.last_error = None;
                    add_log(
                        state,
                        "info",
                        &format!(
                            "[ssh {ip}] moteur CLI mcp-control redémarré sur 127.0.0.1:{port}"
                        ),
                    );
                }
                Err(e) => {
                    status.last_error = Some(e.clone());
                    add_log(
                        state,
                        "warn",
                        &format!("[ssh {ip}] redémarrage du CLI distant impossible : {e}"),
                    );
                }
            }
            status.last_check_ts = Some(crate::types::now_ts());
            set_ssh_status(state, ip, status.clone());
        } else if !status.cli_running {
            match probe::ssh_ensure_cli_running(&target, &env.os, cli_path) {
                Ok(port) => {
                    engine_started = true;
                    status.cli_running = true;
                    status.cli_port = Some(port);
                    status.last_error = None;
                    add_log(
                        state,
                        "info",
                        &format!("[ssh {ip}] moteur CLI mcp-control démarré sur 127.0.0.1:{port}"),
                    );
                }
                Err(e) => {
                    status.last_error = Some(e.clone());
                    add_log(
                        state,
                        "warn",
                        &format!("[ssh {ip}] démarrage du CLI distant impossible : {e}"),
                    );
                }
            }
            status.last_check_ts = Some(crate::types::now_ts());
            set_ssh_status(state, ip, status.clone());
        }
    }

    // La version vient du moteur en marche : un moteur que l'on vient de lancer ne
    // l'avait pas encore annoncée lors de l'inspection initiale.
    if engine_started {
        if let Ok(env2) = probe::ssh_inspect_remote(&target, 8) {
            if env2.cli_version.is_some() {
                status.cli_version = env2.cli_version;
                set_ssh_status(state, ip, status.clone());
            }
        }
    }
    log_engine_version(state, ip, &status);

    let cfg_dir_fallback = env.cli_config_dir.clone().or_else(|| {
        status
            .cli_path
            .as_deref()
            .and_then(|p| p.rsplit_once(['/', '\\']).map(|(d, _)| d.to_string()))
    });

    if let Some(port) = status.cli_port.filter(|_| status.cli_running) {
        if let Some(snap) = probe::ssh_read_remote_peer_state(
            &target,
            &env.os,
            status.cli_path.as_deref(),
            cfg_dir_fallback.as_deref(),
            port,
        ) {
            let count = snap
                .get("stats")
                .and_then(|s| s.get("total"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let mut peers = lockv(&state.peers);
            peers.insert(
                ip.to_string(),
                crate::types::Peer {
                    ip: ip.to_string(),
                    ui_port: port,
                    last_seen: crate::types::now_ts(),
                    servers: snap,
                    via_ssh: true,
                },
            );
            drop(peers);
            add_log(
                state,
                "info",
                &format!(
                    "[ssh {ip}] instance MCP Control distante détectée via SSH (:{port}, {count} serveur(s))"
                ),
            );
        }
    }

    if force_install
        && status.last_error.is_some()
        && (!status.cli_installed || !status.cli_running)
    {
        return status_json(&status, false, true);
    }

    status_json(&status, true, true)
}

/// Découverte SSH complète d'une machine distante enregistrée (`SshHost`).
// TODO(russh): Avec `russh`, `ssh_bootstrap_opts_locked` + `ssh_netstat_target` +
// `ssh_probe_mcp_batch_target` partageront la même connexion SSH persistante
// (0 handshake supplémentaire) — voire seront remplacés par un appel direct au
// CLI `mcp-control` distant via un canal `direct-tcpip` quand il est UP.
pub fn ssh_discover_host(state: &Arc<AppState>, host_cfg: &crate::types::SshHost) -> Value {
    let host_lock = ssh_host_mutex(&host_cfg.ip);
    let _host_guard = lockv(&host_lock);
    let ip = host_cfg.ip.as_str();
    let target = probe::SshTarget::from_host(host_cfg);

    let boot = ssh_bootstrap_opts_locked(state, host_cfg, false, false);
    if boot.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        return boot;
    }

    let cli_port = get_ssh_status(state, ip).and_then(|s| s.cli_port);
    let mut ports = match probe::ssh_netstat_target(&target, 8) {
        Ok(p) => p,
        Err(e) => {
            add_log(state, "warn", &e);
            return json!({"ok": false, "error": e});
        }
    };
    if let Some(cp) = cli_port {
        ports.retain(|&p| p != cp);
    }

    let mut candidate_paths: Vec<String> = vec!["/mcp".to_string()];
    {
        let peers = lockv(&state.peers);
        if let Some(p) = peers.get(ip) {
            if let Some(arr) = p.servers.get("servers").and_then(|x| x.as_array()) {
                for s in arr {
                    if let Some(path) = s
                        .get("transport_info")
                        .and_then(|t| t.get("path"))
                        .and_then(|x| x.as_str())
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                    {
                        if !candidate_paths.iter().any(|c| c == path) {
                            candidate_paths.push(path.to_string());
                        }
                    }
                }
            }
        }
    }
    {
        let servers = lockv(&state.servers);
        for s in servers.iter() {
            if s.via_ssh {
                if let Transport::Http {
                    host: Some(ref h),
                    ref path,
                    ..
                } = s.transport
                {
                    if h == ip
                        && !path.trim().is_empty()
                        && !candidate_paths.iter().any(|c| c == path)
                    {
                        candidate_paths.push(path.clone());
                    }
                }
            }
        }
    }
    let path_refs: Vec<&str> = candidate_paths.iter().map(String::as_str).collect();

    add_log(
        state,
        "info",
        &format!(
            "[ssh {ip}] {} port(s) en écoute (système écarté) — sonde MCP depuis la machine…",
            ports.len()
        ),
    );
    let found = match probe::ssh_probe_mcp_batch_target(&target, &ports, &path_refs, 2) {
        Ok(f) => f,
        Err(e) => {
            add_log(state, "warn", &e);
            return json!({"ok": false, "error": e});
        }
    };
    let peer_snapshot_servers: Vec<Value> = {
        let peers = lockv(&state.peers);
        peers
            .get(ip)
            .and_then(|p| p.servers.get("servers"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut serveurs: Vec<Value> = Vec::new();
    let mut imported = 0usize;
    let mut to_poll: Vec<String> = Vec::new();
    for (port, path, v) in &found {
        let peer_match = peer_snapshot_servers.iter().find(|ps| {
            ps.get("transport").and_then(Value::as_str) == Some("http")
                && ps
                    .get("transport_info")
                    .and_then(|t| t.get("port"))
                    .and_then(Value::as_u64)
                    == Some(*port as u64)
        });
        let peer_start_cmd = peer_match.and_then(extract_peer_start_cmd);
        let peer_in_container = peer_match
            .and_then(|ps| ps.get("in_container"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let peer_container_name = peer_match
            .and_then(|ps| ps.get("container_name"))
            .and_then(Value::as_str)
            .map(String::from);
        let peer_lang = peer_match
            .and_then(|ps| ps.get("lang"))
            .and_then(Value::as_str)
            .map(String::from);
        let peer_framework = peer_match
            .and_then(|ps| ps.get("framework"))
            .and_then(Value::as_str)
            .map(String::from);
        let peer_sse = peer_match
            .and_then(|ps| ps.get("sse"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let peer_sse_endpoint = peer_match
            .and_then(|ps| ps.get("sse_endpoint"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let peer_ws = peer_match
            .and_then(|ps| ps.get("ws"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let peer_pid = peer_match
            .and_then(|ps| ps.get("pid"))
            .and_then(Value::as_u64)
            .and_then(|p| u32::try_from(p).ok());
        let res = v.get("result").cloned().unwrap_or(json!({}));
        let si = res.get("serverInfo").cloned().unwrap_or(json!({}));
        let raw_name = si.get("name").and_then(|x| x.as_str());
        if raw_name.is_some_and(|n| n.eq_ignore_ascii_case("mcp-control")) {
            continue;
        }
        let name = raw_name
            .map(String::from)
            .unwrap_or_else(|| format!("{ip}:{port}"));
        let version = si.get("version").and_then(|x| x.as_str()).map(String::from);
        let protocol = res
            .get("protocolVersion")
            .and_then(|x| x.as_str())
            .map(String::from);
        let lang_hint =
            probe::detect_lang_http(&probe::RespHead::default(), raw_name).or(peer_lang);
        let framework = peer_framework.or_else(|| {
            crate::frameworks::detect(
                raw_name,
                protocol.as_deref(),
                false,
                peer_sse,
                peer_sse_endpoint,
                lang_hint.as_deref(),
            )
            .map(|f| f.id.to_string())
        });
        let lang = lang_hint.or_else(|| {
            framework
                .as_deref()
                .and_then(|fid| crate::frameworks::by_id(fid))
                .map(|f| f.lang.to_string())
        });
        let id = format!("net-{ip}.{port}");
        let mut servers = lockv(&state.servers);
        // DÉ-DUPLICATION SSH : un même serveur (même nom + même machine)
        // ne doit créer qu'UNE entrée. On cherche d'abord l'exact
        // (hôte+port), puis le même nom sur la même machine (le serveur a
        // changé de port) — sinon chaque import recrée un doublon.
        let existing_idx = {
            let mut hit: Option<usize> = None;
            for (i, sv) in servers.iter().enumerate() {
                // une entrée désactivée par l'utilisateur ne doit jamais être
                // détournée ni rafraîchie par la découverte SSH
                if !sv.enabled {
                    continue;
                }
                let same_port = matches!(&sv.transport,
                    Transport::Http { host: Some(h), port: sp, .. } if h == ip && sp == port);
                let same_name = raw_name.is_some()
                    && sv
                        .server_name
                        .as_deref()
                        .map(|n| n.eq_ignore_ascii_case(raw_name.unwrap_or("")))
                        .unwrap_or(false)
                    && matches!(&sv.transport, Transport::Http { host: Some(h), .. } if h == ip);
                if same_port || same_name {
                    hit = Some(i);
                    break;
                }
            }
            hit
        };
        if let Some(idx) = existing_idx {
            let existing = &mut servers[idx];
            let existing_id = existing.id.clone();
            // les entrées manuelles gardent leur mode de sonde : on ne force
            // pas via_ssh (audit 2026-10-26 — sinon elles échouent ensuite
            // « machine SSH non enregistrée » dès l'oubli de l'hôte)
            if existing.origin != Origin::Manual {
                existing.via_ssh = true;
            }
            // le port et le chemin peuvent avoir changé : on suit le réel sondé
            if let Transport::Http {
                port: ref mut sp,
                path: ref mut spath,
                ..
            } = existing.transport
            {
                if *sp != *port {
                    *sp = *port;
                }
                if spath != path {
                    *spath = path.clone();
                }
            }
            existing.state = SState::Up;
            // surcharge CONDITIONNELLE (audit 2026-10-26) : une sonde validée
            // sans serverInfo/version ne doit pas effacer ce qu'on savait déjà
            if let Some(n) = raw_name {
                let prev_sn = existing.server_name.clone();
                existing.server_name = Some(n.to_string());
                // le label fabriqué « ip:port » ou égal à l'ancien nom annoncé suit le
                // nouveau nom (ex. port réutilisé par un autre serveur MCP) ; un label
                // saisi par l'utilisateur est conservé.
                let stale_swarm_resident =
                    existing.label.to_ascii_lowercase().starts_with("swarm-")
                        && !existing
                            .label
                            .to_ascii_lowercase()
                            .starts_with("swarm-control")
                        && n.to_ascii_lowercase().starts_with("swarm-control");
                let label_was_auto = existing.label.trim().is_empty()
                    || existing.label.contains(':')
                    || stale_swarm_resident
                    || prev_sn
                        .as_deref()
                        .is_some_and(|old| existing.label.eq_ignore_ascii_case(old));
                if label_was_auto {
                    existing.label = n.to_string();
                }
            }
            if version.is_some() {
                existing.version = version.clone();
            }
            if protocol.is_some() {
                existing.protocol = protocol.clone();
            }
            if lang.is_some() {
                existing.lang = lang.clone();
            }
            if framework.is_some() {
                existing.framework = framework.clone();
            }
            if peer_sse {
                existing.sse = true;
            }
            if peer_sse_endpoint {
                existing.sse_endpoint = true;
            }
            if peer_ws {
                existing.ws = true;
            }
            if existing.pid.is_none() && peer_pid.is_some() {
                existing.pid = peer_pid;
            }
            if existing.start_cmd.is_none() && peer_start_cmd.is_some() {
                existing.start_cmd = peer_start_cmd.clone();
            }
            if peer_in_container {
                existing.in_container = true;
                if existing.container_name.is_none() {
                    existing.container_name = peer_container_name.clone();
                }
            }
            existing.last_seen_ts = Some(crate::types::now_ts());
            let should_poll =
                existing.via_ssh && (existing.tools.is_empty() || existing.lang.is_none());
            drop(servers);
            if should_poll && !to_poll.contains(&existing_id) {
                to_poll.push(existing_id);
            }
            serveurs.push(json!({"port": port, "path": path, "name": name, "imported": false}));
            continue;
        }
        servers.push(Server {
            id: id.clone(),
            label: name.clone(),
            transport: Transport::Http {
                host: Some(ip.to_string()),
                port: *port,
                path: path.clone(),
                tls: false,
                headers: Vec::new(),
            },
            origin: Origin::Discovered,
            enabled: true,
            state: SState::Up,
            auto_restart: true,
            favorite: false,
            pid: peer_pid,
            bound_host: Some(ip.to_string()),
            server_name: raw_name.map(String::from),
            version: version.clone(),
            protocol,
            sse: peer_sse,
            sse_endpoint: peer_sse_endpoint,
            ws: peer_ws,
            lang,
            framework,
            in_container: peer_in_container,
            container_name: peer_container_name,
            via_ssh: true,
            tools: vec![],
            latency_ms: None,
            last_seen_ts: Some(crate::types::now_ts()),
            last_error: None,
            start_cmd: peer_start_cmd,
            tools_disabled: vec![],
        });
        drop(servers);
        imported += 1;
        to_poll.push(id.clone());
        serveurs.push(json!({"port": port, "path": path, "name": name, "imported": true}));
        add_log(
            state,
            "info",
            &format!(
                "[ssh {ip}] serveur MCP importé (via ssh) : {}:{}{} — {} {}",
                ip,
                port,
                path,
                name,
                version.as_deref().unwrap_or("")
            ),
        );
    }
    // fusion des doublons (même nom + même machine) : la découverte SSH
    // pouvait créer plusieurs entrées pour un même serveur
    merge_duplicate_servers(state);
    if !serveurs.is_empty() {
        save_config(state);
    }
    for sid in &to_poll {
        poll_one(state, sid);
    }
    add_log(
        state,
        "info",
        &format!(
            "[ssh {ip}] terminé : {} serveur(s) MCP trouvé(s), {} importé(s)",
            serveurs.len(),
            imported
        ),
    );
    json!({"ok": true, "ports": ports.len(), "found": imported, "serveurs": serveurs})
}

/// Compatibilité : connexion SSH simple par `(ip, user)`, en reprenant les options
/// éventuelles enregistrées dans `settings.ssh_hosts`.
#[allow(dead_code)]
pub fn ssh_discover(state: &Arc<AppState>, ip: &str, user: &str) -> Value {
    let cfg = {
        let st = lockv(&state.settings);
        st.ssh_hosts
            .iter()
            .find(|h| h.ip == ip)
            .cloned()
            .unwrap_or(crate::types::SshHost {
                ip: ip.to_string(),
                user: user.to_string(),
                port: None,
                identity_file: None,
                auto_install_cli: true,
            })
    };
    let cfg = crate::types::SshHost {
        user: if user.trim().is_empty() {
            cfg.user
        } else {
            user.to_string()
        },
        ..cfg
    };
    ssh_discover_host(state, &cfg)
}

/// Exécute une action JSON sur un moteur `mcp-control` distant enregistré dans `ssh_hosts`
/// (via SSH + `mcp-control auth action --stdin`), puis rafraîchit l'instantané `state.peers`.
pub fn ssh_remote_action(state: &Arc<AppState>, ip: &str, req: &Value) -> Value {
    let ip_trim = ip.trim();
    let host_cfg = {
        let st = lockv(&state.settings);
        st.ssh_hosts.iter().find(|h| h.ip == ip_trim).cloned()
    };
    let Some(host_cfg) = host_cfg else {
        return json!({
            "ok": false,
            "error": format!("machine SSH inconnue : {ip_trim} — enregistrez-la d'abord dans Machines")
        });
    };

    let mut st = get_ssh_status(state, ip_trim);
    if !st
        .as_ref()
        .is_some_and(|s| s.cli_running && s.cli_path.is_some())
    {
        let boot = ssh_bootstrap(state, &host_cfg, true);
        if boot.get("ok").and_then(Value::as_bool) != Some(true) {
            return boot;
        }
        st = get_ssh_status(state, ip_trim);
    }
    let Some(status) = st else {
        return json!({"ok": false, "error": format!("état SSH indisponible pour {ip_trim}")});
    };
    let Some(cli_path) = status.cli_path.as_deref() else {
        return json!({
            "ok": false,
            "error": format!("CLI mcp-control non installé sur {ip_trim} — installez-le dans Machines distantes")
        });
    };
    let os = status.os.as_deref().unwrap_or("linux");

    let mut forwarded = req.clone();
    if let Some(obj) = forwarded.as_object_mut() {
        obj.remove("host");
    }
    let payload = forwarded.to_string();
    let target = probe::SshTarget::from_host(&host_cfg);
    let mut rep = match probe::ssh_run_remote_cli_action(&target, os, cli_path, payload.as_bytes())
    {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };

    // Marque la cible distante dans la réponse sans exposer de secrets.
    if let Some(obj) = rep.as_object_mut() {
        if !obj.contains_key("host") {
            obj.insert("host".into(), json!(ip_trim));
        }
    }

    let action_name = forwarded
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("");
    let is_mutating = matches!(
        action_name,
        "install_store"
            | "uninstall_store"
            | "update_store"
            | "set_http_config"
            | "set_env"
            | "obsidian_install_plugin"
    );
    if is_mutating && rep.get("ok").and_then(Value::as_bool) == Some(true) {
        let mut refreshed_snap: Option<Value> = None;
        if let Some(port) = status.cli_port {
            let cfg_dir_fallback = cli_path
                .rsplit_once(['/', '\\'])
                .map(|(d, _)| d.to_string());
            if let Some(snap) = probe::ssh_read_remote_peer_state(
                &target,
                os,
                Some(cli_path),
                cfg_dir_fallback.as_deref(),
                port,
            ) {
                refreshed_snap = Some(snap.clone());
                let mut peers = lockv(&state.peers);
                peers.insert(
                    ip_trim.to_string(),
                    crate::types::Peer {
                        ip: ip_trim.to_string(),
                        ui_port: port,
                        last_seen: crate::types::now_ts(),
                        servers: snap,
                        via_ssh: true,
                    },
                );
            }
        }
        // Synchroniser la version et re-sonder les serveurs via_ssh locaux qui
        // correspondent à la machine distante modifiée (ex. update_store).
        let new_ver = rep
            .get("version")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from);
        let remote_id = rep
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| forwarded.get("id").and_then(Value::as_str))
            .map(|x| {
                if x.starts_with("store-") {
                    x.to_string()
                } else {
                    format!("store-{x}")
                }
            });
        let remote_port = remote_id.as_deref().and_then(|rid| {
            refreshed_snap
                .as_ref()
                .and_then(|sn| sn.get("servers"))
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(rid))
                })
                .and_then(|s| s.get("transport_info"))
                .and_then(|t| t.get("port"))
                .and_then(Value::as_u64)
                .map(|p| p as u16)
        });
        let mut to_repoll: Vec<String> = Vec::new();
        {
            let mut servers = lockv(&state.servers);
            for s in servers.iter_mut() {
                if !s.via_ssh {
                    continue;
                }
                let Transport::Http {
                    host: Some(ref h),
                    port,
                    ..
                } = s.transport
                else {
                    continue;
                };
                if h != ip_trim {
                    continue;
                }
                let matches_target = remote_port.is_some_and(|rp| rp == port)
                    || remote_id.as_deref().is_some_and(|rid| {
                        let base = rid.strip_prefix("store-").unwrap_or(rid);
                        s.id == rid
                            || s.server_name
                                .as_deref()
                                .is_some_and(|n| n.eq_ignore_ascii_case(base))
                            || s.label.eq_ignore_ascii_case(base)
                    });
                if matches_target {
                    if let Some(ref v) = new_ver {
                        s.version = Some(v.clone());
                    }
                    to_repoll.push(s.id.clone());
                }
            }
        }
        if !to_repoll.is_empty() {
            let _ = save_config_checked(state);
            #[cfg(not(test))]
            cycle_via_pool(state, &to_repoll);
        }
    }
    rep
}

/// Indique si le serveur local `server_id` (ex. `net-192.168.40.9.23081`) correspond
/// au port EXACT du serveur Boutique `store-<store_id>` sur le pair SSH `ip`.
/// Évite qu'un clic « Mettre à jour » sur une instance externe (ex. port 23085)
/// ne mette silencieusement à jour une autre instance Boutique (ex. port 23081).
pub fn ssh_server_matches_remote_store(
    state: &Arc<AppState>,
    ip: &str,
    server_id: &str,
    store_id: &str,
) -> bool {
    let want_port = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .find(|s| s.id == server_id)
            .and_then(|s| match &s.transport {
                Transport::Http {
                    host: Some(h),
                    port,
                    ..
                } if h == ip => Some(*port),
                _ => None,
            })
    };
    let Some(port) = want_port else {
        return false;
    };
    let want_rid = if store_id.starts_with("store-") {
        store_id.to_string()
    } else {
        format!("store-{store_id}")
    };
    let peers = lockv(&state.peers);
    peers
        .get(ip)
        .and_then(|p| p.servers.get("servers"))
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|ps| {
                ps.get("id").and_then(Value::as_str) == Some(want_rid.as_str())
                    && ps.get("transport").and_then(Value::as_str) == Some("http")
                    && ps
                        .get("transport_info")
                        .and_then(|t| t.get("port"))
                        .and_then(Value::as_u64)
                        == Some(port as u64)
            })
        })
}

/// Vérifie que le nom de fichier de `exe_path` correspond strictement à `bin_name`
/// (ou `<bin_name>.exe` sous Windows) avant tout remplacement binaire distant.
pub(crate) fn binary_filename_matches_spec(exe_path: &str, bin_name: &str) -> bool {
    let fname = exe_path
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    if fname.is_empty() {
        return false;
    }
    fname.eq_ignore_ascii_case(bin_name) || fname.eq_ignore_ascii_case(&format!("{bin_name}.exe"))
}

/// Met à jour IN-PLACE un serveur binaire GitHub Releases (ex. `swarm-control`)
/// tournant sur un port précis d'une machine SSH (instance externe hors Boutique
/// distante) : inspecte le PID/exécutable/args sur ce port, télécharge le binaire
/// officiel vérifié par SHA-256, remplace l'exécutable atomiquement et redémarre
/// CETTE instance exacte (sans créer de doublon ni toucher une autre instance).
pub fn ssh_update_server_binary(
    state: &Arc<AppState>,
    ip: &str,
    server_id: &str,
    store_id: &str,
) -> Value {
    let ip_trim = ip.trim();
    let item_id = store_id.strip_prefix("store-").unwrap_or(store_id);
    let Some(rel_spec) = find_github_release(item_id) else {
        return json!({
            "ok": false,
            "error": format!(
                "serveur externe non géré par la Boutique distante ({server_id}) : mise à jour in-place réservée aux binaires GitHub Releases"
            )
        });
    };
    let host_cfg = {
        let st = lockv(&state.settings);
        st.ssh_hosts.iter().find(|h| h.ip == ip_trim).cloned()
    };
    let Some(host_cfg) = host_cfg else {
        return json!({
            "ok": false,
            "error": format!("machine SSH inconnue : {ip_trim} — enregistrez-la d'abord dans Machines")
        });
    };
    let (port, existing_cmd) = {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == server_id) else {
            return json!({"ok": false, "error": format!("serveur inconnu : {server_id}")});
        };
        let Transport::Http {
            host: Some(ref h),
            port,
            ..
        } = s.transport
        else {
            return json!({"ok": false, "error": "serveur SSH HTTP attendu"});
        };
        if h != ip_trim {
            return json!({"ok": false, "error": "hôte SSH incohérent avec le serveur ciblé"});
        }
        (port, s.start_cmd.clone())
    };

    let target = probe::SshTarget::from_host(&host_cfg);
    let (os, arch) = match get_ssh_status(state, ip_trim).and_then(|st| st.os.zip(st.arch)) {
        Some(pair) => pair,
        None => match probe::ssh_inspect_remote(&target, 8) {
            Ok(env) => (env.os, env.arch),
            Err(e) => return json!({"ok": false, "error": e}),
        },
    };

    let (tag, assets) = match fetch_github_latest_release(rel_spec.repo) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let Some(asset) = select_release_asset(rel_spec, &os, &arch, &assets) else {
        return json!({
            "ok": false,
            "error": format!("aucun binaire {} publié pour {os}/{arch} ({tag})", rel_spec.bin_name)
        });
    };
    let new_ver = tag.strip_prefix('v').unwrap_or(&tag).to_string();

    // Inspecter le processus exact écoutant sur `port` (ou repli `start_cmd` s'il est arrêté).
    let (old_pid, exe_path, launch_args, launch_cwd) = match probe::ssh_inspect_port_process(
        &target,
        Some(&os),
        port,
    ) {
        Ok(p) => (Some(p.pid), p.exe, p.args, p.cwd),
        Err(inspect_err) => match existing_cmd {
            Some(sc) if !sc.program.trim().is_empty() => (None, sc.program, sc.args, sc.workdir),
            _ => {
                return json!({
                    "ok": false,
                    "error": format!(
                        "impossible d'identifier le binaire sur {ip_trim}:{port} ({inspect_err})"
                    )
                });
            }
        },
    };

    if !binary_filename_matches_spec(&exe_path, rel_spec.bin_name) {
        return json!({
            "ok": false,
            "error": format!(
                "refus de mise à jour : le binaire sur {ip_trim}:{port} ({exe_path}) ne correspond pas à « {} »",
                rel_spec.bin_name
            )
        });
    }

    add_log(
        state,
        "info",
        &format!(
            "[ssh {ip_trim}] mise à jour in-place de {server_id} ({exe_path}) vers v{new_ver}…"
        ),
    );
    let effective_exe = match probe::ssh_replace_binary_verified(
        &target,
        &os,
        &exe_path,
        &asset.download_url,
        asset.sha256.as_deref(),
    ) {
        Ok(p) => p,
        Err(e) => {
            return json!({
                "ok": false,
                "error": format!("remplacement du binaire sur {ip_trim}:{port} échoué : {e}")
            });
        }
    };

    // Arrêter l'ancien PID, puis vérifier si un superviseur (ex. systemd) l'a déjà
    // relancé sur le même port avant de lancer manuellement le nouveau binaire.
    if let Some(pid) = old_pid {
        let _ = probe::ssh_kill_pids(&target, Some(&os), &[pid], false);
        for _ in 0..8 {
            let cur = probe::ssh_port_listeners(&target, Some(&os), port);
            if !cur.iter().any(|(p, _)| *p == pid) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
    }

    // Attendre brièvement un éventuel redémarrage systemd (Restart=always) pour éviter un doublon.
    std::thread::sleep(std::time::Duration::from_millis(900));
    let listeners_after = probe::ssh_port_listeners(&target, Some(&os), port);
    let new_pid = if let Some((restarted_pid, _)) = listeners_after.first() {
        Some(*restarted_pid)
    } else {
        let cmd = StartCmd {
            program: effective_exe.clone(),
            args: launch_args.clone(),
            workdir: launch_cwd.clone(),
            env: Vec::new(),
        };
        match probe::ssh_spawn_remote(&target, Some(&os), &cmd) {
            Ok(p) => p,
            Err(e) => {
                return json!({
                    "ok": false,
                    "error": format!("binaire mis à jour ({effective_exe}) mais relance échouée : {e}")
                });
            }
        }
    };

    {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == server_id) {
            s.version = Some(new_ver.clone());
            s.pid = new_pid;
            if s.start_cmd.is_none() || effective_exe != exe_path {
                s.start_cmd = Some(StartCmd {
                    program: effective_exe.clone(),
                    args: launch_args,
                    workdir: launch_cwd,
                    env: Vec::new(),
                });
            }
        }
    }
    let _ = save_config_checked(state);
    add_log(
        state,
        "info",
        &format!(
            "[ssh {ip_trim}] {server_id} mis à jour in-place vers v{new_ver} ({effective_exe})"
        ),
    );
    #[cfg(not(test))]
    cycle_via_pool(state, &[server_id.to_string()]);
    json!({
        "ok": true,
        "id": server_id,
        "host": ip_trim,
        "version": new_ver,
        "binary": effective_exe,
        "in_place": true,
    })
}
