use super::*;

/// Point de terminaison HTTP(S) du serveur MCP du plugin Obsidian.
pub(super) struct ObsidianEndpoint {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) path: String,
    pub(super) tls: bool,
    pub(super) headers: Vec<(String, String)>,
}

pub(super) fn upsert_obsidian_store_server(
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
    crate::manage::obsidian::set_native_obsidian_dismissed(false);
    #[cfg(not(test))]
    cycle_via_pool(state, std::slice::from_ref(&id));
    let st = lockv(&state.servers)
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.state.as_str().to_string())
        .unwrap_or_default();
    Ok((updated, st))
}

pub(super) fn install_obsidian_plugin_action(
    state: &Arc<AppState>,
    req: &Value,
    label: &str,
) -> Value {
    let req_vault = req
        .get("vault_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let target_vault = if let Some(vp) = req_vault {
        vp.to_string()
    } else {
        let (_, vaults) = crate::manage::obsidian::discover_local_vaults(false);
        match crate::manage::obsidian::pick_vault(&vaults, None) {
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
    let installed = match crate::manage::obsidian::install_obsidian_plugin_in_vault(
        &target_vault,
        key_override,
    ) {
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
                path: crate::manage::obsidian::OBSIDIAN_MCP_PATH.to_string(),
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
