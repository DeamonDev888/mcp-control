// Dispatcher d'actions API (POST /api/action) + surface ACTIONS partagée avec
// les contrats de tests. Les familles pourront être extraites en sous-fonctions
// par thème (serveur, config, boutique, updates) — move pur ici.
use super::*;

// Surface du dispatcher : lue par les contrats de tests (ui.rs, manage/tests.rs)
// uniquement, d'où l'allow ciblé hors tests.
#[cfg_attr(not(test), allow(dead_code))]
pub const ACTIONS: &[&str] = &[
    "toggle",
    "refresh",
    "kill_stdio",
    "start_stdio",
    "start",
    "kill",
    "scan",
    "scan_network",
    "discover",
    "discover_peers",
    "import_peer",
    "add",
    "remove",
    // Lot S4 : arrêt explicite d'un process qui n'a PAS été lancé par l'app
    // (le port est tenu par un tiers) — geste distinct, après refus motivé de
    // `kill`. Jamais exposé au gateway.
    "stop_server_force",
    // Lot S4 : annonces litemcp du dossier de l'utilisateur courant, en
    // LECTURE SEULE (« détecté, non suivi »). Jamais exposée au gateway.
    "litemcp_announcements",
    "toggle_tool",
    "set_all_tools",
    "refresh_all",
    "set_start_cmd",
    "set_host",
    "set_http_config",
    "set_env",
    "set_auto_restart",
    "set_favorite",
    "reorder",
    "import_mcp",
    "install_store",
    "uninstall_store",
    "update_store",
    "obsidian_status",
    "obsidian_install_plugin",
    "ssh_save",
    "ssh_forget",
    "ssh_discover",
    "ssh_bootstrap",
    "ssh_test",
    "ssh_cli_control",
    "ssh_config_hosts",
    "set_settings",
    "set_notify",
    "set_autostart",
    "reset_state",
    "reset_runtime",
    "check_update",
    "open_release_page",
    "download_update",
    "install_update",
    "open_path",
    "test_notify",
    // Lot M1 — actions LOCALES d'authentification (droit `admin`). Jamais
    // exposées au gateway : ni la liste des tools, ni un champ `action`
    // injecté ne peut les atteindre (test `injections_interdites`).
    "pair_list",
    "pair_approve",
    "pair_reject",
    "local_client_pair",
    "client_list",
    "client_set_scopes",
    "client_revoke",
    "client_rotate",
    // Lot M3 — écran « Accès » et décisions de confirmation (droit `admin`).
    "access_list",
    "confirm_approve",
    "confirm_deny",
    "grant_revoke",
    "call_tool",
    "server_unpair",
    "server_auth_env",
    // Swarm-control (instances admin + agents résidents persistants, local admin uniquement)
    "swarm_overview",
    "swarm_refresh_antigravity",
    "swarm_create_agent",
    "swarm_delete_agent",
    "swarm_get_configs",
    "swarm_update_config",
    "swarm_agent_start",
    "swarm_agent_stop",
    "swarm_resident_status",
    "swarm_resident_stop",
    "swarm_resident_ask",
    "swarm_run_agent",
    "swarm_run_parallel",
    "swarm_agent_control",
    "swarm_bridge_action",
    "swarm_job_status",
    "swarm_sync_logos",
    "swarm_autoclaw",
    "swarm_harness_action",
    "swarm_resident_history",
    "swarm_resident_logs",
    "swarm_resident_session",
    "swarm_resident_config",
    "swarm_set_agent_class",
    "swarm_list_templates",
    "swarm_resident_memory_search",
    "swarm_resident_memory_store",
    "swarm_resident_memory_forget",
    "swarm_resident_reload",
    "swarm_rebuild_agent",
];

/// Port HTTP LOCAL d'un serveur (None : stdio, ou serveur distant). Un hôte
/// explicite de loopback (127.0.0.1, ::1, localhost) reste LOCAL : les serveurs
/// découverts et la plupart des serveurs ajoutés portent cet hôte.
fn local_port_of(state: &Arc<AppState>, id: &str) -> Option<u16> {
    let servers = lockv(&state.servers);
    servers
        .iter()
        .find(|s| s.id == id)
        .and_then(|s| match &s.transport {
            Transport::Http { host, port, .. }
                if host.as_deref().map(crate::is_loopback_bind).unwrap_or(true) =>
            {
                Some(*port)
            }
            _ => None,
        })
}

/// Process lancé par l'APPLICATION pour ce serveur : `Some((pid, vivant))`.
/// `vivant` = handle encore ouvert (le watcher n'a pas récolté la sortie) ET
/// date de création identique à celle enregistrée au spawn — un PID recyclé
/// par l'OS n'est donc jamais pris pour le nôtre. `None` = l'app n'a rien lancé.
fn processus_lance(state: &Arc<AppState>, id: &str) -> Option<(u32, bool)> {
    let children = lockv(&state.children);
    let h = children.get(id)?;
    let en_cours = lockv(&h.exit).is_none();
    if !en_cours {
        return Some((h.pid, false));
    }
    let identique = h
        .started
        .map(|t| probe::process_creation(h.pid) == Some(t))
        .unwrap_or(true);
    Some((h.pid, identique))
}

/// Process qui écoutent sur `port` sans être celui lancé par l'application.
fn etrangers_sur_port(port: u16, pid_lance: u32, vivant: bool) -> Vec<(u32, String)> {
    probe::port_listeners(port)
        .into_iter()
        .filter(|(pid, _)| !(vivant && *pid == pid_lance))
        .collect()
}

/// « node.exe (pid 5508), python.exe (pid 4242) » — pour un refus lisible.
fn decrire_processus(v: &[(u32, String)]) -> String {
    v.iter()
        .map(|(pid, img)| format!("{img} (pid {pid})"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_via_ssh_http(state: &Arc<AppState>, id: &str) -> bool {
    lockv(&state.servers)
        .iter()
        .find(|s| s.id == id)
        .is_some_and(|s| s.via_ssh && matches!(s.transport, Transport::Http { .. }))
}

pub(crate) fn ssh_server_context(
    state: &Arc<AppState>,
    id: &str,
) -> Option<(crate::types::SshHost, u16, Option<u32>, Option<String>)> {
    let info = {
        let servers = lockv(&state.servers);
        let s = servers.iter().find(|s| s.id == id)?;
        if !s.via_ssh {
            return None;
        }
        let Transport::Http { host, port, .. } = &s.transport else {
            return None;
        };
        let h = host.as_deref().or(s.bound_host.as_deref())?.to_string();
        (h, *port, s.pid)
    };
    let sh = lockv(&state.settings)
        .ssh_hosts
        .iter()
        .find(|x| x.ip == info.0)
        .cloned()?;
    let os_hint = get_ssh_status(state, &sh.ip).and_then(|st| st.os);
    Some((sh, info.1, info.2, os_hint))
}

fn parse_optional_ssh_port(req: &Value) -> Result<Option<Option<u16>>, String> {
    let Some(val) = req.get("port") else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(Some(None));
    }
    let Some(p) = val.as_u64() else {
        return Err("port SSH invalide (1..=65535)".to_string());
    };
    if !(1..=65535).contains(&p) {
        return Err("port SSH invalide (1..=65535)".to_string());
    }
    let p = p as u16;
    Ok(Some(if p == 22 { None } else { Some(p) }))
}

fn parse_optional_ssh_key(req: &Value) -> Result<Option<Option<String>>, String> {
    let Some(val) = req.get("identity_file") else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(Some(None));
    }
    let Some(raw) = val.as_str() else {
        return Err("chemin de clé SSH invalide".to_string());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Some(None));
    }
    let safe =
        probe::ssh_path_safe(trimmed).ok_or_else(|| "chemin de clé SSH invalide".to_string())?;
    Ok(Some(Some(safe)))
}

