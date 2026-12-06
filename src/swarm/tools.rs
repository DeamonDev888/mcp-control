//! Résolution centralisée des noms d'outils MCP exposés par **Swarm-control**
//! (famille `0.3.0` à 7 outils et famille historique `0.2.x` à 10/11 outils),
//! ainsi que des outils d'agents résidents.
//!
//! Aucun autre module de `src/swarm` ne doit contenir de nom d'outil MCP en dur :
//! tout passe par [`name`], [`resolve_for_server`], [`supports_templates`] ou les
//! constantes publiques ci-dessous.

use crate::types::{lockv, AppState, Server};
use serde_json::Value;
use std::sync::Arc;

// --- Outils d'instance communs (0.2.x et 0.3.0) ---
pub const CREATE_AGENT: &str = "create_agent";
pub const DELETE_AGENT: &str = "delete_agent";
pub const LIST_AGENTS: &str = "list_agents";
pub const RUN_AGENT: &str = "run_agent";

// --- Outils d'instance 0.3.0 (7 outils au total avec les 4 communs) ---
pub const AGENT_RESIDENT: &str = "agent_resident";
pub const AGENT_CONFIG: &str = "agent_config";
pub const RUN_CONTROL: &str = "run_control";
/// Outil du harnais AutoClaw (swarm-control ≥ 0.7.0) : profils, fenêtres, modèles.
pub const AUTOCLAW_PROFILE: &str = "autoclaw_profile";

// --- Outils d'instance historiques 0.2.x ---
pub const AGENT_START: &str = "agent_start";
pub const AGENT_STOP: &str = "agent_stop";
pub const AGENT_CONTROL: &str = "agent_control";
pub const GET_AGENT_CONFIGS: &str = "get_agent_configs";
pub const UPDATE_AGENT_CONFIG: &str = "update_agent_config";
pub const RUN_AGENTS_PARALLEL: &str = "run_agents_parallel";
pub const LIST_TEMPLATES: &str = "list_templates";

// --- Outils d'un agent résident (inchangés) ---
pub const RES_ASK: &str = "ask";
pub const RES_STATUS: &str = "status";
pub const RES_STOP: &str = "stop";
pub const RES_HISTORY: &str = "history";
pub const RES_LOGS: &str = "logs";
pub const RES_CONFIG: &str = "config";
pub const RES_SESSION: &str = "session";
pub const RES_RELOAD: &str = "reload";
pub const RES_MEMORY_SEARCH: &str = "memory_search";
pub const RES_MEMORY_STORE: &str = "memory_store";
pub const RES_MEMORY_FORGET: &str = "memory_forget";

/// Outil logique d'une instance Swarm-control appelé par MCP Control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    CreateAgent,
    DeleteAgent,
    ListAgents,
    Templates,
    RunAgent,
    RunParallel,
    Control,
    ResidentStart,
    ResidentStop,
    ConfigGet,
    ConfigSet,
    AutoclawProfile,
}

/// Indique si le serveur annonce l'outil `tool_name` dans `tools/list`.
pub fn has_tool(s: &Server, tool_name: &str) -> bool {
    s.tools.iter().any(|t| t.name == tool_name)
}

fn has_any_legacy_only_tool(s: &Server) -> bool {
    [
        AGENT_START,
        AGENT_STOP,
        AGENT_CONTROL,
        GET_AGENT_CONFIGS,
        UPDATE_AGENT_CONFIG,
        RUN_AGENTS_PARALLEL,
        LIST_TEMPLATES,
    ]
    .iter()
    .any(|name| has_tool(s, name))
}

fn list_agents_accepts_templates(s: &Server) -> bool {
    s.tools
        .iter()
        .find(|t| t.name == LIST_AGENTS)
        .and_then(|t| t.input_schema.as_ref())
        .and_then(|sc| sc.get("properties"))
        .and_then(Value::as_object)
        .is_some_and(|props| props.contains_key("templates"))
}

/// Détermine si une instance annonce la surface 7 outils de `swarm-control 0.3.0`.
pub fn server_is_v030(s: &Server) -> bool {
    has_tool(s, AGENT_RESIDENT)
        || has_tool(s, RUN_CONTROL)
        || has_tool(s, AGENT_CONFIG)
        || (list_agents_accepts_templates(s) && !has_any_legacy_only_tool(s))
}

/// Outil qui liste les résidents d'une instance (`agent_resident {action:"list"}`,
/// swarm-control 0.3.0+), seulement s'il est annoncé. `None` en 0.2.x : les résidents
/// se recoupent alors par `list_agents {details:true}` et les serveurs détectés.
pub fn resident_list_tool(s: &Server) -> Option<&'static str> {
    has_tool(s, AGENT_RESIDENT).then_some(AGENT_RESIDENT)
}

