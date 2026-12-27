use super::*;

pub(super) type HttpConfigEntry = (Option<String>, Vec<(String, String)>);

pub(super) struct ResolvedHttpEndpoint {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) path: String,
    pub(super) tls: bool,
    pub(super) headers: Vec<(String, String)>,
    pub(super) has_explicit_auth: bool,
}

pub(super) fn extract_json_http_entry(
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

pub(super) fn parse_config_str(
    raw: &str,
    preferred_id: &str,
) -> Result<Option<HttpConfigEntry>, String> {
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
pub(super) fn resolve_http_endpoint_config(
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

pub(super) fn resolve_http_store_config(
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

pub(super) fn remote_target_host(req: &Value) -> Option<String> {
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
