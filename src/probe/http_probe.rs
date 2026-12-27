//! Sonde MCP d'un serveur HTTP local.

use super::*;

/// Probe MCP streamable-HTTP complète : initialize + tools/list.
pub(super) type InitForm<'a> = (&'a Value, &'a [(&'a str, &'a str)], bool);

pub fn probe_http(port: u16, path: &str, timeout_ms: u64) -> McpProbe {
    probe_http_with(port, path, timeout_ms, &ProbeHint::default())
}

/// Probe MCP streamable-HTTP avec indice de sonde légère (P1 rang 2).
pub fn probe_http_with(port: u16, path: &str, timeout_ms: u64, hint: &ProbeHint<'_>) -> McpProbe {
    probe_http_with_opts(port, path, timeout_ms, hint, false, &[])
}

/// Probe MCP streamable-HTTP avec TLS optionnel et en-têtes personnalisés.
pub fn probe_http_with_opts(
    port: u16,
    path: &str,
    timeout_ms: u64,
    hint: &ProbeHint<'_>,
    tls: bool,
    custom_headers: &[(String, String)],
) -> McpProbe {
    let quick = Duration::from_millis(timeout_ms.min(1500));
    let (open_host, other_open) = if port_open("127.0.0.1", port, quick) {
        (
            "127.0.0.1",
            port_open("::1", port, Duration::from_millis(200)),
        )
    } else if port_open("::1", port, quick) {
        ("::1", false)
    } else {
        return McpProbe::fail(
            "port fermé (rien n'écoute sur ::1 ni 127.0.0.1)".to_string(),
            false,
        );
    };
    let client_info = json!({
        "name": "mcp-control",
        "version": env!("CARGO_PKG_VERSION")
    });
    let init_params = json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {},
        "clientInfo": client_info.clone()
    });
    // Protocole 2026-07-28 (stateless) : certains serveurs (rust-mcp-sdk 2.x)
    // REFUSENT un initialize nu — il leur faut `Mcp-Method` + les clés `_meta`
    // io.modelcontextprotocol/*. On sonde donc en 2 temps : legacy d'abord
    // (majorité des serveurs), stateless en repli.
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
    let other_host = if open_host == "::1" {
        "127.0.0.1"
    } else {
        "::1"
    };
    let hosts: &[&str] = if other_open {
        &[open_host, other_host]
    } else {
        std::slice::from_ref(&open_host)
    };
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
    let t0 = Instant::now();
    // MOTIF D'ERREUR (audit 03, constat 4) : l'hôte de repli (::1 ou
    // 127.0.0.1) n'a jamais accepté la connexion — son erreur (souvent
    // « connexion refusée ») ne doit pas écraser celle de l'hôte qui a
    // ACCEPTÉ (délai dépassé, réponse invalide…). On publie toujours
    // l'erreur de l'hôte joignable en priorité.
    let mut attempt: Option<(serde_json::Value, String, RespHead, u64, bool)> = None;
    let mut err_hote: Option<String> = None;
    let mut err_repli: Option<String> = None;
    let mut muet = false;
    'probe: for (params, hdrs, stateless) in init_forms {
        let merged_hdrs = merge_headers(custom_headers, hdrs);
        for &host in hosts {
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
                    attempt = Some((
                        r,
                        host.to_string(),
                        h,
                        t_req.elapsed().as_millis() as u64,
                        stateless,
                    ));
                    break 'probe;
                }
                Err(e) => {
                    if e.contains(crate::auth::net::LOCKED_SERVER_MSG)
                        || e.contains(crate::auth::net::BEARER_LOCKED_MSG)
                    {
                        err_hote = Some(e);
                        muet = true;
                        break 'probe;
                    }
                    if host == open_host {
                        // PORT MUET (lot A) : la forme a expiré sans AUCUN octet
                        // de l'hôte vérifié ouvert — rejouer les formes suivantes
                        // (strict, server/discover) ne peut rien donner : un port
                        // qui n'écrit jamais un octet n'en écrira pas davantage
                        // pour une autre requête. L'ancien code encaissait les
                        // 3 formes (~18-25 s de classement pour un muet).
                        let muet_forme = zero_octets(&e, open_host);
                        err_hote = Some(e);
                        if muet_forme {
                            muet = true;
                            break 'probe;
                        }
                    } else {
                        err_repli = Some(e);
                    }
                }
            }
        }
    }
    // 3e forme : serveurs stateless 2026-07-28 qui n'implémentent PAS
    // `initialize` (rust-mcp-sdk 2.x répond « No handler is implemented for
    // custom requests »). La découverte passe par `server/discover`, et le
    // serverInfo vit sous result._meta["io.modelcontextprotocol/serverInfo"].
    let mut discovered: Option<serde_json::Value> = None;
    // PORT MUET : la 3e forme est sautée elle aussi — un port qui n'a répondu
    // aucun octet aux deux premières n'en répondra pas davantage à celle-ci.
    if attempt.is_none() && !muet {
        let discover_hdrs: [(&str, &str); 2] = [
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "server/discover"),
        ];
        let merged_discover = merge_headers(custom_headers, &discover_hdrs);
        for &host in hosts {
            let t_req = Instant::now();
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
                // VALIDATION STRICTE du repli stateless : `server/discover`
                // doit prouver qu'il est un serveur MCP, sinon un port qui
                // répond {"result":{}} à n'importe quoi passe (faux positif).
                // La preuve est serverInfo sous _meta (spec 2026-07-28).
                let proof = r
                    .get("_meta")
                    .and_then(|m| m.get("io.modelcontextprotocol/serverInfo"))
                    .and_then(|si| si.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|n| !n.trim().is_empty())
                    .unwrap_or(false);
                if !proof {
                    let motif =
                        "server/discover sans serverInfo : ce port ne parle pas MCP".to_string();
                    if host == open_host {
                        err_hote = Some(motif);
                    } else {
                        err_repli = Some(motif);
                    }
                    continue;
                }
                discovered = Some(r);
                attempt = Some((
                    serde_json::Value::Null,
                    host.to_string(),
                    h,
                    t_req.elapsed().as_millis() as u64,
                    true,
                ));
                break;
            }
        }
    }
    let (res, host, head, latency, stateless_mode) = match attempt {
        Some(x) => x,
        None => {
            let motif = err_hote
                .or(err_repli)
                .unwrap_or_else(|| "pas de réponse initialize".to_string());
            if motif.contains(crate::auth::net::LOCKED_SERVER_MSG) {
                let health = health_ok_host(open_host, port, timeout_ms.clamp(400, 1200));
                let mut probe = McpProbe::locked_litemcp(
                    open_host.to_string(),
                    health,
                    t0.elapsed().as_millis() as u64,
                );
                let (in_container, container_name) = port_owner_container(port);
                probe.in_container = in_container;
                probe.container_name = container_name;
                return probe;
            }
            if motif.contains(crate::auth::net::BEARER_LOCKED_MSG) {
                let health = health_ok_host(open_host, port, timeout_ms.clamp(400, 1200));
                let mut probe = McpProbe::locked_bearer(
                    open_host.to_string(),
                    health,
                    t0.elapsed().as_millis() as u64,
                );
                let (in_container, container_name) = port_owner_container(port);
                probe.in_container = in_container;
                probe.container_name = container_name;
                if probe.lang.is_none() {
                    probe.lang = port_owner_lang(port);
                }
                return probe;
            }
            return McpProbe::fail(motif, true);
        }
    };
    // serverInfo : à la racine (initialize) ou sous _meta (server/discover).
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
    // serverInfo.name + version n'ont pas changé, on saute /sse, WS,
    // port_owner_lang, /health et tools/list (réutilisés en cache).
    let sse = head.sse();
    if hint.reuse_metadata_if_unchanged
        && name.as_deref() == hint.prev_name
        && version.as_deref() == hint.prev_version
    {
        let locked = crate::auth::net::outbound_identity_for(&host, port)
            .ok()
            .flatten()
            .is_some();
        return McpProbe {
            mcp_up: true,
            port_open: true,
            locked,
            pid: None,
            host: Some(host),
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

    // Classification transport — le Content-Type de l'initialize NE SUFFIT PAS :
    // FastMCP httpStream répond en text/event-stream (mcp-proxy encode les
    // réponses JSON-RPC en événements SSE, enableJsonResponse=false par défaut)
    // tout en restant du streamable HTTP, et co-sert /sse (compat 2024-11-05).
    // sse = encodage SSE des réponses ; sse_endpoint = /sse legacy co-servi.
    // Le transport réel est streamable HTTP dans tous les cas ici (le POST
    // initialize a été répondu) — un vrai serveur SSE-only échouerait avant.
    let sse_path = if path == "/sse" { path } else { "/sse" };
    let sse_endpoint = if tls {
        false
    } else {
        sse_get_host(&host, port, sse_path, timeout_ms.clamp(500, 1200))
    };
    // Transport WS : upgrade WebSocket acceptée (101) → badge « WS » dans l'UI.
    let ws = if tls {
        false
    } else {
        ws_upgrade_host(&host, port, path, timeout_ms.clamp(300, 800))
    };
    // Langage : 1) en-têtes Server/X-Powered-By ; 2) process qui écoute le port.
    // Il sert aussi à arbitrer FastMCP Python vs TypeScript.
    let lang_hint = detect_lang_http(&head, name.as_deref()).or_else(|| port_owner_lang(port));
    // Fingerprint : la sonde /health ne part que si l'initialize a répondu
    // 2026-07-28 (requête émise : 2024-11-05) — aucune requête de plus pour les
    // serveurs qui négocient normalement. Les signatures fortes (litemcp,
    // FastMCP) passent avant la détection par nom du framework.
    let health = !tls
        && protocol.as_deref() == Some(crate::LITEMCP_PROTOCOL)
        && health_ok_host(&host, port, timeout_ms.clamp(400, 1200));
    let fw = crate::frameworks::detect(
        name.as_deref(),
        protocol.as_deref(),
        health,
        sse,
        sse_endpoint,
        lang_hint.as_deref(),
    );
    let framework = fw.map(|f| f.id.to_string());
    // 3) sinon le framework (litemcp = lib Rust par définition, idem rmcp…)
    let lang = lang_hint.or_else(|| fw.map(|f| f.lang.to_string()));
    let mut session_hdr: Vec<(&str, &str)> = Vec::new();
    if !head.session_id.is_empty() {
        session_hdr.push(("Mcp-Session-Id", head.session_id.as_str()));
    }
    // Un serveur stateless 2026-07-28 attend les en-têtes `Mcp-Method` et le
    // bloc `_meta` sur CHAQUE requête, pas seulement sur initialize.
    if stateless_mode {
        session_hdr.push(("MCP-Protocol-Version", "2026-07-28"));
        session_hdr.push(("Mcp-Method", "tools/list"));
    }
    let tools = fetch_http_tools_paginated(
        &host,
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
    let locked = crate::auth::net::outbound_identity_for(&host, port)
        .ok()
        .flatten()
        .is_some();
    let (in_container, container_name) = port_owner_container(port);
    McpProbe {
        mcp_up: true,
        port_open: true,
        locked,
        pid: None,
        host: Some(host),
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
