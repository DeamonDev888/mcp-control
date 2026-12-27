use super::*;

pub(super) fn do_pair_approve(state: &Arc<AppState>, req: &Value) -> Value {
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
    match crate::auth::pair::approve(state, &pair_id, rights.clone(), crate::types::now_ts()) {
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

pub(super) fn do_client_set_scopes(state: &Arc<AppState>, req: &Value) -> Value {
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

pub(super) fn do_client_revoke(state: &Arc<AppState>, req: &Value) -> Value {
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

pub(super) fn do_client_rotate(state: &Arc<AppState>, req: &Value) -> Value {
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

pub(super) fn do_access_list(state: &Arc<AppState>) -> Value {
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
        crate::auth::secret::load_client_key(Some(&svc), crate::auth::secret::ACCOUNT_SERVER)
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

/// Registre des clients, tel que l'écran « Accès » et `client_list` l'affichent
/// (clés PUBLIQUES et empreintes seulement — aucun secret, par construction).
pub(super) fn clients_json(state: &Arc<AppState>) -> Value {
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
