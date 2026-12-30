use super::*;

pub(super) fn build_overview(state: &Arc<AppState>) -> Value {
    struct InstanceSnap {
        id: String,
        label: String,
        state: SState,
        url: Option<String>,
        host: Option<String>,
        via_ssh: bool,
        version: Option<String>,
        instance: Option<String>,
        workspace: Option<String>,
        locked: bool,
        paired: bool,
        supports_templates: bool,
        resident_list_tool: Option<&'static str>,
        tools_v030: bool,
    }
    struct ResidentSnap {
        id: String,
        label: String,
        state: SState,
        url: Option<String>,
        version: Option<String>,
        agent: Option<String>,
        bridge_port: Option<u16>,
        locked: bool,
        paired: bool,
        has_memory: bool,
        has_reload: bool,
    }

    let (instances_snap, residents_snap, mcp_targets) = {
        let servers = lockv(&state.servers);
        let mut insts = Vec::new();
        let mut ress = Vec::new();
        let mut targets = Vec::new();
        for s in servers.iter() {
            let url = server_url_str(&s.transport, s.bound_host.as_deref());
            let hybrid_path = if matches!(s.transport, Transport::Stdio { .. })
                || s.via_ssh
                || matches!(&s.transport, Transport::Http { tls, headers, .. } if *tls || !headers.is_empty())
            {
                Some(format!("/mcp/s/{}", s.id))
            } else {
                None
            };
            let auth = crate::auth::net::server_auth_status(s);
            let meta = detect_server(s);
            if !matches!(meta.as_ref().map(|m| m.kind), Some(SwarmKind::Instance))
                && (url.is_some() || hybrid_path.is_some())
            {
                targets.push(json!({
                    "id": s.id,
                    "label": s.label,
                    "transport": match s.transport {
                        Transport::Http { .. } => "http",
                        Transport::Stdio { .. } => "stdio",
                    },
                    "url": url,
                    "hybrid_path": hybrid_path,
                    "state": s.state.as_str(),
                    "swarm_kind": meta.as_ref().map(|m| m.kind.as_str()),
                }));
            }
            if let Some(m) = meta {
                match m.kind {
                    SwarmKind::Instance => {
                        let (inst_host, inst_via_ssh) = server_host_scope(s);
                        insts.push(InstanceSnap {
                            id: s.id.clone(),
                            label: s.label.clone(),
                            state: s.state,
                            url,
                            host: inst_host,
                            via_ssh: inst_via_ssh,
                            version: s.version.clone(),
                            instance: m.instance,
                            workspace: m.workspace,
                            locked: auth.locked,
                            paired: auth.paired,
                            supports_templates: tools::supports_templates(s),
                            resident_list_tool: tools::resident_list_tool(s),
                            tools_v030: tools::server_is_v030(s),
                        })
                    }
                    SwarmKind::Resident => ress.push(ResidentSnap {
                        id: s.id.clone(),
                        label: s.label.clone(),
                        state: s.state,
                        url,
                        version: s.version.clone(),
                        agent: m.agent,
                        bridge_port: m.bridge_port,
                        locked: auth.locked,
                        paired: auth.paired,
                        has_memory: tools::has_tool(s, tools::RES_MEMORY_SEARCH),
                        has_reload: tools::has_tool(s, tools::RES_RELOAD),
                    }),
                }
            }
        }
        (insts, ress, targets)
    };

    // Interrogation parallèle bornée (12 s max) des instances UP et résidents UP.
    let auto_followed = std::sync::atomic::AtomicUsize::new(0);
    let (instances_json, residents_json) = std::thread::scope(|scope| {
        let inst_handles: Vec<_> = instances_snap
            .iter()
            .map(|inst| {
                let st = Arc::clone(state);
                let auto_followed_ref = &auto_followed;
                scope.spawn(move || {
                    let mut agents = Value::Array(vec![]);
                    let mut runs = Value::Array(vec![]);
                    let mut templates = Value::Array(vec![]);
                    let mut error: Option<String> = None;
                    let mut stale_agents = false;
                    let mut residents_source = "list_agents";
                    if inst.state == SState::Up {
                        let (ag_res, runs_res, tpl_res, res_res) = std::thread::scope(|inner| {
                            let st1 = Arc::clone(&st);
                            let id1 = inst.id.clone();
                            let h_ag = inner.spawn(move || {
                                let list_tool = tools::name(&st1, &id1, Tool::ListAgents);
                                call_and_unwrap(
                                    &st1,
                                    &id1,
                                    list_tool,
                                    json!({"details": true}),
                                    12_000,
                                )
                            });
                            let st2 = Arc::clone(&st);
                            let id2 = inst.id.clone();
                            let h_runs = inner.spawn(move || {
                                let ctrl_tool = tools::name(&st2, &id2, Tool::Control);
                                call_and_unwrap(
                                    &st2,
                                    &id2,
                                    ctrl_tool,
                                    json!({"action": "list"}),
                                    8_000,
                                )
                            });
                            let h_tpl = if inst.supports_templates {
                                let st3 = Arc::clone(&st);
                                let id3 = inst.id.clone();
                                let ver3 = inst.version.clone();
                                Some(inner.spawn(move || {
                                    cached_list_templates(&st3, &id3, ver3.as_deref(), false)
                                }))
                            } else {
                                None
                            };
                            // 0.3.0+ : `agent_resident {action:"list"}` est la source des
                            // résidents ; 0.2.x : aucun appel (recoupement par list_agents).
                            let h_res = inst.resident_list_tool.map(|res_tool| {
                                let st4 = Arc::clone(&st);
                                let id4 = inst.id.clone();
                                inner.spawn(move || {
                                    call_and_unwrap(
                                        &st4,
                                        &id4,
                                        res_tool,
                                        json!({"action": "list"}),
                                        8_000,
                                    )
                                })
                            });
                            (
                                h_ag.join().ok(),
                                h_runs.join().ok(),
                                h_tpl.and_then(|h| h.join().ok()),
                                h_res.and_then(|h| h.join().ok()),
                            )
                        });
                        match ag_res {
                            Some(Ok((v, _))) => {
                                if let Some(arr) = v.get("agents").and_then(Value::as_array) {
                                    if let Ok(mut cache) = last_agents_cache().lock() {
                                        cache.insert(inst.id.clone(), arr.clone());
                                    }
                                    agents = Value::Array(arr.clone());
                                }
                            }
                            Some(Err(e)) => {
                                error = Some(e);
                                if let Ok(cache) = last_agents_cache().lock() {
                                    if let Some(prev) = cache.get(&inst.id) {
                                        agents = Value::Array(prev.clone());
                                        stale_agents = true;
                                    }
                                }
                            }
                            None => error = Some("échec interne list_agents".to_string()),
                        }
                        if let Some(Ok((v, _))) = runs_res {
                            if let Some(arr) = v
                                .get("runs")
                                .or_else(|| v.get("agents"))
                                .and_then(Value::as_array)
                            {
                                runs = Value::Array(arr.clone());
                            } else if v.is_array() {
                                runs = v;
                            }
                        }
                        if let Some(Ok((arr, _))) = tpl_res {
                            templates = Value::Array(arr);
                        }
                        // Une erreur d'agent_resident garde la vue list_agents (pas de trou).
                        if let Some(Ok((list, _))) = res_res {
                            if let Some(arr) = agents.as_array_mut() {
                                merge_resident_list(arr, &list);
                                residents_source = "agent_resident";
                            }
                        }
                        // Tout agent ayant un port résident actif (local ou SSH) est
                        // automatiquement suivi dans `state.servers` pour apparaître dans
                        // l'onglet Swarm de la barre latérale (ON ou OFF ensuite).
                        #[cfg(not(test))]
                        if let Some(arr) = agents.as_array() {
                            for ag in arr {
                                let Some(url) = ag
                                    .pointer("/resident/url")
                                    .and_then(Value::as_str)
                                    .filter(|u| !u.trim().is_empty())
                                else {
                                    continue;
                                };
                                let Some(name) = ag
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .filter(|n| !n.trim().is_empty())
                                else {
                                    continue;
                                };
                                if !auto_follow_allowed(&st, &inst.id, url) {
                                    continue;
                                }
                                let cls = ag
                                    .get("class")
                                    .and_then(Value::as_str)
                                    .and_then(|c| normalize_swarm_class(Some(c)));
                                let before_len = lockv(&st.servers).len();
                                let _ = auto_follow_resident_url(
                                    &st,
                                    &inst.id,
                                    url,
                                    name,
                                    None,
                                    cls.as_deref(),
                                );
                                if lockv(&st.servers).len() > before_len {
                                    auto_followed_ref
                                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                }
                            }
                        }
                        #[cfg(test)]
                        let _ = auto_followed_ref;
                        // Date de compilation + version des binaires dédiés (agents compilés).
                        enrich_agents_binaries(&st, &inst.id, inst.via_ssh, &mut agents);
                    }
                    json!({
                        "id": inst.id,
                        "label": inst.label,
                        "state": inst.state.as_str(),
                        "url": inst.url,
                        "host": inst.host,
                        "via_ssh": inst.via_ssh,
                        "version": inst.version,
                        "instance": inst.instance,
                        "workspace": inst.workspace,
                        "locked": inst.locked,
                        "paired": inst.paired,
                        "agents": agents,
                        "stale_agents": stale_agents,
                        "residents_source": residents_source,
                        // Famille d'outils retenue par le résolveur : l'UI en tire ses libellés.
                        "tools_family": if inst.tools_v030 { "0.3.0" } else { "0.2.x" },
                        "runs": runs,
                        "templates": templates,
                        "error": error,
                    })
                })
            })
            .collect();

        let res_handles: Vec<_> = residents_snap
            .iter()
            .map(|r| {
                let st = Arc::clone(state);
                scope.spawn(move || {
                    let mut status_val = Value::Null;
                    let mut error: Option<String> = None;
                    let swarm_class = if r.state == SState::Up {
                        match call_and_unwrap(&st, &r.id, tools::RES_STATUS, json!({}), 8_000) {
                            Ok((v, _)) => {
                                let cls = match extract_swarm_class(&v) {
                                    Some(c) => {
                                        set_swarm_class(&st, &r.id, Some(&c));
                                        Some(c)
                                    }
                                    None => get_swarm_class(&st, &r.id),
                                };
                                status_val = v;
                                cls
                            }
                            Err(e) => {
                                error = Some(e);
                                get_swarm_class(&st, &r.id)
                            }
                        }
                    } else {
                        get_swarm_class(&st, &r.id)
                    };
                    json!({
                        "id": r.id,
                        "label": r.label,
                        "state": r.state.as_str(),
                        "url": r.url,
                        "version": r.version,
                        "agent": r.agent,
                        "swarm_class": swarm_class,
                        "bridge_port": r.bridge_port,
                        "locked": r.locked,
                        "paired": r.paired,
                        "has_memory": r.has_memory,
                        "has_reload": r.has_reload,
                        "status": status_val,
                        "error": error,
                    })
                })
            })
            .collect();

        let mut insts: Vec<Value> = inst_handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect();
        let mut ress: Vec<Value> = res_handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect();
        let saved_classes = snapshot_swarm_classes(state);
        // Enrichit `list_agents` avec les classes persistées localement et collecte
        // toutes les classes connues pour propager vers les résidents.
        let mut classes_by_agent: HashMap<String, String> = HashMap::new();
        for (k, v) in &saved_classes {
            if let Some(ag) = k.strip_prefix("agent:") {
                classes_by_agent.insert(ag.to_string(), v.clone());
            }
        }
        for inst in &mut insts {
            if let Some(arr) = inst.get_mut("agents").and_then(Value::as_array_mut) {
                for a in arr {
                    let ag_name = a
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_ascii_lowercase);
                    if let Some(cls) = extract_swarm_class(a) {
                        if let Some(ref low) = ag_name {
                            classes_by_agent.insert(low.clone(), cls);
                        }
                    } else if let Some(ref low) = ag_name {
                        if let Some(saved) = classes_by_agent.get(low) {
                            if let Some(obj) = a.as_object_mut() {
                                obj.insert("class".into(), json!(saved));
                            }
                        }
                    }
                }
            }
        }
        if !classes_by_agent.is_empty() {
            for r in &mut ress {
                let has_cls = r.get("swarm_class").and_then(Value::as_str).is_some();
                if !has_cls {
                    if let Some(ag) = r.get("agent").and_then(Value::as_str) {
                        if let Some(cls) = classes_by_agent.get(&ag.to_ascii_lowercase()) {
                            if let Some(id) = r.get("id").and_then(Value::as_str) {
                                set_swarm_class(state, id, Some(cls));
                            }
                            if let Some(obj) = r.as_object_mut() {
                                obj.insert("swarm_class".into(), json!(cls));
                            }
                        }
                    }
                }
            }
        }
        (insts, ress)
    });

    // Annonces LiteMCP Swarm non suivies (lecture seule, Audit S4).
    let ann_all = manage::litemcp_announcements(state);
    let announcements: Vec<Value> = ann_all["announcements"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|a| a.get("swarm_kind").and_then(Value::as_str).is_some())
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    let engines = engines::snapshot(&[
        ("antigravity", || {
            crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta())
        }),
        ("autoclaw", || {
            crate::swarm::harnesses::attach_update_info(
                "autoclaw",
                crate::swarm::autoclaw::probe_meta(),
            )
        }),
        ("hermes", crate::swarm::harnesses::probe_hermes_meta),
        ("claude", crate::swarm::harnesses::probe_claude_meta),
        ("opencode", crate::swarm::harnesses::probe_opencode_meta),
        ("grokbot", crate::swarm::harnesses::probe_grokbot_meta),
    ]);

    json!({
        "ok": true,
        "auto_followed": auto_followed.load(std::sync::atomic::Ordering::Relaxed),
        "instances": instances_json,
        "residents": residents_json,
        "announcements": announcements,
        "jobs": jobs::list_jobs(state),
        "mcp_targets": mcp_targets,
        "antigravity": engines["antigravity"],
        "autoclaw": engines["autoclaw"],
        "hermes": engines["hermes"],
        "claude": engines["claude"],
        "opencode": engines["opencode"],
        "grokbot": engines["grokbot"],
    })
}
