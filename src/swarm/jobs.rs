//! Suivi borné des tâches longues Swarm-control lancées depuis l'UI (`ask`,
//! `run_agent {tasks}`, `run_agent` synchrone).
//!
//! Clé scopée par `Arc::as_ptr(state) as usize` (même pattern que
//! `manage/litemcp.rs` et `manage/scans.rs`) pour isoler les instances de test
//! sans alourdir `AppState`.

use crate::types::{lockv, now_ts, AppState};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_JOBS_PER_STATE: usize = 64;

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
struct SwarmJob {
    id: String,
    kind: String,
    server_id: String,
    agent: Option<String>,
    prompt_preview: String,
    status: String,
    started_ts: u64,
    elapsed_ms: Option<u64>,
    result: Option<Value>,
    error: Option<String>,
}

impl SwarmJob {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "server_id": self.server_id,
            "agent": self.agent,
            "prompt_preview": self.prompt_preview,
            "status": self.status,
            "started_ts": self.started_ts,
            "elapsed_ms": self.elapsed_ms,
            "result": self.result,
            "error": self.error,
        })
    }
}

fn jobs_store() -> &'static Mutex<HashMap<usize, VecDeque<SwarmJob>>> {
    static STORE: OnceLock<Mutex<HashMap<usize, VecDeque<SwarmJob>>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.trim().chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

pub fn start_job(
    state: &Arc<AppState>,
    kind: &str,
    server_id: &str,
    agent: Option<String>,
    prompt: &str,
) -> String {
    let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("swj-{seq}");
    let job = SwarmJob {
        id: id.clone(),
        kind: kind.to_string(),
        server_id: server_id.to_string(),
        agent,
        prompt_preview: truncate_preview(prompt, 120),
        status: "running".to_string(),
        started_ts: now_ts(),
        elapsed_ms: None,
        result: None,
        error: None,
    };
    let key = Arc::as_ptr(state) as usize;
    let mut map = lockv(jobs_store());
    let q = map.entry(key).or_default();
    q.push_front(job);
    evict_finished(q);
    id
}

/// Ramène la file à sa borne en retirant les plus anciens jobs **terminés** :
/// un job en cours évincé perdrait son résultat.
fn evict_finished(q: &mut VecDeque<SwarmJob>) {
    while q.len() > MAX_JOBS_PER_STATE {
        match q.iter().rposition(|j| j.status != "running") {
            Some(i) => {
                q.remove(i);
            }
            None => break,
        }
    }
}

pub fn finish_job(
    state: &Arc<AppState>,
    job_id: &str,
    elapsed_ms: u64,
    outcome: Result<Value, String>,
) {
    let key = Arc::as_ptr(state) as usize;
    let mut map = lockv(jobs_store());
    if let Some(q) = map.get_mut(&key) {
        if let Some(j) = q.iter_mut().find(|j| j.id == job_id) {
            j.elapsed_ms = Some(elapsed_ms);
            match outcome {
                Ok(v) => {
                    j.status = "done".to_string();
                    j.result = Some(v);
                }
                Err(e) => {
                    j.status = "error".to_string();
                    j.error = Some(e);
                }
            }
        }
    }
}

pub fn get_job(state: &Arc<AppState>, job_id: &str) -> Option<Value> {
    let key = Arc::as_ptr(state) as usize;
    let map = lockv(jobs_store());
    map.get(&key)
        .and_then(|q| q.iter().find(|j| j.id == job_id))
        .map(SwarmJob::to_json)
}

pub fn list_jobs(state: &Arc<AppState>) -> Vec<Value> {
    let key = Arc::as_ptr(state) as usize;
    let map = lockv(jobs_store());
    map.get(&key)
        .map(|q| {
            // Les plus récents, plus tout job encore en cours.
            q.iter()
                .enumerate()
                .filter(|(i, j)| *i < 24 || j.status == "running")
                .map(|(_, j)| SwarmJob::to_json(j))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_job_en_cours_n_est_pas_evince() {
        let st = test_state();
        let premier = start_job(&st, "ask", "s", None, "long");
        for i in 0..MAX_JOBS_PER_STATE * 2 {
            let id = start_job(&st, "ask", "s", None, "court");
            finish_job(&st, &id, i as u64, Ok(json!(null)));
        }
        let jobs = list_jobs(&st);
        assert_eq!(jobs.len(), 25, "24 récents + celui en cours");
        assert!(jobs.iter().any(|j| j["id"] == premier.as_str()));
    }
    use crate::types::Settings;
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::Mutex;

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

    #[test]
    fn jobs_cycle_eviction_plafond_utf8_et_isolation() {
        let st1 = test_state();
        let st2 = test_state();

        let j1 = start_job(&st1, "run_agent", "inst-1", Some("alice".into()), "bonjour");
        let mid = get_job(&st1, &j1).expect("job créé");
        assert_eq!(mid["status"], "running");
        assert_eq!(mid["kind"], "run_agent");
        assert_eq!(mid["agent"], "alice");

        finish_job(&st1, &j1, 42, Ok(serde_json::json!({"text": "ok"})));
        let done = get_job(&st1, &j1).expect("job terminé");
        assert_eq!(done["status"], "done");
        assert_eq!(done["elapsed_ms"], 42);
        assert_eq!(done["result"]["text"], "ok");

        let j2 = start_job(&st1, "bridge_send", "res-1", None, "test");
        finish_job(&st1, &j2, 7, Err("boom".into()));
        let err = get_job(&st1, &j2).expect("job en erreur");
        assert_eq!(err["status"], "error");
        assert_eq!(err["error"], "boom");

        assert!(
            list_jobs(&st2).is_empty(),
            "isolation par AppState attendue"
        );
        assert!(get_job(&st2, &j1).is_none());

        for idx in 0..70 {
            let id = start_job(&st1, "parallel", "inst-1", None, &format!("p-{idx}"));
            finish_job(&st1, &id, 1, Ok(serde_json::json!(null)));
        }
        assert_eq!(list_jobs(&st1).len(), 24);
        assert!(get_job(&st1, &j1).is_none(), "éviction au-delà de 64 jobs");

        assert_eq!(truncate_preview("ééééé", 3), "ééé…");
        assert_eq!(truncate_preview("abc", 3), "abc");
    }
}
