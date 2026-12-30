use super::*;

#[test]
fn rebuild_commande_et_garde_du_nom() {
    assert!(agent_name_safe("sniperbot_analyst"));
    assert!(agent_name_safe("trade-4"));
    for bad in ["", "-x", "a b", "a;rm", "../x", "a/b", "$(id)"] {
        assert!(!agent_name_safe(bad), "{bad:?} doit être refusé");
    }
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        workspace_from_args(&s(&["serve", "-w", "/ws"])).as_deref(),
        Some("/ws")
    );
    assert_eq!(
        workspace_from_args(&s(&["--workspace=/a b", "serve"])).as_deref(),
        Some("/a b")
    );
    assert_eq!(workspace_from_args(&s(&["serve", "-p", "23081"])), None);
    assert_eq!(
        build_args(Some("/ws"), "bob"),
        s(&["--workspace", "/ws", "build", "bob"])
    );
    assert_eq!(build_args(Some("  "), "bob"), s(&["build", "bob"]));
    assert_eq!(build_args(None, "bob"), s(&["build", "bob"]));
    assert_eq!(
        workspace_from_executable(Some("/home/u/.swarm/bin/sniperbot_analyst")).as_deref(),
        Some("/home/u/.swarm")
    );
    assert_eq!(
        workspace_from_executable(Some("C:\\Users\\u\\ws\\bin\\bob.exe")).as_deref(),
        Some("C:\\Users\\u\\ws")
    );
    assert_eq!(workspace_from_executable(Some("/usr/local/bob")), None);
    assert_eq!(
        build_log_path(Some("/home/u/.swarm"), "bob", false),
        "/home/u/.swarm/logs/build-bob.log"
    );
    assert_eq!(build_log_path(None, "bob", false), "/tmp/mcc-build-bob.log");
    assert!(UNIX_REBUILD_SCRIPT.contains("$HOME/.cargo/bin"));
}

#[test]
fn suivi_automatique_refuse_un_hote_tiers() {
    let st = test_state();
    lockv(&st.allowed_hosts).push("192.168.1.10".into());
    for ok in ["http://127.0.0.1:9000/mcp", "http://192.168.1.10:9000/mcp"] {
        assert!(auto_follow_allowed(&st, "inconnue", ok), "{ok}");
    }
    for bad in ["http://203.0.113.5:80/mcp", "http://evil.example/mcp", "x"] {
        assert!(!auto_follow_allowed(&st, "inconnue", bad), "{bad}");
    }
}

#[test]
fn binaires_enrichis_seulement_pour_les_agents_compiles() {
    let st = test_state();
    let mut agents = json!([
        {"name": "a", "executable": "/chemin/inexistant/a"},
        {"name": "b"}
    ]);
    enrich_agents_binaries(&st, "inst-x", false, &mut agents);
    // Binaire absent : aucune donnée inventée.
    assert!(agents[0].get("binary_built_at").is_none());
    assert!(agents[1].get("binary_built_at").is_none());
    let exe = std::env::current_exe().unwrap();
    let mut agents = json!([{"name": "c", "executable": exe.display().to_string()}]);
    enrich_agents_binaries(&st, "inst-y", false, &mut agents);
    assert!(agents[0]["binary_built_at"].as_u64().unwrap_or(0) > 0);
}
use crate::types::{Origin, Settings, ToolInfo};
use std::collections::VecDeque;

fn test_state() -> Arc<AppState> {
    Arc::new(AppState {
        servers: Mutex::new(Vec::new()),
        log: Mutex::new(VecDeque::new()),
        settings: Mutex::new(Settings::default()),
        children: Mutex::new(HashMap::new()),
        config_path: String::new(),
        peers: Mutex::new(HashMap::new()),
        allowed_origins: Mutex::new(Vec::new()),
        allowed_hosts: Mutex::new(Vec::new()),
        spawn_fails: Mutex::new(HashMap::new()),
        runtime: Mutex::new(crate::runtime::RuntimeLog::new()),
        spawning: Mutex::new(HashSet::new()),
        update_latest: Mutex::new(None),
        lan_ok: Mutex::new(None),
    })
}