fn resolve_ssh_host_from_req(
    state: &Arc<AppState>,
    req: &Value,
    ip: String,
    force_auto_install: bool,
) -> Result<crate::types::SshHost, Value> {
    let existing = lockv(&state.settings)
        .ssh_hosts
        .iter()
        .find(|h| h.ip == ip)
        .cloned();
    let user = req
        .get("user")
        .and_then(|x| x.as_str())
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .or_else(|| existing.as_ref().map(|h| h.user.clone()))
        .ok_or_else(
            || json!({"ok": false, "error": "utilisateur SSH requis (ou enregistre la machine)"}),
        )?;
    let port_opt = parse_optional_ssh_port(req).map_err(|e| json!({"ok": false, "error": e}))?;
    let key_opt = parse_optional_ssh_key(req).map_err(|e| json!({"ok": false, "error": e}))?;
    let auto_opt = req.get("auto_install_cli").and_then(|x| x.as_bool());
    Ok(crate::types::SshHost {
        ip,
        user,
        port: port_opt.unwrap_or_else(|| existing.as_ref().and_then(|h| h.port)),
        identity_file: key_opt
            .unwrap_or_else(|| existing.as_ref().and_then(|h| h.identity_file.clone())),
        auto_install_cli: if force_auto_install {
            true
        } else {
            auto_opt.unwrap_or_else(|| {
                existing
                    .as_ref()
                    .map(|h| h.auto_install_cli)
                    .unwrap_or(true)
            })
        },
    })
}
/// Réinitialise le compteur d'échecs et le backoff avant un démarrage manuel
/// (« Démarrer » ou réactivation) pour garantir un essai immédiat.
fn reset_spawn_retry(state: &AppState, id: &str) {
    lockv(&state.spawn_fails).remove(id);
    let mut rt = lockv(&state.runtime);
    if let Some(entry) = rt.get_mut(id) {
        entry.fails = 0;
        entry.last_attempt_ts = 0;
        entry.starting_until = 0;
    }
}

/// Asset de la release correspondant à (type de binaire, OS) — table blanche
/// pure et testée. `None` = plateforme inconnue (jamais d'URL fabriquée hors
/// de cette table). Les assets n'embarquent pas la version : l'URL
/// `releases/latest/download/<asset>` sert toujours LA dernière release.
fn normalize_bearer_value(raw: &str, auth_header: &str, auth_prefix: &str) -> String {
    let mut t = raw.trim();
    if let Some((k, v)) = t.split_once(':') {
        if k.trim().eq_ignore_ascii_case(auth_header) {
            t = v.trim();
        }
    }
    if !auth_prefix.is_empty() {
        let p_trim = auth_prefix.trim();
        if !p_trim.is_empty() && t.len() >= p_trim.len() {
            let prefix_ci = &t[..p_trim.len()];
            if prefix_ci.eq_ignore_ascii_case(p_trim)
                && t[p_trim.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_whitespace())
            {
                t = t[p_trim.len()..].trim();
            }
        }
        format!("{auth_prefix}{t}")
    } else {
        t.to_string()
    }
}

type HttpConfigEntry = (Option<String>, Vec<(String, String)>);

struct ResolvedHttpEndpoint {
    host: String,
    port: u16,
    path: String,
    tls: bool,
    headers: Vec<(String, String)>,
    has_explicit_auth: bool,
}

fn extract_json_http_entry(
    val: &Value,
    preferred_id: &str,
) -> Result<Option<HttpConfigEntry>, String> {
    let obj = val
        .as_object()
        .ok_or_else(|| "configuration JSON invalide (objet attendu)".to_string())?;
    let entry = if obj.get("url").and_then(Value::as_str).is_some() {
        val.clone()
    } else {
        let map = obj
            .get("mcpServers")
            .or_else(|| obj.get("mcp_servers"))
            .and_then(Value::as_object)
            .unwrap_or(obj);
        if let Some((_, v)) = map
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(preferred_id))
        {
            v.clone()
        } else if let Some((_, v)) = map
            .iter()
            .find(|(_, v)| v.get("url").and_then(Value::as_str).is_some())
        {
            v.clone()
        } else {
            return Ok(None);
        }
    };
    let url = entry
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let headers = headers_from_json(&entry);
    Ok(Some((url, headers)))
}

fn parse_config_str(raw: &str, preferred_id: &str) -> Result<Option<HttpConfigEntry>, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.starts_with('{') {
        let parsed: Value =
            serde_json::from_str(t).map_err(|e| format!("bloc JSON mcpServers invalide : {e}"))?;
        return match extract_json_http_entry(&parsed, preferred_id)? {
            Some((u, h)) => Ok(Some((u, h))),
            None => Err("bloc JSON reconnu, mais aucune entrée avec « url » trouvée".to_string()),
        };
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return Ok(Some((Some(t.to_string()), Vec::new())));
    }
    Err(
        "configuration non reconnue : collez un bloc JSON mcpServers ou une URL http(s)://"
            .to_string(),
    )
}

