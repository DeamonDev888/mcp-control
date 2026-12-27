//! Appels et sonde MCP d'un serveur HTTP désigné par hôte.

use super::*;

/// Un appel JSON-RPC HTTP vers un hôte précis (POST + parse).
pub fn rpc_call_host(
    host: &str,
    port: u16,
    path: &str,
    method: &str,
    params: Value,
    id: u64,
    timeout_ms: u64,
) -> Result<(Value, RespHead), String> {
    rpc_call_host_headers(host, port, path, method, params, id, timeout_ms, &[])
}

/// Extrait un [`ToolInfo`] complet (nom, description jusqu'à 4096 car., schéma JSON
/// `inputSchema` éventuel) depuis une entrée `tools/list`.
pub fn parse_tool_info(t: &Value) -> ToolInfo {
    ToolInfo {
        name: t
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("?")
            .to_string(),
        desc: t
            .get("description")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .chars()
            .take(4096)
            .collect(),
        input_schema: t.get("inputSchema").filter(|v| !v.is_null()).cloned(),
    }
}

/// Exécute un appel `tools/call` sur un serveur MCP HTTP (mode stateless LiteMCP
/// `2026-07-28` ou MCP HTTP standard avec repli automatique `initialize` pour
/// récupérer `Mcp-Session-Id`). Retourne `(résultat, durée_ms)`.
/// Récupère tous les outils d'un serveur HTTP MCP avec pagination `nextCursor`
/// (plafonné à 16 pages) et notification `notifications/initialized` préalable
/// en mode stateful (`Mcp-Session-Id`) `[H-15]`.
#[allow(clippy::too_many_arguments)]
pub(super) fn fetch_http_tools_paginated(
    host: &str,
    port: u16,
    path: &str,
    timeout_ms: u64,
    stateless_mode: bool,
    session_id: &str,
    strict_meta: &Value,
    session_hdr: &[(&str, &str)],
    tls: bool,
    custom_headers: &[(String, String)],
) -> Vec<ToolInfo> {
    if !stateless_mode && !session_id.is_empty() {
        let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let sess_hdr = [("Mcp-Session-Id", session_id)];
        let notif_hdrs = merge_headers(custom_headers, &sess_hdr);
        let _ = http_post_host_tls(
            host,
            port,
            path,
            notif,
            timeout_ms.min(2000),
            &notif_hdrs,
            tls,
        );
    }
    let tools_hdrs = merge_headers(custom_headers, session_hdr);
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: std::collections::HashSet<String> = std::collections::HashSet::new();
    for page in 0..16u64 {
        let mut params = if stateless_mode {
            json!({ "_meta": strict_meta })
        } else {
            json!({})
        };
        if let Some(ref c) = cursor {
            if let Some(obj) = params.as_object_mut() {
                obj.insert("cursor".into(), json!(c));
            }
        }
        let Ok((tr, _)) = rpc_call_host_headers_tls(
            host,
            port,
            path,
            "tools/list",
            params,
            2 + page,
            timeout_ms,
            &tools_hdrs,
            tls,
        ) else {
            break;
        };
        if let Some(arr) = tr.get("tools").and_then(|t| t.as_array()) {
            for t in arr {
                tools.push(parse_tool_info(t));
            }
        }
        let next = tr
            .get("nextCursor")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        match next {
            Some(c) if seen_cursors.insert(c.clone()) => cursor = Some(c),
            _ => break,
        }
    }
    tools
}

pub(super) fn litemcp_strict_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": crate::LITEMCP_PROTOCOL,
        "io.modelcontextprotocol/clientInfo": {
            "name": "mcp-control",
            "version": env!("CARGO_PKG_VERSION")
        },
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

pub(super) fn litemcp_tool_call_params(tool: &str, arguments: &Value) -> Value {
    json!({
        "name": tool,
        "arguments": arguments,
        "_meta": litemcp_strict_meta(),
    })
}