fn mk_server(id: &str, label: &str, transport: Transport) -> Server {
    Server {
        id: id.into(),
        label: label.into(),
        transport,
        origin: Origin::Manual,
        enabled: true,
        state: SState::Up,
        pid: None,
        bound_host: None,
        server_name: None,
        version: Some("0.2.0".into()),
        protocol: Some("2026-07-28".into()),
        sse: false,
        sse_endpoint: false,
        ws: false,
        lang: None,
        framework: Some("litemcp".into()),
        in_container: false,
        container_name: None,
        via_ssh: false,
        tools: Vec::new(),
        latency_ms: None,
        last_seen_ts: None,
        last_error: None,
        start_cmd: None,
        auto_restart: false,
        favorite: false,
        tools_disabled: Vec::new(),
    }
}

#[test]
fn normalize_class_valide_les_douze_slugs_et_rejette_le_reste() {
    let valid = [
        "coordinator",
        "coder",
        "explorer",
        "verifier",
        "monitor",
        "trading",
        "browser",
        "discord",
        "google",
        "whatsapp",
        "x",
        "custom",
    ];
    for slug in valid {
        assert_eq!(normalize_swarm_class(Some(slug)).as_deref(), Some(slug));
        assert_eq!(
            normalize_swarm_class(Some(&format!(" {} ", slug.to_uppercase()))).as_deref(),
            Some(slug)
        );
    }
    assert_eq!(normalize_swarm_class(Some("logo")), None);
    assert_eq!(normalize_swarm_class(Some("../etc")), None);
    assert_eq!(normalize_swarm_class(Some("")), None);
    assert_eq!(normalize_swarm_class(None), None);
}

#[test]
fn parse_http_url_parts_et_server_url_str() {
    assert_eq!(
        parse_http_url_parts_tls("http://127.0.0.1:23080/mcp"),
        Some((None, 23080, "/mcp".into(), false))
    );
    assert_eq!(
        parse_http_url_parts_tls("https://192.168.1.50:23085/custom"),
        Some((Some("192.168.1.50".into()), 23085, "/custom".into(), true))
    );
    assert_eq!(parse_http_url_parts_tls("http://127.0.0.1:bad/mcp"), None);
    assert_eq!(parse_http_url_parts_tls("ftp://127.0.0.1:80/mcp"), None);

    let url = server_url_str(
        &Transport::Http {
            host: Some("192.168.1.10".into()),
            port: 23081,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
        None,
    );
    assert_eq!(url.as_deref(), Some("http://192.168.1.10:23081/mcp"));
    assert_eq!(
        server_url_str(
            &Transport::Stdio {
                program: "node".into(),
                args: vec![],
                env: Vec::new(),
                workdir: None,
            },
            None,
        ),
        None
    );
}

#[test]
fn schema_outil_et_resolution_classe_agent() {
    let state = test_state();
    let mut inst = mk_server(
        "inst-1",
        "Swarm Control",
        Transport::Http {
            host: None,
            port: 23080,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    inst.server_name = Some("swarm-control-1".into());
    inst.tools.push(ToolInfo {
        name: "create_agent".into(),
        desc: String::new(),
        input_schema: Some(json!({"type": "object", "properties": {"class": {"type": "string"}}})),
    });

    let mut res = mk_server(
        "res-1",
        "Trader",
        Transport::Http {
            host: None,
            port: 23081,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    res.server_name = Some("swarm-trader".into());

    *lockv(&state.servers) = vec![inst, res.clone()];
    assert!(server_tool_accepts_prop(
        &state,
        "inst-1",
        "create_agent",
        "class"
    ));
    assert!(!server_tool_accepts_prop(
        &state,
        "inst-1",
        "create_agent",
        "inexistant"
    ));

    set_agent_class_by_name(&state, "Trader", Some("trading"));
    let snap = snapshot_swarm_classes(&state);
    assert_eq!(resolve_server_swarm_class(&res, &snap), Some("trading"));

    set_swarm_class(&state, "res-1", Some("verifier"));
    let snap2 = snapshot_swarm_classes(&state);
    assert_eq!(resolve_server_swarm_class(&res, &snap2), Some("verifier"));

    assert_eq!(
        tools::name(&state, "inst-1", Tool::Control),
        tools::AGENT_CONTROL
    );
    let mut inst2 = mk_server(
        "inst-merged",
        "Swarm Control 0.3.0",
        Transport::Http {
            host: None,
            port: 23082,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    for t in [
        tools::CREATE_AGENT,
        tools::DELETE_AGENT,
        tools::LIST_AGENTS,
        tools::RUN_AGENT,
        tools::AGENT_RESIDENT,
        tools::AGENT_CONFIG,
        tools::RUN_CONTROL,
    ] {
        inst2.tools.push(ToolInfo {
            name: t.into(),
            desc: String::new(),
            input_schema: None,
        });
    }
    lockv(&state.servers).push(inst2);
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::Control),
        tools::RUN_CONTROL
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::ResidentStart),
        tools::AGENT_RESIDENT
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::ResidentStop),
        tools::AGENT_RESIDENT
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::ConfigGet),
        tools::AGENT_CONFIG
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::ConfigSet),
        tools::AGENT_CONFIG
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::Templates),
        tools::LIST_AGENTS
    );
    assert_eq!(
        tools::name(&state, "inst-merged", Tool::RunParallel),
        tools::RUN_AGENT
    );
}