/// Indique si l'instance expose un catalogue de modèles (`list_templates` en `0.2.x`
/// ou `list_agents {templates:true}` en `0.3.0`).
pub fn supports_templates(s: &Server) -> bool {
    has_tool(s, LIST_TEMPLATES) || (has_tool(s, LIST_AGENTS) && server_is_v030(s))
}

/// Indique si le serveur annonce au moins un outil d'administration d'instance
/// (`0.3.0` ou `0.2.x`). Sert à distinguer une instance d'un agent résident.
pub fn has_any_instance_tool(s: &Server) -> bool {
    [
        LIST_AGENTS,
        CREATE_AGENT,
        DELETE_AGENT,
        RUN_AGENT,
        AGENT_RESIDENT,
        AGENT_CONFIG,
        RUN_CONTROL,
        AGENT_START,
        AGENT_STOP,
        AGENT_CONTROL,
        GET_AGENT_CONFIGS,
        UPDATE_AGENT_CONFIG,
        RUN_AGENTS_PARALLEL,
        LIST_TEMPLATES,
        AUTOCLAW_PROFILE,
    ]
    .iter()
    .any(|name| has_tool(s, name))
}

/// Résout le nom exact de l'outil MCP à appeler d'après les outils annoncés par
/// l'instance (ou l'ancien nom par défaut si l'annonce est absente).
pub fn resolve_for_server(s: Option<&Server>, tool: Tool) -> &'static str {
    let Some(s) = s else {
        return match tool {
            Tool::CreateAgent => CREATE_AGENT,
            Tool::DeleteAgent => DELETE_AGENT,
            Tool::ListAgents => LIST_AGENTS,
            Tool::Templates => LIST_TEMPLATES,
            Tool::RunAgent => RUN_AGENT,
            Tool::RunParallel => RUN_AGENTS_PARALLEL,
            Tool::Control => AGENT_CONTROL,
            Tool::ResidentStart => AGENT_START,
            Tool::ResidentStop => AGENT_STOP,
            Tool::ConfigGet => GET_AGENT_CONFIGS,
            Tool::ConfigSet => UPDATE_AGENT_CONFIG,
            Tool::AutoclawProfile => AUTOCLAW_PROFILE,
        };
    };
    let v030 = server_is_v030(s);
    match tool {
        Tool::CreateAgent => CREATE_AGENT,
        Tool::DeleteAgent => DELETE_AGENT,
        Tool::ListAgents => LIST_AGENTS,
        Tool::RunAgent => RUN_AGENT,
        Tool::ResidentStart => {
            if has_tool(s, AGENT_RESIDENT) || (v030 && !has_tool(s, AGENT_START)) {
                AGENT_RESIDENT
            } else {
                AGENT_START
            }
        }
        Tool::ResidentStop => {
            if has_tool(s, AGENT_RESIDENT) || (v030 && !has_tool(s, AGENT_STOP)) {
                AGENT_RESIDENT
            } else {
                AGENT_STOP
            }
        }
        Tool::ConfigGet => {
            if has_tool(s, AGENT_CONFIG) || (v030 && !has_tool(s, GET_AGENT_CONFIGS)) {
                AGENT_CONFIG
            } else {
                GET_AGENT_CONFIGS
            }
        }
        Tool::ConfigSet => {
            if has_tool(s, AGENT_CONFIG) || (v030 && !has_tool(s, UPDATE_AGENT_CONFIG)) {
                AGENT_CONFIG
            } else {
                UPDATE_AGENT_CONFIG
            }
        }
        Tool::AutoclawProfile => AUTOCLAW_PROFILE,
        Tool::Control => {
            if has_tool(s, RUN_CONTROL) || (v030 && !has_tool(s, AGENT_CONTROL)) {
                RUN_CONTROL
            } else {
                AGENT_CONTROL
            }
        }
        Tool::Templates => {
            if !has_tool(s, LIST_TEMPLATES) && v030 {
                LIST_AGENTS
            } else {
                LIST_TEMPLATES
            }
        }
        Tool::RunParallel => {
            if !has_tool(s, RUN_AGENTS_PARALLEL) && v030 {
                RUN_AGENT
            } else {
                RUN_AGENTS_PARALLEL
            }
        }
    }
}