pub fn call_http_tool(
    host: &str,
    port: u16,
    path: &str,
    protocol: Option<&str>,
    tool: &str,
    arguments: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    call_http_tool_with_opts(
        host,
        port,
        path,
        protocol,
        tool,
        arguments,
        timeout_ms,
        false,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn call_http_tool_with_opts(
    host: &str,
    port: u16,
    path: &str,
    protocol: Option<&str>,
    tool: &str,
    arguments: Value,
    timeout_ms: u64,
    tls: bool,
    custom_headers: &[(String, String)],
) -> Result<(Value, u64), String> {
    let t0 = Instant::now();
    let is_litemcp = protocol == Some(crate::LITEMCP_PROTOCOL);
    let strict_hdrs = [
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", tool),
        ("MCP-Protocol-Version", crate::LITEMCP_PROTOCOL),
    ];
    let merged_strict = merge_headers(custom_headers, &strict_hdrs);
    if is_litemcp {
        let params = litemcp_tool_call_params(tool, &arguments);
        let (res, _) = rpc_call_host_headers_tls(
            host,
            port,
            path,
            "tools/call",
            params,
            10,
            timeout_ms,
            &merged_strict,
            tls,
        )?;
        return Ok((res, t0.elapsed().as_millis() as u64));
    }

    let params = json!({
        "name": tool,
        "arguments": arguments,
    });
    let base_hdrs = merge_headers(custom_headers, &[]);
    // Mode MCP HTTP standard : essai direct, puis repli initialize + notifications/initialized + Mcp-Session-Id,
    // puis repli stateless LiteMCP 2026-07-28 si aucune session n'est obtenue.
    match rpc_call_host_headers_tls(
        host,
        port,
        path,
        "tools/call",
        params.clone(),
        10,
        timeout_ms,
        &base_hdrs,
        tls,
    ) {
        Ok((res, _)) => Ok((res, t0.elapsed().as_millis() as u64)),
        Err(first_err) => {
            let init_params = json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "mcp-control", "version": env!("CARGO_PKG_VERSION")},
            });
            if let Ok((_, head)) = rpc_call_host_headers_tls(
                host,
                port,
                path,
                "initialize",
                init_params,
                1,
                timeout_ms,
                &base_hdrs,
                tls,
            ) {
                if !head.session_id.is_empty() {
                    let sess_hdr = [("Mcp-Session-Id", head.session_id.as_str())];
                    let hdrs = merge_headers(custom_headers, &sess_hdr);
                    let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
                    let _ = http_post_host_tls(
                        host,
                        port,
                        path,
                        notif,
                        timeout_ms.min(2000),
                        &hdrs,
                        tls,
                    );
                    let (res, _) = rpc_call_host_headers_tls(
                        host,
                        port,
                        path,
                        "tools/call",
                        params,
                        10,
                        timeout_ms,
                        &hdrs,
                        tls,
                    )?;
                    return Ok((res, t0.elapsed().as_millis() as u64));
                }
            }
            let strict_params = litemcp_tool_call_params(tool, &arguments);
            if let Ok((res, _)) = rpc_call_host_headers_tls(
                host,
                port,
                path,
                "tools/call",
                strict_params,
                10,
                timeout_ms,
                &merged_strict,
                tls,
            ) {
                return Ok((res, t0.elapsed().as_millis() as u64));
            }
            Err(first_err)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn rpc_call_host_headers(
    host: &str,
    port: u16,
    path: &str,
    method: &str,
    params: Value,
    id: u64,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
) -> Result<(Value, RespHead), String> {
    rpc_call_host_headers_tls(
        host,
        port,
        path,
        method,
        params,
        id,
        timeout_ms,
        extra_headers,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn rpc_call_host_headers_tls(
    host: &str,
    port: u16,
    path: &str,
    method: &str,
    params: Value,
    id: u64,
    timeout_ms: u64,
    extra_headers: &[(&str, &str)],
    tls: bool,
) -> Result<(Value, RespHead), String> {
    let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    let (bytes, head) =
        http_post_host_tls(host, port, path, &body, timeout_ms, extra_headers, tls)?;
    let v =
        extract_json(&bytes).ok_or_else(|| format!("réponse non JSON ({} octets)", bytes.len()))?;
    if let Some(err) = v.get("error") {
        return Err(format!("rpc error: {}", err));
    }
    // VALIDATION STRICTE sur `initialize` : c'est LA preuve qu'un port ouvert
    // parle MCP. Un port qui répond autre chose (API REST, page HTML, 200
    // vide) est rejeté ici — sinon le scan réseau invente des serveurs.
    // Les autres méthodes (tools/list, notifications…) ne sont PAS validées :
    // elles n'ont pas serverInfo par nature.
    if method == "initialize" {
        match crate::validate::validate_initialize(&v) {
            crate::validate::McpValid::Valid { .. } => {}
            crate::validate::McpValid::NotMcp => {
                return Err("initialize sans serverInfo : ce port ne parle pas MCP".to_string())
            }
            crate::validate::McpValid::NotJsonRpc => {
                return Err("réponse non JSON-RPC : ce port ne parle pas MCP".to_string())
            }
        }
    }
    Ok((v.get("result").cloned().unwrap_or(Value::Null), head))
}

/// Probe MCP streamable-HTTP sur un hôte précis : initialize + tools/list.
pub fn probe_http_host(host: &str, port: u16, path: &str, timeout_ms: u64) -> McpProbe {
    probe_http_host_with(host, port, path, timeout_ms, &ProbeHint::default())
}

/// Probe MCP streamable-HTTP sur un hôte précis avec indice de sonde légère (P1 rang 2).
pub fn probe_http_host_with(
    host: &str,
    port: u16,
    path: &str,
    timeout_ms: u64,
    hint: &ProbeHint<'_>,
) -> McpProbe {
    probe_http_host_with_opts(host, port, path, timeout_ms, hint, false, &[])
}

/// Probe MCP streamable-HTTP sur un hôte précis avec TLS optionnel et en-têtes personnalisés.
pub fn probe_http_host_with_opts(
    host: &str,
    port: u16,
    path: &str,
    timeout_ms: u64,
    hint: &ProbeHint<'_>,
    tls: bool,
    custom_headers: &[(String, String)],
) -> McpProbe {
    if !port_open(host, port, Duration::from_millis(timeout_ms.min(1500))) {
        return McpProbe::fail(format!("{}:{} injoignable", host, port), false);
    }
    let t0 = Instant::now();
    let client_info = json!({
        "name": "mcp-control",
        "version": env!("CARGO_PKG_VERSION")
    });
    let init_params = json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {},
        "clientInfo": client_info.clone()
    });
    let strict_meta = litemcp_strict_meta();
    let init_strict = json!({
        "protocolVersion": "2026-07-28",
        "capabilities": {},
        "clientInfo": client_info,
        "_meta": strict_meta.clone()
    });
    let strict_init_hdrs: [(&str, &str); 2] = [
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "initialize"),
    ];

    let prefer_strict =
        hint.prev_protocol == Some(crate::LITEMCP_PROTOCOL) || (23080..=23099).contains(&port);
    let init_forms: [InitForm<'_>; 2] = if prefer_strict {
        [
            (&init_strict, &strict_init_hdrs[..], true),
            (&init_params, &[][..], false),
        ]
    } else {
        [
            (&init_params, &[][..], false),
            (&init_strict, &strict_init_hdrs[..], true),
        ]
    };
    let mut attempt: Option<(serde_json::Value, RespHead, u64, bool)> = None;
    let mut err_hote: Option<String> = None;
    let mut muet = false;
    for (params, hdrs, stateless) in init_forms {
        let merged_hdrs = merge_headers(custom_headers, hdrs);
        let t_req = Instant::now();
        match rpc_call_host_headers_tls(
            host,
            port,
            path,
            "initialize",
            params.clone(),
            1,
            timeout_ms,
            &merged_hdrs,
            tls,
        ) {
            Ok((r, h)) => {
                attempt = Some((r, h, t_req.elapsed().as_millis() as u64, stateless));
                break;
            }
            Err(e) => {
                let is_locked = e.contains(crate::auth::net::LOCKED_SERVER_MSG)
                    || e.contains(crate::auth::net::BEARER_LOCKED_MSG);
                let muet_forme = zero_octets(&e, host);
                err_hote = Some(e);
                if is_locked || muet_forme {
                    muet = true;
                    break;
                }
            }
        }
    }

    let mut discovered: Option<serde_json::Value> = None;
    if attempt.is_none() && !muet {
        let discover_hdrs: [(&str, &str); 2] = [
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "server/discover"),
        ];
        let merged_discover = merge_headers(custom_headers, &discover_hdrs);
        if let Ok((r, h)) = rpc_call_host_headers_tls(
            host,
            port,
            path,
            "server/discover",
            json!({ "_meta": strict_meta.clone() }),
            1,
            timeout_ms,
            &merged_discover,
            tls,
        ) {
            let proof = r
                .get("_meta")
                .and_then(|m| m.get("io.modelcontextprotocol/serverInfo"))
                .and_then(|si| si.get("name"))
                .and_then(|n| n.as_str())
                .map(|n| !n.trim().is_empty())
                .unwrap_or(false);
            if proof {
                discovered = Some(r);
                attempt = Some((
                    serde_json::Value::Null,
                    h,
                    t0.elapsed().as_millis() as u64,
                    true,
                ));
            } else {
                err_hote =
                    Some("server/discover sans serverInfo : ce port ne parle pas MCP".to_string());
            }
        }
    }

    let (res, head, latency, stateless_mode) = match attempt {
        Some(x) => x,
        None => {
            let motif = err_hote.unwrap_or_else(|| "pas de réponse initialize".to_string());
            if motif.contains(crate::auth::net::LOCKED_SERVER_MSG) {
                let health = health_ok_host(host, port, timeout_ms.clamp(400, 1200));
                let mut probe = McpProbe::locked_litemcp(
                    host.to_string(),
                    health,
                    t0.elapsed().as_millis() as u64,
                );
                if crate::is_loopback_bind(host) {
                    let (in_container, container_name) = port_owner_container(port);
                    probe.in_container = in_container;
                    probe.container_name = container_name;
                }
                return probe;
            }
            if motif.contains(crate::auth::net::BEARER_LOCKED_MSG) {
                let health = health_ok_host(host, port, timeout_ms.clamp(400, 1200));
                let mut probe = McpProbe::locked_bearer(
                    host.to_string(),
                    health,
                    t0.elapsed().as_millis() as u64,
                );
                if crate::is_loopback_bind(host) {
                    let (in_container, container_name) = port_owner_container(port);
                    probe.in_container = in_container;
                    probe.container_name = container_name;
                    if probe.lang.is_none() {
                        probe.lang = port_owner_lang(port);
                    }
                }
                return probe;
            }
            return McpProbe::fail(motif, true);
        }
    };
    let si = discovered
        .as_ref()
        .and_then(|d| {
            d.get("_meta")
                .and_then(|m| m.get("io.modelcontextprotocol/serverInfo"))
        })
        .or_else(|| res.get("serverInfo"));
    let name = si
        .and_then(|s| s.get("name"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let version = si
        .and_then(|s| s.get("version"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let protocol = res
        .get("protocolVersion")
        .and_then(|x| x.as_str())
        .map(String::from)
        .or_else(|| {
            discovered
                .as_ref()
                .and_then(|d| d.get("supportedVersions"))
                .and_then(|v| v.as_array())
                .and_then(|a| a.first())
                .and_then(|x| x.as_str())
                .map(String::from)
        });

    // Sonde légère (P1 rang 2) : si le serveur était déjà UP et que
    // serverInfo.name + version n'ont pas changé, on saute /sse, WS, /health
    // et tools/list (réutilisés en cache).
    let sse = head.sse();
    if hint.reuse_metadata_if_unchanged
        && name.as_deref() == hint.prev_name
        && version.as_deref() == hint.prev_version
    {
        let locked = crate::auth::net::outbound_identity_for(host, port)
            .ok()
            .flatten()
            .is_some();
        return McpProbe {
            mcp_up: true,
            port_open: true,
            locked,
            pid: None,
            host: Some(host.to_string()),
            name,
            version,
            protocol,
            sse,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            tools: Vec::new(),
            metadata_reused: true,
            latency_ms: latency,
            error: None,
        };
    }

    // Même classification que probe_http (voir le commentaire là-bas) :
    // POST initialize répondu = streamable HTTP ; sse = encodage SSE des
    // réponses ; sse_endpoint = /sse legacy co-servi (FastMCP).
    let sse_path = if path == "/sse" { path } else { "/sse" };
    let sse_endpoint = if tls {
        false
    } else {
        sse_get_host(host, port, sse_path, timeout_ms.clamp(500, 1200))
    };
    // Transport WS : upgrade WebSocket acceptée (101) → badge « WS » dans l'UI.
    let ws = if tls {
        false
    } else {
        ws_upgrade_host(host, port, path, timeout_ms.clamp(300, 800))
    };
    let is_loopback = crate::is_loopback_bind(host);
    let lang_hint = detect_lang_http(&head, name.as_deref()).or_else(|| {
        if is_loopback {
            port_owner_lang(port)
        } else {
            None
        }
    });
    let health = !tls
        && protocol.as_deref() == Some(crate::LITEMCP_PROTOCOL)
        && health_ok_host(host, port, timeout_ms.clamp(400, 1200));
    let fw = crate::frameworks::detect(
        name.as_deref(),
        protocol.as_deref(),
        health,
        sse,
        sse_endpoint,
        lang_hint.as_deref(),
    );
    let framework = fw.map(|f| f.id.to_string());
    let lang = lang_hint.or_else(|| fw.map(|f| f.lang.to_string()));
    let mut session_hdr: Vec<(&str, &str)> = Vec::new();
    if !head.session_id.is_empty() {
        session_hdr.push(("Mcp-Session-Id", head.session_id.as_str()));
    }
    if stateless_mode {
        session_hdr.push(("MCP-Protocol-Version", "2026-07-28"));
        session_hdr.push(("Mcp-Method", "tools/list"));
    }
    let tools = fetch_http_tools_paginated(
        host,
        port,
        path,
        timeout_ms,
        stateless_mode,
        &head.session_id,
        &strict_meta,
        &session_hdr,
        tls,
        custom_headers,
    );
    let locked = crate::auth::net::outbound_identity_for(host, port)
        .ok()
        .flatten()
        .is_some();
    let (in_container, container_name) = if is_loopback {
        port_owner_container(port)
    } else {
        (false, None)
    };
    McpProbe {
        mcp_up: true,
        port_open: true,
        locked,
        pid: None,
        host: Some(host.to_string()),
        name,
        version,
        protocol,
        sse,
        sse_endpoint,
        ws,
        lang,
        framework,
        in_container,
        container_name,
        tools,
        metadata_reused: false,
        latency_ms: latency,
        error: None,
    }
}