#[test]
fn overview_mcp_targets_hybride_et_cache_templates() {
    let state = test_state();
    let mut inst = mk_server(
        "inst-c",
        "Swarm Control",
        Transport::Http {
            host: None,
            port: 23080,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    inst.server_name = Some("swarm-control-1".into());
    inst.state = SState::Down;

    let stdio_srv = mk_server(
        "pg-stdio",
        "PostgreSQL",
        Transport::Stdio {
            program: "npx".into(),
            args: vec!["pg".into()],
            env: Vec::new(),
            workdir: None,
        },
    );
    let http_srv = mk_server(
        "gh-http",
        "GitHub",
        Transport::Http {
            host: Some("127.0.0.1".into()),
            port: 9999,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    let tls_srv = mk_server(
        "obs-tls",
        "Obsidian",
        Transport::Http {
            host: Some("127.0.0.1".into()),
            port: 27124,
            path: "/mcp".into(),
            tls: true,
            headers: vec![("Authorization".into(), "Bearer tok".into())],
        },
    );
    *lockv(&state.servers) = vec![inst, stdio_srv, http_srv, tls_srv];

    if let Ok(mut cache) = templates_cache().lock() {
        cache.insert(
            "inst-c".into(),
            (
                Instant::now(),
                Some("0.2.0".into()),
                vec![json!({"name": "trading"})],
            ),
        );
    }
    let (cached, elapsed) = cached_list_templates(&state, "inst-c", Some("0.2.0"), false).unwrap();
    assert_eq!(elapsed, 0);
    assert_eq!(cached.len(), 1);
    assert_eq!(cached[0]["name"], "trading");
    invalidate_templates_cache("inst-c");

    let ov = build_overview(&state);
    let targets = ov["mcp_targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3, "instance Swarm exclue des mcp_targets");
    let pg = targets.iter().find(|t| t["id"] == "pg-stdio").unwrap();
    assert_eq!(pg["transport"], "stdio");
    assert_eq!(pg["hybrid_path"], "/mcp/s/pg-stdio");
    let gh = targets.iter().find(|t| t["id"] == "gh-http").unwrap();
    assert_eq!(gh["transport"], "http");
    assert_eq!(gh["url"], "http://127.0.0.1:9999/mcp");
    assert!(gh["hybrid_path"].is_null());
    let obs = targets.iter().find(|t| t["id"] == "obs-tls").unwrap();
    assert_eq!(obs["transport"], "http");
    assert_eq!(obs["hybrid_path"], "/mcp/s/obs-tls");
}

#[test]
fn actions_swarm_validation_entrees_et_inconnues() {
    let state = test_state();
    assert!(handle_swarm_action(&state, "swarm_inconnue", &json!({})).is_none());

    for (action, payload) in [
        ("swarm_create_agent", json!({"instance_id": "x"})),
        (
            "swarm_agent_control",
            json!({"instance_id": "x", "op": "bogus"}),
        ),
        ("swarm_bridge_action", json!({"port": 23080, "op": "bogus"})),
        (
            "swarm_run_agent",
            json!({"instance_id": "x", "runner": "claude"}),
        ),
        ("swarm_run_parallel", json!({"instance_id": "x"})),
        (
            "swarm_update_config",
            json!({"instance_id": "x", "name": "alice", "file": "prompt.md"}),
        ),
        (
            "swarm_update_config",
            json!({"instance_id": "x", "name": "alice", "content": "bonjour"}),
        ),
        ("swarm_resident_memory_store", json!({"server_id": "x"})),
    ] {
        let res = handle_swarm_action(&state, action, &payload).expect("action gérée");
        assert_eq!(res["ok"], false, "{action} doit rejeter l'entrée invalide");
    }
}

#[test]
fn sanitize_parallel_tasks_filtre_cles_et_gere_v02_vs_v03() {
    let raw = [json!({
        "runner": "hermes",
        "prompt": "  analyse BTC  ",
        "agentName": "trader",
        "model": "glm-5.3",
        "taskId": "t-1",
        "archetype": "trading",
        "verify": true,
        "unknownExtra": 123
    })];

    // Mode 0.2.x (run_agents_parallel) : archetype et verify filtrés
    let cleaned_legacy = sanitize_parallel_tasks(&raw, false).expect("tâche 0.2.x valide");
    assert_eq!(cleaned_legacy.len(), 1);
    assert_eq!(cleaned_legacy[0]["runner"], "hermes");
    assert_eq!(cleaned_legacy[0]["prompt"], "analyse BTC");
    assert_eq!(cleaned_legacy[0]["agentName"], "trader");
    assert_eq!(cleaned_legacy[0]["model"], "glm-5.3");
    assert_eq!(cleaned_legacy[0]["taskId"], "t-1");
    assert!(cleaned_legacy[0].get("archetype").is_none());
    assert!(cleaned_legacy[0].get("verify").is_none());
    assert!(cleaned_legacy[0].get("unknownExtra").is_none());

    // Mode 0.3.0 (run_agent {tasks}) : archetype et verify conservés
    let cleaned_v030 = sanitize_parallel_tasks(&raw, true).expect("tâche 0.3.0 valide");
    assert_eq!(cleaned_v030[0]["archetype"], "trading");
    assert_eq!(cleaned_v030[0]["verify"], true);
    assert!(cleaned_v030[0].get("unknownExtra").is_none());

    assert!(
        sanitize_parallel_tasks(&[json!({"runner": "claude", "prompt": "   "})], true).is_err()
    );
    assert!(sanitize_parallel_tasks(&[json!({"prompt": "ok"})], true).is_err());
}

#[test]
fn agent_resident_list_fait_foi_en_0_3_0_et_repli_list_agents() {
    // Agents de list_agents {details:true} (alice déclarée résidente à tort,
    // bob non résident, carol homonyme sur un autre runner).
    let mut agents = vec![
        json!({"name": "alice", "runner": "claude", "resident": {"instance": "old", "url": "http://x"}}),
        json!({"name": "bob", "runner": "hermes", "class": ""}),
        json!({"name": "carol", "runner": "antigravity"}),
    ];
    let list = json!({
        "count": 2,
        "residents": [
            {"name": "bob", "runner": "hermes", "class": "trading",
             "instance": "swarm-control-1", "url": "http://127.0.0.1:23081/mcp"},
            {"name": "carol", "runner": "claude", "class": "coder",
             "instance": "swarm-control-1", "url": "http://127.0.0.1:23082/mcp"}
        ]
    });
    merge_resident_list(&mut agents, &list);
    assert!(
        agents[0].get("resident").is_none(),
        "alice absente de la liste"
    );
    assert_eq!(agents[1]["resident"]["instance"], "swarm-control-1");
    assert_eq!(agents[1]["resident"]["url"], "http://127.0.0.1:23081/mcp");
    assert_eq!(agents[1]["class"], "trading", "classe comblée si vide");
    assert!(
        agents[2].get("resident").is_none(),
        "même nom, autre runner : pas résident"
    );

    // Réponse sans `residents` (forme inattendue) : la vue list_agents reste intacte.
    let mut intact = vec![json!({"name": "alice", "runner": "claude", "resident": {"url": "u"}})];
    merge_resident_list(&mut intact, &json!({"error": "x"}));
    assert_eq!(intact[0]["resident"]["url"], "u");

    // 0.2.x : aucune instance sans agent_resident ne déclenche l'appel.
    let mut legacy = mk_server(
        "inst-legacy",
        "Swarm 0.2.1",
        Transport::Http {
            host: None,
            port: 23090,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    for t in [tools::LIST_AGENTS, tools::AGENT_START, tools::AGENT_STOP] {
        legacy.tools.push(ToolInfo {
            name: t.into(),
            desc: String::new(),
            input_schema: None,
        });
    }
    assert_eq!(tools::resident_list_tool(&legacy), None);
}

#[test]
fn runner_generique_regle_de_nom_0_4_0() {
    // Natifs, 7 intégrés de swarm-control 0.4.0 et nom de workspace.
    for ok in [
        "claude",
        "hermes",
        "antigravity",
        "opencode",
        "kilo",
        "gemini",
        "qwen",
        "cline",
        "openclaw",
        "grokbot",
        "faux",
        "mon_cli-2",
        "0x",
    ] {
        assert!(validate_runner_name(ok).is_ok(), "{ok} doit être accepté");
    }
    for ko in [
        "",
        "Claude",
        "GEMINI",
        "a/b",
        "..",
        "../faux",
        "a..b",
        "faux.json",
        "-faux",
        "_faux",
        "a b",
        "a\\b",
        "é",
    ] {
        assert!(validate_runner_name(ko).is_err(), "{ko:?} doit être refusé");
    }
}

#[test]
fn runner_generique_valide_avant_tout_appel_et_lot_mixte() {
    let state = test_state();
    // run_agent : refus côté serveur avant tout appel réseau.
    for bad in ["Gemini", "a/b", "..", "../faux"] {
        let res = handle_swarm_action(
            &state,
            "swarm_run_agent",
            &json!({"instance_id": "x", "runner": bad, "prompt": "salut"}),
        )
        .expect("action gérée");
        assert_eq!(res["ok"], false);
        assert!(
            res["error"]
                .as_str()
                .unwrap_or("")
                .contains("runner invalide"),
            "{bad}: {res}"
        );
    }
    // Lot `tasks` : natif + générique acceptés ensemble ; un nom invalide nomme sa tâche.
    let mixte = sanitize_parallel_tasks(
        &[
            json!({"runner": "claude", "prompt": "a"}),
            json!({"runner": "gemini", "prompt": "b", "agentName": "veille"}),
            json!({"runner": "faux", "prompt": "c"}),
        ],
        true,
    )
    .expect("lot mixte valide");
    assert_eq!(mixte[1]["runner"], "gemini");
    assert_eq!(mixte[1]["agentName"], "veille");
    assert_eq!(mixte[2]["runner"], "faux");
    let err = sanitize_parallel_tasks(
        &[
            json!({"runner": "claude", "prompt": "a"}),
            json!({"runner": "Faux/x", "prompt": "b"}),
        ],
        true,
    )
    .unwrap_err();
    assert!(err.starts_with("tâche #2: runner invalide"), "{err}");

    // create_agent : un runner générique est refusé avec un message clair,
    // les natifs passent la garde (puis échouent ici faute d'instance réelle).
    let res = handle_swarm_action(
        &state,
        "swarm_create_agent",
        &json!({"instance_id": "x", "name": "veille", "prompt": "p", "runner": "gemini"}),
    )
    .expect("action gérée");
    assert_eq!(res["ok"], false);
    let msg = res["error"].as_str().unwrap_or("");
    assert!(
        msg.contains("runners natifs") && msg.contains("run_agent"),
        "{msg}"
    );
    let res = handle_swarm_action(
        &state,
        "swarm_create_agent",
        &json!({"instance_id": "x", "name": "veille", "prompt": "p", "runner": "hermes"}),
    )
    .expect("action gérée");
    assert!(!res["error"]
        .as_str()
        .unwrap_or("")
        .contains("runners natifs"));
    let res = handle_swarm_action(
        &state,
        "swarm_create_agent",
        &json!({"instance_id": "x", "name": "compte9", "prompt": "p", "runner": "autoclaw"}),
    )
    .expect("action gérée");
    assert!(!res["error"]
        .as_str()
        .unwrap_or("")
        .contains("runners natifs"));
}

#[test]
fn swarm_autoclaw_meta_et_garde_outil() {
    let state = test_state();
    let ov = build_overview(&state);
    assert_eq!(ov["autoclaw"]["installed"], true);
    assert!(ov["autoclaw"]["profiles"]
        .as_array()
        .is_some_and(|a| a.len() == 2));
    assert!(ov["autoclaw"]["models"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));

    let meta = handle_swarm_action(&state, "swarm_autoclaw", &json!({"op": "meta"}))
        .expect("action swarm_autoclaw gérée");
    assert_eq!(meta["ok"], true);
    assert_eq!(meta["data"]["count"], 2);

    let missing = handle_swarm_action(&state, "swarm_autoclaw", &json!({"op": "list"}))
        .expect("action swarm_autoclaw gérée");
    assert_eq!(missing["ok"], false);
    assert!(missing["error"]
        .as_str()
        .unwrap_or("")
        .contains("instance_id"));

    assert!(crate::auth::ADMIN_ACTIONS.contains(&"swarm_autoclaw"));
    assert!(crate::auth::ADMIN_ACTIONS.contains(&"swarm_harness_action"));

    assert_eq!(ov["hermes"]["installed"], true);
    assert!(ov["hermes"]["profiles"]
        .as_array()
        .is_some_and(|a| a.len() == 2));
    assert_eq!(ov["claude"]["installed"], true);
    assert_eq!(ov["claude"]["auth_mode"], "both");

    let chk = handle_swarm_action(
        &state,
        "swarm_harness_action",
        &json!({"op": "check_update", "harness": "all"}),
    )
    .expect("action swarm_harness_action gérée");
    assert_eq!(chk["ok"], true);
    assert_eq!(chk["results"]["claude"]["update_available"], true);
    assert_eq!(chk["results"]["hermes"]["update_available"], true);

    let upd = handle_swarm_action(
        &state,
        "swarm_harness_action",
        &json!({"op": "update", "harness": "claude"}),
    )
    .expect("action swarm_harness_action gérée");
    assert_eq!(upd["ok"], true);
    assert_eq!(upd["data"]["updated"], true);

    let remote = handle_swarm_action(
        &state,
        "swarm_harness_action",
        &json!({"op": "refresh", "harness": "all", "host": "192.168.40.9"}),
    )
    .expect("action swarm_harness_action distante gérée");
    assert_eq!(remote["ok"], true);
    assert_eq!(remote["host"], "192.168.40.9");
    assert_eq!(remote["hermes"]["installed"], true);
}

#[test]
fn alignement_swarm_control_v072_op_invalide_et_catalogue() {
    let state = test_state();
    let bad = handle_swarm_action(&state, "swarm_autoclaw", &json!({"op": "nuke"}))
        .expect("action swarm_autoclaw gérée");
    assert_eq!(bad["ok"], false);
    assert!(bad["error"].as_str().unwrap_or("").contains("invalide"));

    let item = crate::manage::find_store_item("swarm-control")
        .expect("swarm-control présent dans la boutique");
    assert_eq!(item.version, "0.7.19");
    assert!(item.desc.contains("AutoClaw"));
}

type RecordedRpcCalls = std::sync::Arc<std::sync::Mutex<Vec<(String, Value)>>>;

/// Lance un serveur MCP HTTP minimal sur `127.0.0.1:0` enregistrant chaque `tools/call`
/// `(nom_outil, arguments)` pour tester les contrats RPC sans processus externe.
fn spawn_mock_swarm_mcp(
    expected_calls: usize,
) -> (u16, RecordedRpcCalls, std::thread::JoinHandle<()>) {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock MCP");
    listener
        .set_nonblocking(true)
        .expect("mode non bloquant mock MCP");
    let port = listener.local_addr().expect("local_addr mock MCP").port();
    let calls: RecordedRpcCalls = Arc::new(Mutex::new(Vec::new()));
    let calls_srv = Arc::clone(&calls);

    let handle = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut handled_calls = 0usize;
        while handled_calls < expected_calls && Instant::now() < deadline {
            let mut stream = match listener.accept() {
                Ok((s, _)) => s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(_) => break,
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let head = String::from_utf8_lossy(&raw[..pos]);
                        for line in head.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    if raw.len() >= end + content_len {
                        break;
                    }
                }
            }
            let body_bytes = header_end.map(|e| &raw[e..]).unwrap_or(&[]);
            let req_json: Value = serde_json::from_slice(body_bytes).unwrap_or(Value::Null);
            let id = req_json.get("id").cloned().unwrap_or(json!(1));
            let method = req_json.get("method").and_then(Value::as_str).unwrap_or("");

            let (status, extra_hdr, resp_body) = if method == "initialize" {
                (
                    "200 OK",
                    "Mcp-Session-Id: mock-session\r\n",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": "2025-03-26",
                            "capabilities": { "tools": {} },
                            "serverInfo": { "name": "swarm-control", "version": "0.7.2" }
                        }
                    })
                    .to_string(),
                )
            } else if method == "notifications/initialized" {
                ("202 Accepted", "", String::new())
            } else if method == "tools/call" {
                handled_calls += 1;
                let name = req_json
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let args = req_json
                    .pointer("/params/arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                calls_srv.lock().unwrap().push((name, args));
                (
                    "200 OK",
                    "",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": "{\"ok\":true}" }]
                        }
                    })
                    .to_string(),
                )
            } else {
                (
                    "200 OK",
                    "",
                    json!({ "jsonrpc": "2.0", "id": id, "result": {} }).to_string(),
                )
            };

            let http = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
            let _ = stream.write_all(http.as_bytes());
            let _ = stream.flush();
        }
    });
    (port, calls, handle)
}