/// Résout le nom d'outil MCP pour l'instance `inst_id` enregistrée dans `state`.
pub fn name(state: &Arc<AppState>, inst_id: &str, tool: Tool) -> &'static str {
    let servers = lockv(&state.servers);
    let srv = servers.iter().find(|s| s.id == inst_id);
    resolve_for_server(srv, tool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Origin, SState, ToolInfo, Transport};
    use serde_json::json;

    fn mk_inst(tools: &[(&str, Option<Value>)]) -> Server {
        Server {
            id: "inst".into(),
            label: "Swarm Control".into(),
            transport: Transport::Http {
                host: None,
                port: 23080,
                path: "/mcp".into(),
                tls: false,
                headers: Vec::new(),
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Up,
            pid: None,
            bound_host: None,
            server_name: Some("swarm-control-1".into()),
            version: None,
            protocol: Some("2026-07-28".into()),
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: Some("litemcp".into()),
            in_container: false,
            container_name: None,
            via_ssh: false,
            tools: tools
                .iter()
                .map(|(n, sc)| ToolInfo {
                    name: (*n).into(),
                    desc: String::new(),
                    input_schema: sc.clone(),
                })
                .collect(),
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
    fn resout_famille_v030_sept_outils() {
        let s = mk_inst(&[
            (CREATE_AGENT, None),
            (DELETE_AGENT, None),
            (
                LIST_AGENTS,
                Some(
                    json!({"type": "object", "properties": {"details": {"type": "boolean"}, "templates": {"type": "boolean"}}}),
                ),
            ),
            (RUN_AGENT, None),
            (AGENT_RESIDENT, None),
            (AGENT_CONFIG, None),
            (RUN_CONTROL, None),
        ]);
        assert!(server_is_v030(&s));
        assert!(supports_templates(&s));
        assert!(has_any_instance_tool(&s));
        assert_eq!(
            resolve_for_server(Some(&s), Tool::CreateAgent),
            CREATE_AGENT
        );
        assert_eq!(
            resolve_for_server(Some(&s), Tool::DeleteAgent),
            DELETE_AGENT
        );
        assert_eq!(resolve_for_server(Some(&s), Tool::ListAgents), LIST_AGENTS);
        assert_eq!(resolve_for_server(Some(&s), Tool::Templates), LIST_AGENTS);
        assert_eq!(resolve_for_server(Some(&s), Tool::RunAgent), RUN_AGENT);
        assert_eq!(resolve_for_server(Some(&s), Tool::RunParallel), RUN_AGENT);
        assert_eq!(resolve_for_server(Some(&s), Tool::Control), RUN_CONTROL);
        assert_eq!(
            resolve_for_server(Some(&s), Tool::ResidentStart),
            AGENT_RESIDENT
        );
        assert_eq!(
            resolve_for_server(Some(&s), Tool::ResidentStop),
            AGENT_RESIDENT
        );
        assert_eq!(resolve_for_server(Some(&s), Tool::ConfigGet), AGENT_CONFIG);
        assert_eq!(resolve_for_server(Some(&s), Tool::ConfigSet), AGENT_CONFIG);
        assert_eq!(resident_list_tool(&s), Some(AGENT_RESIDENT));
    }

    #[test]
    fn resout_famille_v021_onze_outils() {
        let s = mk_inst(&[
            (CREATE_AGENT, None),
            (DELETE_AGENT, None),
            (LIST_AGENTS, None),
            (LIST_TEMPLATES, None),
            (RUN_AGENT, None),
            (RUN_AGENTS_PARALLEL, None),
            (AGENT_CONTROL, None),
            (AGENT_START, None),
            (AGENT_STOP, None),
            (GET_AGENT_CONFIGS, None),
            (UPDATE_AGENT_CONFIG, None),
        ]);
        assert!(!server_is_v030(&s));
        assert!(supports_templates(&s));
        assert!(has_any_instance_tool(&s));
        assert_eq!(
            resolve_for_server(Some(&s), Tool::Templates),
            LIST_TEMPLATES
        );
        assert_eq!(
            resolve_for_server(Some(&s), Tool::RunParallel),
            RUN_AGENTS_PARALLEL
        );
        assert_eq!(resolve_for_server(Some(&s), Tool::Control), AGENT_CONTROL);
        assert_eq!(
            resolve_for_server(Some(&s), Tool::ResidentStart),
            AGENT_START
        );
        assert_eq!(resolve_for_server(Some(&s), Tool::ResidentStop), AGENT_STOP);
        assert_eq!(
            resolve_for_server(Some(&s), Tool::ConfigGet),
            GET_AGENT_CONFIGS
        );
        assert_eq!(
            resolve_for_server(Some(&s), Tool::ConfigSet),
            UPDATE_AGENT_CONFIG
        );
        // 0.2.x : jamais d'appel agent_resident, recoupement par list_agents.
        assert_eq!(resident_list_tool(&s), None);
    }

    #[test]
    fn resout_v012_sans_templates_et_serveur_absent() {
        let s = mk_inst(&[
            (LIST_AGENTS, None),
            (AGENT_START, None),
            (AGENT_STOP, None),
            (AGENT_CONTROL, None),
        ]);
        assert!(!server_is_v030(&s));
        assert!(!supports_templates(&s));
        assert_eq!(resolve_for_server(Some(&s), Tool::Control), AGENT_CONTROL);
        assert_eq!(resolve_for_server(None, Tool::Control), AGENT_CONTROL);
        assert_eq!(resolve_for_server(None, Tool::ResidentStart), AGENT_START);
        assert_eq!(resolve_for_server(None, Tool::Templates), LIST_TEMPLATES);
    }
}