/// Résout une configuration HTTP/HTTPS depuis le format débutant (`config` JSON
/// `mcpServers`, URL + `api_key`, `headers` explicites ou `env` historique).
fn resolve_http_endpoint_config(
    default_url: &str,
    preferred_id: &str,
    auth_header: &str,
    auth_prefix: &str,
    req: &Value,
) -> Result<ResolvedHttpEndpoint, String> {
    let mut cfg_url: Option<String> = None;
    let mut cfg_headers: Vec<(String, String)> = Vec::new();
    let mut has_explicit_auth = false;

    if let Some(cfg) = req.get("config") {
        if let Some(s) = cfg.as_str() {
            if let Some((u, h)) = parse_config_str(s, preferred_id)? {
                if u.is_some() {
                    cfg_url = u;
                }
                if !h.is_empty() {
                    cfg_headers = h;
                    has_explicit_auth = true;
                }
            }
        } else if cfg.is_object() {
            if let Some((u, h)) = extract_json_http_entry(cfg, preferred_id)? {
                if u.is_some() {
                    cfg_url = u;
                }
                if !h.is_empty() {
                    cfg_headers = h;
                    has_explicit_auth = true;
                }
            }
        }
    }

    let raw_url_field = req
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if cfg_url.is_none() {
        if let Some(u) = raw_url_field {
            if u.starts_with('{') {
                if let Some((parsed_u, parsed_h)) = parse_config_str(u, preferred_id)? {
                    if parsed_u.is_some() {
                        cfg_url = parsed_u;
                    }
                    if !parsed_h.is_empty() && cfg_headers.is_empty() {
                        cfg_headers = parsed_h;
                        has_explicit_auth = true;
                    }
                }
            } else {
                cfg_url = Some(u.to_string());
            }
        }
    }

    let raw_key_field = req
        .get("api_key")
        .or_else(|| req.get("token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut direct_key: Option<String> = None;
    if let Some(k) = raw_key_field {
        if k.starts_with('{') {
            if let Some((parsed_u, parsed_h)) = parse_config_str(k, preferred_id)? {
                if cfg_url.is_none() && parsed_u.is_some() {
                    cfg_url = parsed_u;
                }
                if !parsed_h.is_empty() {
                    cfg_headers = parsed_h;
                    has_explicit_auth = true;
                }
            }
        } else {
            direct_key = Some(k.to_string());
        }
    }

    if let Some(env_obj) = req.get("env").and_then(Value::as_object) {
        if cfg_url.is_none() {
            if let Some(u) = env_obj
                .get("OBSIDIAN_URL")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                cfg_url = Some(u.to_string());
            } else if let Some(h) = env_obj
                .get("OBSIDIAN_HOST")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if h.starts_with("http://") || h.starts_with("https://") {
                    cfg_url = Some(h.to_string());
                } else {
                    let host_part = if h.contains(':') && !h.starts_with('[') {
                        h.to_string()
                    } else {
                        format!("{h}:27124")
                    };
                    cfg_url = Some(format!("https://{host_part}/mcp/"));
                }
            }
        }
        if direct_key.is_none() {
            if let Some(k) = env_obj
                .get("OBSIDIAN_API_KEY")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                direct_key = Some(k.to_string());
            }
        }
    }

    if req.get("headers").is_some() {
        let req_headers = headers_from_json(req);
        if !req_headers.is_empty() {
            for (k, v) in req_headers {
                if let Some(pos) = cfg_headers
                    .iter()
                    .position(|(ek, _)| ek.eq_ignore_ascii_case(&k))
                {
                    cfg_headers[pos] = (k, v);
                } else {
                    cfg_headers.push((k, v));
                }
            }
            has_explicit_auth = true;
        }
    }

    if let Some(k) = direct_key {
        let header_val = normalize_bearer_value(&k, auth_header, auth_prefix);
        let validated = headers_from_json(&json!({ "headers": { auth_header: header_val } }));
        if validated.is_empty() {
            return Err(
                "clé API ou en-tête invalide (caractères de contrôle interdits)".to_string(),
            );
        }
        for (hk, hv) in validated {
            if let Some(pos) = cfg_headers
                .iter()
                .position(|(ek, _)| ek.eq_ignore_ascii_case(&hk))
            {
                cfg_headers[pos] = (hk, hv);
            } else {
                cfg_headers.push((hk, hv));
            }
        }
        has_explicit_auth = true;
    }

    let final_url = cfg_url
        .or_else(|| (!default_url.trim().is_empty()).then(|| default_url.trim().to_string()))
        .ok_or_else(|| {
            "URL du serveur MCP requise (ex. https://127.0.0.1:27124/mcp/)".to_string()
        })?;
    if final_url.starts_with("https://") && !crate::auth::net::tls_compiled() {
        return Err("TLS non supporté : binaire compilé sans la feature tls".to_string());
    }
    let (host, port, mut path, tls) = parse_url_parts(&final_url).ok_or_else(|| {
        format!("URL MCP invalide « {final_url} » (attendu http://... ou https://...)")
    })?;
    // Si l'utilisateur colle l'URL racine du plugin Obsidian (`https://127.0.0.1:27124/`),
    // normaliser automatiquement vers le chemin MCP (`/mcp/`).
    if preferred_id.eq_ignore_ascii_case("obsidian") && (path.is_empty() || path == "/") {
        if let Some((_, _, def_path, _)) = parse_url_parts(default_url) {
            if !def_path.is_empty() && def_path != "/" {
                path = def_path;
            }
        } else {
            path = "/mcp/".to_string();
        }
    }
    Ok(ResolvedHttpEndpoint {
        host,
        port,
        path,
        tls,
        headers: cfg_headers,
        has_explicit_auth,
    })
}

fn resolve_http_store_config(
    spec: &HttpStoreSpec,
    req: &Value,
) -> Result<ResolvedHttpEndpoint, String> {
    resolve_http_endpoint_config(
        spec.default_url,
        spec.id,
        spec.auth_header,
        spec.auth_prefix,
        req,
    )
}

fn remote_target_host(req: &Value) -> Option<String> {
    let h = req.get("host").and_then(Value::as_str)?.trim();
    if h.is_empty()
        || h.eq_ignore_ascii_case("local")
        || h.eq_ignore_ascii_case("localhost")
        || crate::is_loopback_bind(h)
    {
        None
    } else {
        Some(h.to_string())
    }
}

/// Point de terminaison HTTP(S) du serveur MCP du plugin Obsidian.
struct ObsidianEndpoint {
    host: String,
    port: u16,
    path: String,
    tls: bool,
    headers: Vec<(String, String)>,
}