fn register_mock_swarm_instance(state: &AppState, id: &str, port: u16) {
    let mut inst = mk_server(
        id,
        "Swarm Control 0.7.2",
        Transport::Http {
            host: Some("127.0.0.1".into()),
            port,
            path: "/mcp".into(),
            tls: false,
            headers: Vec::new(),
        },
    );
    inst.version = Some("0.7.2".into());
    for t in [
        tools::CREATE_AGENT,
        tools::DELETE_AGENT,
        tools::LIST_AGENTS,
        tools::RUN_AGENT,
        tools::AGENT_RESIDENT,
        tools::AGENT_CONFIG,
        tools::RUN_CONTROL,
        tools::AUTOCLAW_PROFILE,
    ] {
        inst.tools.push(ToolInfo {
            name: t.into(),
            desc: String::new(),
            input_schema: None,
        });
    }
    lockv(&state.servers).push(inst);
}

#[test]
fn anti_regression_swarm_create_agent_propage_config_aux_appels_post_creation() {
    let state = test_state();
    // 1) AutoClaw : create_agent + skill.md + autoclawMode = 3 appels
    // 2) Antigravity + résident différé : create_agent + agy_env + resident start = 3 appels
    let (port, calls, handle) = spawn_mock_swarm_mcp(6);
    register_mock_swarm_instance(&state, "inst-mock-create", port);

    let r1 = handle_swarm_action(
        &state,
        "swarm_create_agent",
        &json!({
            "instance_id": "inst-mock-create",
            "name": "bot-ac",
            "prompt": "Tu es un agent AutoClaw.",
            "runner": "autoclaw",
            "config": "/srv/swarm-ws",
            "skill": "# Skill test",
            "autoclawMode": "headless",
        }),
    )
    .expect("swarm_create_agent gérée");
    assert_eq!(r1["ok"], true, "{r1}");

    let r2 = handle_swarm_action(
        &state,
        "swarm_create_agent",
        &json!({
            "instance_id": "inst-mock-create",
            "name": "bot-agy",
            "prompt": "Tu es un agent Antigravity.",
            "runner": "antigravity",
            "config": "/srv/swarm-ws",
            "agyEffort": "high",
            "resident": true,
        }),
    )
    .expect("swarm_create_agent gérée");
    assert_eq!(r2["ok"], true, "{r2}");

    handle.join().expect("serveur mock terminé");
    let recorded = calls.lock().unwrap();
    assert_eq!(recorded.len(), 6, "appels enregistrés: {recorded:?}");
    for (tool, args) in recorded.iter() {
        assert_eq!(
            args.get("config").and_then(Value::as_str),
            Some("/srv/swarm-ws"),
            "config non propagée sur {tool}: {args}"
        );
    }
    assert_eq!(recorded[0].0, tools::CREATE_AGENT);
    assert_eq!(recorded[1].0, tools::AGENT_CONFIG);
    assert_eq!(recorded[1].1["file"], "skill.md");
    assert_eq!(recorded[2].0, tools::AGENT_CONFIG);
    assert_eq!(recorded[2].1["mode"], "headless");
    assert_eq!(recorded[3].0, tools::CREATE_AGENT);
    assert_eq!(recorded[4].0, tools::AGENT_CONFIG);
    assert_eq!(recorded[4].1["env"]["AGY_EFFORT"], "high");
    assert_eq!(recorded[5].0, tools::AGENT_RESIDENT);
    assert_eq!(recorded[5].1["action"], "start");
}

