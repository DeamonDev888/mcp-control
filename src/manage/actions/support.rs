use super::*;

/// Port HTTP LOCAL d'un serveur (None : stdio, ou serveur distant). Un hôte
/// explicite de loopback (127.0.0.1, ::1, localhost) reste LOCAL : les serveurs
/// découverts et la plupart des serveurs ajoutés portent cet hôte.
pub(super) fn local_port_of(state: &Arc<AppState>, id: &str) -> Option<u16> {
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
pub(super) fn processus_lance(state: &Arc<AppState>, id: &str) -> Option<(u32, bool)> {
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
pub(super) fn etrangers_sur_port(port: u16, pid_lance: u32, vivant: bool) -> Vec<(u32, String)> {
    probe::port_listeners(port)
        .into_iter()
        .filter(|(pid, _)| !(vivant && *pid == pid_lance))
        .collect()
}

/// « node.exe (pid 5508), python.exe (pid 4242) » — pour un refus lisible.
pub(super) fn decrire_processus(v: &[(u32, String)]) -> String {
    v.iter()
        .map(|(pid, img)| format!("{img} (pid {pid})"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn is_via_ssh_http(state: &Arc<AppState>, id: &str) -> bool {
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

pub(super) fn parse_optional_ssh_port(req: &Value) -> Result<Option<Option<u16>>, String> {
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

pub(super) fn parse_optional_ssh_key(req: &Value) -> Result<Option<Option<String>>, String> {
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

pub(super) fn resolve_ssh_host_from_req(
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
pub(super) fn reset_spawn_retry(state: &AppState, id: &str) {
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
pub(super) fn normalize_bearer_value(raw: &str, auth_header: &str, auth_prefix: &str) -> String {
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

/// Empreinte SHA-256 de l'actif courant pour `check_update` (S3 pt 5).
pub(in crate::manage) fn check_update_sha256_json<F>(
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
pub(in crate::manage) fn server_storage_kind(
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
pub(in crate::manage) fn current_ui_url(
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