fn upsert_obsidian_store_server(
    state: &Arc<AppState>,
    label: &str,
    endpoint: ObsidianEndpoint,
    version: Option<String>,
) -> Result<(bool, String), String> {
    let ObsidianEndpoint {
        host,
        port,
        path,
        tls,
        headers,
    } = endpoint;
    let id = "store-obsidian".to_string();
    let (updated, prev_server) = {
        let mut servers = lockv(&state.servers);
        if let Some(existing) = servers.iter_mut().find(|s| s.id == id) {
            let prev = existing.clone();
            existing.transport = Transport::Http {
                host: Some(host),
                port,
                path,
                tls,
                headers,
            };
            existing.bound_host = None;
            if version.is_some() {
                existing.version = version.clone();
            }
            existing.state = SState::Down;
            existing.last_error = Some("reconfiguration en cours…".to_string());
            (true, Some(prev))
        } else {
            servers.push(Server {
                id: id.clone(),
                label: label.to_string(),
                transport: Transport::Http {
                    host: Some(host),
                    port,
                    path,
                    tls,
                    headers,
                },
                origin: Origin::Manual,
                enabled: true,
                state: SState::Down,
                auto_restart: true,
                favorite: false,
                pid: None,
                bound_host: None,
                server_name: None,
                version,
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
                start_cmd: None,
                tools_disabled: vec![],
            });
            (false, None)
        }
    };
    if let Err(e) = save_config_checked(state) {
        let mut servers = lockv(&state.servers);
        if let Some(prev) = prev_server {
            if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
                *s = prev;
            }
        } else {
            servers.retain(|s| s.id != id);
        }
        return Err(format!("config non écrite : {e}"));
    }
    super::obsidian::set_native_obsidian_dismissed(false);
    #[cfg(not(test))]
    cycle_via_pool(state, std::slice::from_ref(&id));
    let st = lockv(&state.servers)
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.state.as_str().to_string())
        .unwrap_or_default();
    Ok((updated, st))
}

fn install_obsidian_plugin_action(state: &Arc<AppState>, req: &Value, label: &str) -> Value {
    let req_vault = req
        .get("vault_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let target_vault = if let Some(vp) = req_vault {
        vp.to_string()
    } else {
        let (_, vaults) = super::obsidian::discover_local_vaults(false);
        match super::obsidian::pick_vault(&vaults, None) {
            Some(v) => v.path.clone(),
            None => {
                return json!({
                    "ok": false,
                    "error": "aucun coffre Obsidian détecté — indiquez le dossier du coffre"
                });
            }
        }
    };
    let key_override = req.get("api_key").and_then(Value::as_str);
    let installed =
        match super::obsidian::install_obsidian_plugin_in_vault(&target_vault, key_override) {
            Ok(v) => v,
            Err(e) => return json!({"ok": false, "error": e}),
        };
    let auto_connect = req
        .get("auto_connect")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let (updated, srv_state) = if auto_connect {
        let headers = vec![(
            "Authorization".to_string(),
            format!("Bearer {}", installed.api_key),
        )];
        match upsert_obsidian_store_server(
            state,
            label,
            ObsidianEndpoint {
                host: "127.0.0.1".to_string(),
                port: installed.port,
                path: super::obsidian::OBSIDIAN_MCP_PATH.to_string(),
                tls: installed.tls,
                headers,
            },
            Some(installed.version.clone()),
        ) {
            Ok(v) => v,
            Err(e) => return json!({"ok": false, "error": e}),
        }
    } else {
        (false, String::new())
    };
    add_log(
        state,
        "info",
        &format!(
            "[obsidian] plugin v{} installé et activé dans le coffre{}",
            installed.version,
            if auto_connect {
                if updated {
                    " (connecteur reconfiguré)"
                } else {
                    " (connecteur configuré)"
                }
            } else {
                ""
            }
        ),
    );
    json!({
        "ok": true,
        "added": if auto_connect && !updated { 1 } else { 0 },
        "updated": updated,
        "id": "store-obsidian",
        "version": installed.version,
        "vault_path": installed.vault_path,
        "port": installed.port,
        "tls": installed.tls,
        "port_listening": installed.port_listening,
        "needs_obsidian_reload": !installed.port_listening,
        "freshly_seeded_key": installed.freshly_seeded_key,
        "connected": auto_connect,
        "state": srv_state,
        "key_hint": installed.key_hint,
    })
}