#[test]
fn anti_regression_swarm_autoclaw_toutes_ops_config_et_force_false() {
    let state = test_state();
    let ops = [
        "list", "inspect", "launch", "stop", "adopt", "purge", "models", "doctor",
    ];
    let (port, calls, handle) = spawn_mock_swarm_mcp(ops.len());
    register_mock_swarm_instance(&state, "inst-mock-ac", port);

    // Opérations invalides refusées avant tout appel RPC.
    for bad in ["nuke", "delete", "restart"] {
        let res = handle_swarm_action(
            &state,
            "swarm_autoclaw",
            &json!({"instance_id": "inst-mock-ac", "op": bad}),
        )
        .expect("swarm_autoclaw gérée");
        assert_eq!(res["ok"], false, "{bad}: {res}");
    }
    assert!(calls.lock().unwrap().is_empty());

    for op in ops {
        let res = handle_swarm_action(
            &state,
            "swarm_autoclaw",
            &json!({
                "instance_id": "inst-mock-ac",
                "op": op,
                "profile": "compte1",
                "config": "/srv/swarm-ws",
                "force": false,
            }),
        )
        .expect("swarm_autoclaw gérée");
        assert_eq!(res["ok"], true, "op={op}: {res}");
    }

    handle.join().expect("serveur mock terminé");
    let recorded = calls.lock().unwrap();
    assert_eq!(recorded.len(), ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let (tool, args) = &recorded[idx];
        assert_eq!(tool, tools::AUTOCLAW_PROFILE);
        assert_eq!(args["action"], *op);
        assert_eq!(args["profile"], "compte1");
        assert_eq!(args["config"], "/srv/swarm-ws");
        assert_eq!(
            args.get("force").and_then(Value::as_bool),
            Some(false),
            "force=false doit être préservé sur op={op}: {args}"
        );
    }
}

