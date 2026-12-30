//! Actions locales `swarm_*` (réservées `ADMIN_ACTIONS`, jamais exposées au
//! gateway `/mcp` ni au LAN).

use crate::manage;
use crate::swarm::detect::{detect_server, SwarmKind};
use crate::swarm::jobs;
use crate::swarm::rpc::{call_bridge_loopback, call_server_mcp, unwrap_tool_json};
use crate::swarm::tools::{self, Tool};
use crate::types::{lockv, AppState, SState, Server, Transport};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

mod antigravity;
mod binaries;
mod classes;
mod common;
#[cfg(test)]
mod control_timeouts_tests;
mod engines;
mod follow;
mod ops_agents;
mod ops_harness;
mod ops_resident;
mod ops_run;
mod overview;
mod templates;
#[cfg(test)]
mod tests;

use antigravity::*;
use binaries::*;
pub use classes::*;
pub(crate) use common::*;
use follow::*;
use ops_agents::*;
use ops_harness::*;
use ops_resident::*;
use ops_run::*;
use overview::*;
use templates::*;

pub fn handle_swarm_action(state: &Arc<AppState>, action: &str, req: &Value) -> Option<Value> {
    let out = match action {
        "swarm_overview" => build_overview(state),

        "swarm_refresh_antigravity" => json!({
            "ok": true,
            "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", refresh_antigravity_meta()),
        }),

        "swarm_harness_action" => return do_harness_action(state, req),

        "swarm_create_agent" => return do_create_agent(state, req),

        "swarm_delete_agent" => return do_delete_agent(state, req),

        "swarm_get_configs" => return do_get_configs(state, req),

        "swarm_update_config" => return do_update_config(state, req),

        "swarm_agent_start" => return do_agent_start(state, req),

        "swarm_rebuild_agent" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            match rebuild_agent(state, inst, name) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_agent_stop" => return do_agent_stop(state, req),

        "swarm_resident_status" => return do_resident_status(state, req),

        "swarm_resident_stop" => return do_resident_stop(state, req),

        "swarm_resident_ask" => return do_resident_ask(state, req),

        "swarm_run_agent" => return do_run_agent(state, req),

        "swarm_run_parallel" => return do_run_parallel(state, req),

        "swarm_agent_control" => return do_agent_control(state, req),

        "swarm_bridge_action" => return do_bridge_action(state, req),

        "swarm_job_status" => {
            if let Some(jid) = req_str(req, "job_id") {
                match jobs::get_job(state, jid) {
                    Some(job) => json!({"ok": true, "job": job}),
                    None => json!({"ok": false, "error": "tâche Swarm inconnue"}),
                }
            } else {
                json!({"ok": true, "jobs": jobs::list_jobs(state)})
            }
        }

        "swarm_sync_logos" => return do_sync_logos(state),

        "swarm_autoclaw" => return do_autoclaw(state, req),

        "swarm_resident_history" => return do_resident_history(state, req),

        "swarm_resident_logs" => return do_resident_logs(state, req),

        "swarm_resident_session" => return do_resident_session(state, req),

        "swarm_resident_config" => return do_resident_config(state, req),

        "swarm_set_agent_class" => return do_set_agent_class(state, req),

        "swarm_list_templates" => return do_list_templates(state, req),

        "swarm_resident_memory_search" => return do_resident_memory_search(state, req),

        "swarm_resident_memory_store" => return do_resident_memory_store(state, req),

        "swarm_resident_memory_forget" => return do_resident_memory_forget(state, req),

        "swarm_resident_reload" => return do_resident_reload(state, req),

        _ => return None,
    };
    Some(out)
}
