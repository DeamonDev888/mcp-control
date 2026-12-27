use super::*;

/// Enregistre automatiquement dans MCP Control l'URL HTTP d'un agent résident
/// nouvellement démarré (s'il n'est pas déjà suivi sur ce port).
/// Hôte effectif d'un serveur HTTP (`None` = local/loopback, `Some(ip)` = distant) + drapeau `via_ssh`.
pub(super) fn server_host_scope(s: &crate::types::Server) -> (Option<String>, bool) {
    match &s.transport {
        Transport::Http { host, .. } => {
            let remote = host
                .as_deref()
                .filter(|h| !h.trim().is_empty() && !crate::is_loopback_bind(h))
                .map(str::to_string);
            (remote, s.via_ssh)
        }
        _ => (None, false),
    }
}

pub(super) fn instance_host_scope(state: &Arc<AppState>, inst_id: &str) -> (Option<String>, bool) {
    let servers = lockv(&state.servers);
    servers
        .iter()
        .find(|s| s.id == inst_id)
        .map(server_host_scope)
        .unwrap_or((None, false))
}

/// Suivi **automatique** (au simple affichage) : l'URL vient de l'instance, on
/// ne l'accepte que vers la loopback, l'hôte de l'instance ou cette machine.
/// Tout autre hôte demande une action explicite.
pub(super) fn auto_follow_allowed(state: &Arc<AppState>, inst_id: &str, url: &str) -> bool {
    let Some((host, ..)) = parse_http_url_parts_tls(url) else {
        return false;
    };
    let Some(host) = host else {
        return true;
    };
    if crate::is_loopback_bind(&host) {
        return true;
    }
    let same = |other: &str| other.eq_ignore_ascii_case(&host);
    match instance_host_scope(state, inst_id).0 {
        Some(inst_host) => same(&inst_host),
        None => lockv(&state.allowed_hosts).iter().any(|h| same(h)),
    }
}

pub(super) fn auto_follow_resident_url(
    state: &Arc<AppState>,
    inst_id: &str,
    url: &str,
    fallback_agent: &str,
    explicit_label: Option<&str>,
    cls: Option<&str>,
) -> Option<String> {
    let (raw_host, port, path, tls) = parse_http_url_parts_tls(url)?;
    let (inst_host, inst_via_ssh) = instance_host_scope(state, inst_id);
    let url_is_local = raw_host
        .as_deref()
        .map(crate::is_loopback_bind)
        .unwrap_or(true);
    let (eff_host, eff_via_ssh) = if url_is_local && inst_host.is_some() {
        (inst_host, inst_via_ssh)
    } else {
        (
            raw_host.filter(|h| !crate::is_loopback_bind(h)),
            inst_via_ssh && url_is_local,
        )
    };
    let existing_id = {
        let servers = lockv(&state.servers);
        servers.iter().find_map(|s| match &s.transport {
            Transport::Http { port: p, .. } if *p == port => {
                let (sh, _) = server_host_scope(s);
                if sh == eff_host {
                    Some(s.id.clone())
                } else {
                    None
                }
            }
            _ => None,
        })
    };
    let expected_label = explicit_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("swarm-{fallback_agent}"));
    if let Some(id) = existing_id {
        if cls.is_some() {
            set_swarm_class(state, &id, cls);
        }
        // Si un autre agent résident a repris ce port, resynchronise le label auto-généré
        // `swarm-<ancien>` vers `swarm-<nouveau>` pour éviter les doublons / faux noms.
        if !fallback_agent.trim().is_empty() {
            let renamed = {
                let mut servers = lockv(&state.servers);
                if let Some(srv) = servers.iter_mut().find(|s| s.id == id) {
                    if srv.label.starts_with("swarm-") && srv.label != expected_label {
                        let prev = std::mem::replace(&mut srv.label, expected_label.clone());
                        Some(prev)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(prev) = renamed {
                manage::save_config(state);
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] port {port} réattribué : '{prev}' → '{expected_label}'"),
                );
            }
        }
        return Some(id);
    }
    let label = expected_label;
    let mut add_req = json!({
        "action": "add",
        "label": label,
        "transport": "http",
        "port": port,
        "path": path,
        "tls": tls,
    });
    if let Some(h) = eff_host {
        add_req["host"] = json!(h);
        if eff_via_ssh {
            add_req["via_ssh"] = json!(true);
        }
    }
    let added = manage::handle_action(state, &add_req.to_string());
    if added.get("ok").and_then(Value::as_bool) == Some(true) {
        let fid = added
            .get("id")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        if let Some(ref id) = fid {
            if cls.is_some() {
                set_swarm_class(state, id, cls);
            }
        }
        fid
    } else {
        None
    }
}