pub fn handle_action(state: &Arc<AppState>, body: &str) -> Value {
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("body invalide: {}", e)}),
    };
    let action = req
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let id = req.get("id").and_then(|x| x.as_str()).map(String::from);

    if matches!(
        action.as_str(),
        "install_store"
            | "uninstall_store"
            | "update_store"
            | "set_http_config"
            | "set_env"
            | "obsidian_status"
            | "obsidian_install_plugin"
    ) {
        if let Some(remote_host) = remote_target_host(&req) {
            if action == "update_store" {
                if let Some(srv_id) = req
                    .get("server_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let store_id = req.get("id").and_then(Value::as_str).unwrap_or("");
                    if !super::peers::ssh_server_matches_remote_store(
                        state,
                        &remote_host,
                        srv_id,
                        store_id,
                    ) {
                        return super::peers::ssh_update_server_binary(
                            state,
                            &remote_host,
                            srv_id,
                            store_id,
                        );
                    }
                }
            }
            return super::peers::ssh_remote_action(state, &remote_host, &req);
        }
    }

    match action.as_str() {
        "toggle" | "refresh" | "kill_stdio" | "start_stdio" | "start" | "kill" => {
            let id = match id {
                Some(i) => i,
                None => return json!({"ok": false, "error": "id manquant"}),
            };
            match action.as_str() {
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
                        if let Some((sh, _port, Some(pid), os_hint)) =
                            ssh_server_context(state, &id)
                        {
                            let target = probe::SshTarget::from_host(&sh);
                            let _ =
                                probe::ssh_kill_pids(&target, os_hint.as_deref(), &[pid], false);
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
                        let Some((sh, port, pid_opt, os_hint)) = ssh_server_context(state, &id)
                        else {
                            return json!({
                                "ok": false,
                                "error": "machine SSH non enregistrée — réenregistre-la dans Machines"
                            });
                        };
                        let target = probe::SshTarget::from_host(&sh);
                        let listeners =
                            probe::ssh_port_listeners(&target, os_hint.as_deref(), port);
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
                            let _ = probe::ssh_kill_pids(
                                &target,
                                os_hint.as_deref(),
                                &[pid_lance],
                                false,
                            );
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
                                &format!(
                                    "[{id}] port distant {port} toujours tenu par {desc} — non tué"
                                ),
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
        // Lot S4, point 1 : « arrêter quand même » — SEUL chemin qui tue un
        // process que l'application n'a PAS lancé. Geste explicite, consécutif
        // au refus motivé de `kill` ; jamais exposé au gateway.
        "stop_server_force" => {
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
        // Lot S4, point 2 : annonces litemcp — LECTURE SEULE. Le dossier
        // `%TEMP%\litemcp-registry` n'est jamais écrit, aucun champ d'annonce
        // n'est exécuté, aucun serveur n'est créé ni adopté.
        "litemcp_announcements" => {
            let mut v = litemcp_announcements(state);
            if let Some(o) = v.as_object_mut() {
                o.insert("ok".into(), json!(true));
            }
            v
        }
        "add" => {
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
                let senv = env_from_json(&req);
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
                            env: env_from_json(&req),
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
                let headers = headers_from_json(&req);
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
        "remove" => {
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
                for _ in 0..4 {
                    if probe::port_listeners(p).is_empty() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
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
                    super::obsidian::set_native_obsidian_dismissed(true);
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
        "scan" => {
            let range = match (
                req.get("from").and_then(|x| x.as_u64()),
                req.get("to").and_then(|x| x.as_u64()),
            ) {
                (Some(a), Some(b))
                    if (1..=65535).contains(&a) && (1..=65535).contains(&b) && a <= b =>
                {
                    Some((a as u16, b as u16))
                }
                _ => None,
            };
            // (lot 3, audit 03 constat 10) plage plafonnée : au-delà du plafond,
            // refus CLAIR (le scan synchrone figeait le handler des heures sur
            // une plage large). scan_ports tronque défensivement les plages
            // issues des réglages (scan_from/scan_to hors plafond).
            if let Some((a, b)) = range {
                if (b - a + 1) as usize > SCAN_MAX_PORTS {
                    return json!({
                        "ok": false,
                        "error": format!(
                            "plage trop large : {} ports demandés (max {}) — resserrez from..to",
                            b - a + 1,
                            SCAN_MAX_PORTS
                        )
                    });
                }
            }
            let found = scan_ports(state, range);
            json!({"ok": true, "found": found})
        }
        "scan_network" => {
            let range = match (
                req.get("from").and_then(|x| x.as_u64()),
                req.get("to").and_then(|x| x.as_u64()),
            ) {
                (Some(a), Some(b))
                    if (1..=65535).contains(&a) && (1..=65535).contains(&b) && a <= b =>
                {
                    Some((a as u16, b as u16))
                }
                _ => None,
            };
            let st = state.clone();
            std::thread::spawn(move || scan_network(&st, range));
            json!({"ok": true, "started": true, "note": "scan asynchrone — voir le journal pour les détections"})
        }
        "discover_peers" => {
            discover_peers(state);
            json!({"ok": true})
        }
        // découverte locale à la demande (bouton ⟳ de l'UI) : tous ports en écoute
        "discover" => {
            scan_listening(state);
            json!({"ok": true})
        }
        "ssh_save" => {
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
            let port_opt = match parse_optional_ssh_port(&req) {
                Ok(v) => v,
                Err(e) => return json!({"ok": false, "error": e}),
            };
            let key_opt = match parse_optional_ssh_key(&req) {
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
        "set_all_tools" => {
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
        "refresh_all" => {
            // UI-C02 : rafraîchissement global (re-sonde tous les serveurs actifs
            // + découverte locale) en une seule requête HTTP côté moteur.
            poll_all(state);
            scan_listening(state);
            json!({"ok": true})
        }
        "set_start_cmd" => {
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
                return json!({"ok": false, "error": "serveur seed : commande non modifiable (retire-le durablement puis réajoute-le)"});
            }
            if let Transport::Http { host: Some(h), .. } = &srv.transport {
                if !(srv.via_ssh && ssh_ips.iter().any(|ip| ip == h)) {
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
        "set_host" => {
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
                        v4.is_unspecified()
                            || v4.is_link_local()
                            || v4.is_multicast()
                            || v4.is_broadcast()
                    }
                    std::net::IpAddr::V6(v6) => {
                        v6.is_unspecified()
                            || v6.is_multicast()
                            || (v6.segments()[0] & 0xffc0) == 0xfe80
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
                return json!({"ok": false, "error": "serveur seed : host non modifiable (retire-le durablement puis réajoute-le)"});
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
        "ssh_forget" => {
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
        "open_path" => {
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
        "reorder" => {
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
        "set_settings" => {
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
        "set_notify" => {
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
        "test_notify" => {
            // Bouton « Tester » du panneau Notifications (dialog Réglages) :
            // émet une notification de test sur chaque canal ACTIVÉ et rend le
            // résultat par canal. Non exposé au gateway (déclenche un toast /
            // une requête réseau vers l'URL configurée — surface de confiance).
            let cfg = lockv(&state.settings).notify.clone();
            if !cfg.desktop && cfg.webhook_url.trim().is_empty() {
                return json!({
                    "ok": false,
                    "error": "aucun canal actif : active le toast desktop ou renseigne une URL de webhook"
                });
            }
            let desktop = if cfg.desktop {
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
            };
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
            add_log(state, "info", "[notif] test émis depuis les réglages");
            json!({"ok": true, "desktop": desktop, "webhook": webhook})
        }
        "reset_runtime" => {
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
        "check_update" => {
            // Re-vérification forcée de la release GitHub — le thread de fond
            // ne tourne qu'au boot puis chaque heure. Le bouton « Vérifier » du
            // dialog Réglages obtient un résultat immédiat ET honnête :
            // `checked:false` = le check a échoué (réseau) — l'UI ne doit PAS
            // afficher « à jour » dans ce cas (c'était le clic mort d'avant).
            let verdict = check_update(state);
            let latest = lockv(&state.update_latest).clone();
            let checked = !matches!(verdict, UpdateCheck::Unreachable);
            let sha256 = check_update_sha256_json(
                checked,
                latest.as_deref(),
                running_asset(),
                expected_sha256,
            );
            json!({
                "ok": true,
                "checked": checked,
                "current": env!("CARGO_PKG_VERSION"),
                "latest": latest,
                "update_available": latest.is_some(),
                "sha256": sha256,
            })
        }
        "open_release_page" => {
            // Ouvre la page des releases dans le navigateur par défaut de la
            // machine qui fait tourner le moteur — FIX du clic mort : dans la
            // webview Tauri (desktop), `window.open` est neutralisé, donc le
            // badge « mise à jour » et le bouton des réglages passent par ici.
            // URL FIXE sans argument : aucune surface d'injection ; non exposé
            // au gateway (le serveur n'a pas à ouvrir des navigateurs).
            const RELEASES_URL: &str =
                "https://github.com/DeamonDev888/mcp-control/releases/latest";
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
                #[cfg(not(any(
                    windows,
                    target_os = "macos",
                    all(unix, not(target_os = "macos"))
                )))]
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
                    "error": "pas de navigateur lançable sur cette machine — ouvre l'URL à la main",
                })
            }
        }
        "install_update" => perform_auto_update(state),
        "download_update" => {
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
            let url = format!(
                "https://github.com/DeamonDev888/mcp-control/releases/latest/download/{asset}"
            );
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
                #[cfg(not(any(
                    windows,
                    target_os = "macos",
                    all(unix, not(target_os = "macos"))
                )))]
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
                    "error": "pas de navigateur lançable sur cette machine — ouvre l'URL à la main",
                })
            }
        }
        "reset_state" => {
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
                    servers.retain(|s| {
                        s.origin != Origin::Discovered && !s.id.starts_with("litemcp-")
                    });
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
        "set_autostart" => {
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
        // Autoboot PAR SERVEUR : « ce serveur est relancé automatiquement au
        // démarrage de MCP Control (et après un crash) ». Persisté dans
        // config.json, indépendant de l'autostart OS de l'application.
        "set_http_config" => {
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
            } = match resolve_http_endpoint_config(
                &current.0,
                &store_id,
                auth_header,
                auth_prefix,
                &req,
            ) {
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
        "set_env" => {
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
                    if let Some(vs) = v.as_str() {
                        if let Err(e) = push_update(k, vs) {
                            return json!({"ok": false, "error": e});
                        }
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
            let unset: Vec<String> = req
                .get("unset")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                        .filter(|k| is_valid_env_key(k))
                        .collect()
                })
                .unwrap_or_default();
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
        "set_auto_restart" => {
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
        "set_favorite" => {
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
        "ssh_discover" => {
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
            let host_cfg = match resolve_ssh_host_from_req(state, &req, ip, false) {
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
        "ssh_bootstrap" => {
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
            let host_cfg = match resolve_ssh_host_from_req(state, &req, ip, true) {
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
        "ssh_test" => {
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
            let host_cfg = match resolve_ssh_host_from_req(state, &req, safe_ip, false) {
                Ok(c) => c,
                Err(err_json) => return err_json,
            };
            ssh_test_host(state, &host_cfg)
        }
        "ssh_cli_control" => {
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
            let host_cfg = match resolve_ssh_host_from_req(state, &req, ip, false) {
                Ok(c) => c,
                Err(err_json) => return err_json,
            };
            ssh_cli_control(state, &host_cfg, &op)
        }
        "ssh_config_hosts" => {
            let hosts: Vec<Value> = probe::read_local_ssh_config_hosts()
                .iter()
                .map(probe::LocalSshConfigHost::to_json)
                .collect();
            json!({"ok": true, "hosts": hosts})
        }
        "import_peer" => {
            let ip = req.get("ip").and_then(|x| x.as_str()).unwrap_or("");
            if ip.is_empty() {
                return json!({"ok": false, "error": "ip manquante"});
            }
            import_peer(state, ip)
        }
        "server_unpair" => crate::auth::net::handle_server_unpair(state, body),
        "server_auth_env" => {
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
                    let trusted_val =
                        match (auth_st.keyid.as_deref(), auth_st.public_key.as_deref()) {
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
        "call_tool" => {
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
                        None => Err(
                            "machine SSH non enregistrée — réenregistre-la dans Machines"
                                .to_string(),
                        ),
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
                    None => {
                        Err("pont stdio hybride non prêt — redémarrez ou sondez le serveur".into())
                    }
                }
            };
            match res {
                Ok((res, elapsed_ms)) => {
                    json!({"ok": true, "result": res, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "toggle_tool" => {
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
        "install_store" => {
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
                    let env = env_from_json(&req);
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
                            return install_obsidian_plugin_action(state, &req, it.name);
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
                            || !headers_from_json(&req).is_empty()
                            || !env.is_empty();

                        let mut resolved_opt: Option<ResolvedHttpEndpoint> = None;
                        let mut auto_ver: Option<String> = None;
                        if http_spec.id == "obsidian" && !has_manual_input {
                            let (_, vaults) = super::obsidian::discover_local_vaults(true);
                            if let Some(vault) = super::obsidian::pick_vault(&vaults, req_vault) {
                                if let Some(key) = vault.api_key() {
                                    let (port, tls) = vault.effective_endpoint();
                                    resolved_opt = Some(ResolvedHttpEndpoint {
                                        host: "127.0.0.1".to_string(),
                                        port,
                                        path: super::obsidian::OBSIDIAN_MCP_PATH.to_string(),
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
                            None => match resolve_http_store_config(http_spec, &req) {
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
                        let (bin_path, downloaded_version) = match download_store_release_binary(
                            rel_spec, &bin_dir,
                        ) {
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
        "update_store" => {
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
                                .unwrap_or_else(|| {
                                    std::env::temp_dir().join("mcp-control").join(&sid)
                                })
                        })
                    })
                    .unwrap_or_else(|| std::env::temp_dir().join("mcp-control").join(&sid));
                #[cfg(not(test))]
                let (bin_path, downloaded_version) =
                    match download_store_release_binary(rel_spec, &bin_dir) {
                        Ok((p, v)) => (p, Some(v)),
                        Err(e) => {
                            return json!({
                                "ok": false,
                                "error": format!("mise à jour {} impossible : {e}", it.name)
                            });
                        }
                    };
                #[cfg(test)]
                let (bin_path, downloaded_version): (
                    std::path::PathBuf,
                    Option<String>,
                ) = (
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
                #[cfg(not(test))]
                let _ = refresh_store_versions(Some(&[it.id.to_string()]));
                let mut target_ver = cached_store_version(it.id)
                    .or_else(|| (!it.version.is_empty()).then(|| it.version.to_string()));
                if it.id == "obsidian" {
                    let (_, vaults) = super::obsidian::discover_local_vaults(true);
                    if let Some(v) = vaults.iter().find(|v| v.plugin_installed) {
                        if let Ok(inst) =
                            super::obsidian::install_obsidian_plugin_in_vault(&v.path, None)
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
        "uninstall_store" => {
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
                super::obsidian::set_native_obsidian_dismissed(true);
            }
            let pkg_key = cmd_info.as_ref().and_then(|(p, a)| store_package_key(p, a));
            let cache_shared = if let Some(ref key) = pkg_key {
                let servers = lockv(&state.servers);
                servers.iter().any(|s| {
                    let other_cmd = match &s.transport {
                        Transport::Stdio { program, args, .. } => {
                            Some((program.as_str(), args.as_slice()))
                        }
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
            if let Some(rel_spec) = find_github_release(sid.strip_prefix("store-").unwrap_or(&sid))
            {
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
        "import_mcp" => {
            let raw = req.get("text").and_then(|x| x.as_str()).unwrap_or("");
            import_mcp_text(state, raw)
        }
        "obsidian_status" => {
            let (cfg_found, vaults) = super::obsidian::discover_local_vaults(true);
            super::obsidian::obsidian_status_json(cfg_found, &vaults)
        }
        "obsidian_install_plugin" => install_obsidian_plugin_action(state, &req, "Obsidian"),
        "pair_list" => crate::auth::pair::list(state, crate::types::now_ts()),
        // ---- actions LOCALES d'authentification (droit `admin`, jamais au gateway)
        "pair_approve" => {
            let pair_id = req
                .get("pair_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let rights: Vec<String> = req
                .get("rights")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            match crate::auth::pair::approve(
                state,
                &pair_id,
                rights.clone(),
                crate::types::now_ts(),
            ) {
                Ok(v) => {
                    if let Err(e) = save_config_checked(state) {
                        return json!({"ok": false, "error": format!("config non écrite : {e}")});
                    }
                    add_log(
                        state,
                        "info",
                        &format!(
                            "[auth] appairage approuvé : {} — droits {:?}",
                            v.get("keyid").and_then(|x| x.as_str()).unwrap_or("?"),
                            rights
                        ),
                    );
                    v
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "pair_reject" => {
            let pair_id = req.get("pair_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::pair::reject(state, pair_id, crate::types::now_ts()) {
                Ok(v) => {
                    add_log(state, "info", "[auth] appairage refusé localement");
                    v
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "local_client_pair" => crate::auth::net::handle_local_client_pair(state, &req),
        "client_list" => clients_json(state),
        "client_set_scopes" => {
            let keyid = req.get("keyid").and_then(|x| x.as_str()).unwrap_or("");
            let rights: Vec<String> = req
                .get("rights")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            let res = lockv(&state.settings)
                .auth
                .set_rights(keyid, rights.clone());
            match res {
                Ok(()) => {
                    crate::auth::confirm::purge_client(keyid);
                    if let Err(e) = save_config_checked(state) {
                        return json!({"ok": false, "error": format!("config non écrite : {e}")});
                    }
                    add_log(
                        state,
                        "info",
                        &format!("[auth] droits de {} : {:?}", keyid, rights),
                    );
                    json!({"ok": true, "keyid": keyid, "rights": rights})
                }
                Err(e) => json!({"ok": false, "error": e.motif()}),
            }
        }
        "client_revoke" => {
            let keyid = req.get("keyid").and_then(|x| x.as_str()).unwrap_or("");
            let res = lockv(&state.settings).auth.revoke(keyid);
            match res {
                Ok(()) => {
                    crate::auth::confirm::purge_client(keyid);
                    let revoked_at = lockv(&state.settings)
                        .auth
                        .find(keyid)
                        .and_then(|c| c.revoked_at.clone())
                        .unwrap_or_default();
                    if let Err(e) = save_config_checked(state) {
                        return json!({"ok": false, "error": format!("config non écrite : {e}")});
                    }
                    add_log(
                        state,
                        "info",
                        &format!(
                            "[auth] client révoqué : {} — refus à la requête suivante",
                            keyid
                        ),
                    );
                    json!({"ok": true, "keyid": keyid, "revoked_at": revoked_at})
                }
                Err(e) => json!({"ok": false, "error": e.motif()}),
            }
        }
        "client_rotate" => {
            let keyid = req.get("keyid").and_then(|x| x.as_str()).unwrap_or("");
            let new_keyid = req
                .get("new_keyid")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let public_key = req
                .get("public_key")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let res = lockv(&state.settings)
                .auth
                .rotate(keyid, new_keyid, public_key);
            match res {
                Ok(rec) => {
                    crate::auth::confirm::purge_client(keyid);
                    if let Err(e) = save_config_checked(state) {
                        return json!({"ok": false, "error": format!("config non écrite : {e}")});
                    }
                    add_log(
                        state,
                        "info",
                        &format!("[auth] rotation {} → {}", keyid, rec.keyid),
                    );
                    json!({"ok": true, "keyid": rec.keyid, "rights": rec.rights, "rotated_from": keyid})
                }
                Err(e) => json!({"ok": false, "error": e.motif()}),
            }
        }
        // ---- Écran « Accès » (lot M3, docs/auth.md §5) ---------------------
        // Tout ce qui suit est LOCAL : `action_reservee_admin` refuse un appel
        // venu du LAN avant le dispatcher, et `confirm` refuse en plus un
        // acteur qui n'est pas la session locale (défense en profondeur).
        "access_list" => {
            let mut v = crate::auth::confirm::list(state, crate::auth::confirm::Actor::LocalAdmin);
            let pairs = crate::auth::pair::list(state, crate::types::now_ts());
            let (server, ui_bind, ui_port, tls_fp, tls_bind_refused, tls_notice) = {
                let st = lockv(&state.settings);
                (
                    st.auth.server.clone(),
                    st.ui_bind.clone(),
                    st.ui_port,
                    st.auth.tls_fp.clone(),
                    st.auth.tls_bind_refused,
                    st.auth.tls_notice.clone(),
                )
            };
            let keyring_block = server.as_ref().and_then(|_| {
                let svc = crate::auth::secret::service()?;
                crate::auth::secret::load_client_key(
                    Some(&svc),
                    crate::auth::secret::ACCOUNT_SERVER,
                )
                .ok()
                .flatten()
            });
            let server_identity = match server.as_ref() {
                Some(ident) => json!({
                    "keyid": ident.keyid,
                    "fingerprint": crate::auth::registry::fingerprint_of(&ident.public_key)
                        .unwrap_or_default(),
                    "fingerprint_court": crate::auth::registry::short_fingerprint_of(&ident.public_key)
                        .unwrap_or_default(),
                    "storage": server_storage_kind(
                        ident,
                        &state.config_path,
                        keyring_block.as_deref(),
                    ),
                }),
                None => json!({
                    "keyid": "",
                    "fingerprint": "",
                    "fingerprint_court": "",
                    "storage": "unavailable",
                }),
            };
            drop(keyring_block);
            let tls_active = !tls_fp.is_empty();
            let ui_url = current_ui_url(&ui_bind, ui_port, tls_active, tls_bind_refused);
            if let Value::Object(o) = &mut v {
                // Contrat des actions locales : `ok` explicite. Sans lui, l'écran
                // « Accès » s'arrête sur « lecture impossible » et n'affiche rien.
                o.insert("ok".into(), json!(true));
                o.insert(
                    "clients".into(),
                    clients_json(state)
                        .get("clients")
                        .cloned()
                        .unwrap_or(json!([])),
                );
                o.insert(
                    "pairs".into(),
                    pairs.get("pending").cloned().unwrap_or(json!([])),
                );
                o.insert("pairs_max".into(), pairs["pending_max"].clone());
                o.insert("pairs_ttl_secs".into(), pairs["ttl_secs"].clone());
                o.insert("server_pub".into(), pairs["server_pub"].clone());
                o.insert("server_identity".into(), server_identity);
                o.insert(
                    "sessions".into(),
                    json!({
                        "active": crate::auth::session::active_count(),
                        "max": crate::auth::session::MAX_SESSIONS,
                    }),
                );
                o.insert(
                    "tls".into(),
                    json!({
                        "compiled": crate::auth::net::tls_compiled(),
                        "active": tls_active,
                        "fingerprint": tls_fp,
                        "bind_refused": tls_bind_refused,
                        "notice": tls_notice,
                    }),
                );
                o.insert("ui_url".into(), json!(ui_url));
            }
            v
        }
        "confirm_approve" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            let mode = req.get("mode").and_then(|x| x.as_str()).unwrap_or("once");
            match crate::auth::confirm::approve(
                state,
                id,
                mode,
                crate::auth::confirm::Actor::LocalAdmin,
            ) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "confirm_deny" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::confirm::deny(state, id, crate::auth::confirm::Actor::LocalAdmin) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "grant_revoke" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::confirm::revoke(state, id, crate::auth::confirm::Actor::LocalAdmin) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        other => {
            if let Some(res) = crate::swarm::handle_swarm_action(state, other, &req) {
                res
            } else {
                json!({"ok": false, "error": format!("action inconnue: {}", other)})
            }
        }
    }
}

/// Registre des clients, tel que l'écran « Accès » et `client_list` l'affichent
/// (clés PUBLIQUES et empreintes seulement — aucun secret, par construction).
fn clients_json(state: &Arc<AppState>) -> Value {
    let settings = lockv(&state.settings);
    let now = crate::types::now_ts();
    let clients: Vec<Value> = settings
        .auth
        .clients
        .iter()
        .map(|c| {
            let mut v = c.to_json();
            if let Value::Object(o) = &mut v {
                o.insert(
                    "fingerprint".into(),
                    json!(crate::auth::registry::fingerprint_of(&c.public_key).unwrap_or_default()),
                );
                o.insert(
                    "fingerprint_court".into(),
                    json!(crate::auth::registry::short_fingerprint_of(&c.public_key)
                        .unwrap_or_default()),
                );
                o.insert("stale_180d".into(), json!(c.stale_180d(now)));
            }
            v
        })
        .collect();
    json!({ "ok": true, "clients": clients })
}

/// Empreinte SHA-256 de l'actif courant pour `check_update` (S3 pt 5).
pub(super) fn check_update_sha256_json<F>(
    checked: bool,
    latest: Option<&str>,
    asset: Option<&'static str>,
    lookup: F,
) -> Option<Value>
where
    F: FnOnce(&str, &str) -> Result<Sha256Lookup, &'static str>,
{
    if !checked {
        return None;
    }
    let (v, a) = latest.zip(asset)?;
    let tag = format!("v{}", v.strip_prefix('v').unwrap_or(v));
    Some(match lookup(&tag, a) {
        Ok(Sha256Lookup::Found(s)) => json!({"asset": a, "sha256": s, "note": Value::Null}),
        Ok(_) => json!({
            "asset": a,
            "sha256": Value::Null,
            "note": "absent ou illisible dans SHA256SUMS.txt"
        }),
        Err(e) => json!({"asset": a, "sha256": Value::Null, "note": e}),
    })
}

/// Stockage effectif de la clé privée Ed25519 du serveur sans jamais exposer de
/// secret (`"keyring"` si la clé du trousseau correspond à l'identité publiée,
/// sinon `"file_fallback"` si `auth/server.key` existe, sinon `"unavailable"`).
pub(super) fn server_storage_kind(
    ident: &crate::auth::ServerIdentity,
    config_path: &str,
    keyring_secret_block: Option<&str>,
) -> &'static str {
    if let Some(block) = keyring_secret_block {
        if let Ok(key) = ::litemcp::auth::sign::SigningKey::import(block) {
            if crate::crypto::hex(&key.verifying_key().to_bytes()) == ident.public_key {
                return "keyring";
            }
        }
    }
    if !config_path.trim().is_empty() {
        let dir = std::path::Path::new(config_path)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        if crate::auth::secret::server_key_path(dir).exists() {
            return "file_fallback";
        }
    }
    "unavailable"
}

/// URL courante de l'interface / appairage (`http(s)://hôte:port`), d'après
/// `ui_bind`, `ui_port` et TLS actif (repli `127.0.0.1` si `0.0.0.0` ou bind
/// refusé faute de feature `tls`).
pub(super) fn current_ui_url(
    ui_bind: &str,
    ui_port: u16,
    tls_active: bool,
    tls_bind_refused: bool,
) -> String {
    let scheme = if tls_active { "https" } else { "http" };
    let host = if tls_bind_refused {
        "127.0.0.1".to_string()
    } else {
        let b = ui_bind.trim();
        if b.is_empty() || matches!(b, "0.0.0.0" | "*" | "::" | "[::]") {
            "127.0.0.1".to_string()
        } else if b == "::1" || b == "[::1]" {
            "[::1]".to_string()
        } else if b.contains(':') && !b.starts_with('[') {
            format!("[{b}]")
        } else {
            b.to_string()
        }
    };
    format!("{scheme}://{host}:{ui_port}")
}

#[cfg(test)]
mod obsidian_url_tests {
    use super::*;

    fn resoudre(url: &str) -> Result<ResolvedHttpEndpoint, String> {
        let req = json!({ "url": url, "api_key": "deadbeef" });
        resolve_http_endpoint_config(
            "https://127.0.0.1:27124/mcp/",
            "obsidian",
            "Authorization",
            "Bearer ",
            &req,
        )
    }

    /// Normalisation du chemin racine : indépendante de la feature `tls`
    /// (URL http, donc valable aussi en --no-default-features).
    #[test]
    fn url_racine_obsidian_normalisee_vers_mcp() {
        let ep = resoudre("http://127.0.0.1:27124/").expect("resolution valide");
        assert_eq!(ep.host, "127.0.0.1");
        assert_eq!(ep.port, 27124);
        assert_eq!(ep.path, "/mcp/");
        assert!(!ep.tls);
        assert_eq!(
            ep.headers,
            vec![("Authorization".to_string(), "Bearer deadbeef".to_string())]
        );
    }

    /// URL https racine : normalisée si TLS est compilé, refusée proprement sinon.
    #[test]
    fn url_racine_obsidian_https_selon_feature_tls() {
        let res = resoudre("https://127.0.0.1:27124/");
        if crate::auth::net::tls_compiled() {
            let ep = res.expect("resolution valide");
            assert_eq!(ep.path, "/mcp/");
            assert!(ep.tls);
        } else {
            let err = match res {
                Ok(_) => panic!("https doit être refusé sans la feature tls"),
                Err(e) => e,
            };
            assert!(
                err.contains("TLS non supporté"),
                "erreur inattendue : {err}"
            );
        }
    }
}