#[test]
fn parse_agy_usage_et_auth_mode_fonctionnent() {
    let raw = "Gemini Models\tWeekly Limit Remaining\t30%\t2026-12-12T21:52:58Z\n\
                   Claude and GPT models\tFive Hour Limit Remaining\tdisabled\t\n\
                   bruit ignore\n";
    let rows = parse_agy_usage(raw);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["group"], "Gemini Models");
    assert_eq!(rows[0]["remaining"], "30%");
    assert_eq!(rows[0]["reset_at"], "2026-12-12T21:52:58Z");
    assert_eq!(rows[1]["remaining"], "disabled");
    assert!(rows[1]["reset_at"].is_null());

    assert_eq!(compute_agy_auth_mode(true, true, false), "both");
    assert_eq!(compute_agy_auth_mode(true, false, true), "both");
    assert_eq!(compute_agy_auth_mode(false, false, true), "adc");
    assert_eq!(compute_agy_auth_mode(false, true, false), "api_key");
    assert_eq!(compute_agy_auth_mode(true, false, false), "google_account");
    assert_eq!(compute_agy_auth_mode(false, false, false), "unconfigured");
}

#[test]
fn swarm_harness_action_supporte_agy_login_logout_et_credentials() {
    let state = test_state();
    let login = handle_swarm_action(
        &state,
        "swarm_harness_action",
        &json!({"op": "agy_login", "harness": "antigravity", "account": "work"}),
    )
    .expect("agy_login");
    assert_eq!(login["ok"], true);
    assert_eq!(login["launched"], true);

    let creds = handle_swarm_action(
            &state,
            "swarm_harness_action",
            &json!({"op": "agy_set_credentials", "harness": "antigravity", "api_key": "k", "account": "work"}),
        )
        .expect("agy_set_credentials");
    assert_eq!(creds["ok"], true);
    let keys = creds["updated_keys"].as_array().unwrap();
    assert!(keys.iter().any(|v| v == "GEMINI_API_KEY"));
    assert!(keys.iter().any(|v| v == "AGY_ACCOUNT"));
    assert!(!creds.to_string().contains("\"k\""));

    let logout = handle_swarm_action(
        &state,
        "swarm_harness_action",
        &json!({"op": "agy_logout", "harness": "antigravity"}),
    )
    .expect("agy_logout");
    assert_eq!(logout["ok"], true);
    assert!(logout["antigravity"].is_object());
}
