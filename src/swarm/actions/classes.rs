use super::*;

/// Cache mémoire `(server_id | "agent:<nom>") -> swarm_class` scopé par `AppState`
/// et persisté sous `<config_dir>/cache/swarm-classes.json`.
pub(super) fn class_store() -> &'static Mutex<HashMap<usize, HashMap<String, String>>> {
    static STORE: OnceLock<Mutex<HashMap<usize, HashMap<String, String>>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn class_loaded_set() -> &'static Mutex<HashSet<usize>> {
    static LOADED: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    LOADED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(super) fn classes_cache_path(config_path: &str) -> Option<PathBuf> {
    let trimmed = config_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let base = Path::new(trimmed)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())?;
    Some(base.join("cache").join("swarm-classes.json"))
}

pub(super) fn ensure_classes_loaded(state: &Arc<AppState>) {
    let key = Arc::as_ptr(state) as usize;
    {
        let mut loaded = lockv(class_loaded_set());
        if !loaded.insert(key) {
            return;
        }
    }
    let Some(path) = classes_cache_path(&state.config_path) else {
        return;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(Value::Object(obj)) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let mut store = lockv(class_store());
    let map = store.entry(key).or_default();
    for (k, v) in obj {
        if let Some(cls) = normalize_swarm_class(v.as_str()) {
            map.entry(k).or_insert(cls);
        }
    }
}

pub(super) fn persist_classes(state: &Arc<AppState>) {
    let Some(path) = classes_cache_path(&state.config_path) else {
        return;
    };
    let key = Arc::as_ptr(state) as usize;
    let snap: Map<String, Value> = {
        let store = lockv(class_store());
        let Some(map) = store.get(&key) else {
            return;
        };
        map.iter()
            .filter(|(k, _)| k.starts_with("agent:"))
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect()
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(snap)) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Valide et normalise une classe d'agent (`status.class` ou `agent.class`)
/// contre la liste blanche des slugs servis par `ui::swarm_logo_svg` (hors
/// `logo`, réservé à la ruche). Toute classe inconnue retourne `None` afin que
/// l'UI retombe sur la devinette par le nom puis `custom`.
pub(crate) fn normalize_swarm_class(raw: Option<&str>) -> Option<String> {
    let slug = raw?.trim().to_ascii_lowercase();
    if slug.is_empty() || slug == "logo" {
        return None;
    }
    if crate::ui::swarm_logo_svg(&slug).is_some() {
        Some(slug)
    } else {
        None
    }
}

pub(super) fn extract_swarm_class(v: &Value) -> Option<String> {
    normalize_swarm_class(v.get("class").and_then(Value::as_str))
}

pub(super) fn server_tool_accepts_prop(
    state: &Arc<AppState>,
    server_id: &str,
    tool: &str,
    prop: &str,
) -> bool {
    let servers = lockv(&state.servers);
    servers
        .iter()
        .find(|s| s.id == server_id)
        .and_then(|s| s.tools.iter().find(|t| t.name == tool))
        .and_then(|t| t.input_schema.as_ref())
        .and_then(|sc| sc.get("properties"))
        .and_then(Value::as_object)
        .is_some_and(|props| props.contains_key(prop))
}

pub(super) fn agent_class_key(agent_name: &str) -> String {
    format!("agent:{}", agent_name.trim().to_ascii_lowercase())
}

pub(super) fn set_swarm_class(state: &Arc<AppState>, server_id: &str, cls: Option<&str>) {
    ensure_classes_loaded(state);
    let key = Arc::as_ptr(state) as usize;
    let mut store = lockv(class_store());
    let entry = store.entry(key).or_default();
    match normalize_swarm_class(cls) {
        Some(valid) => {
            entry.insert(server_id.to_string(), valid);
        }
        None => {
            entry.remove(server_id);
        }
    }
}

pub(super) fn set_agent_class_by_name(state: &Arc<AppState>, agent_name: &str, cls: Option<&str>) {
    let trimmed = agent_name.trim();
    if trimmed.is_empty() {
        return;
    }
    ensure_classes_loaded(state);
    let akey = agent_class_key(trimmed);
    let matched_ids: Vec<String> = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .filter_map(|s| {
                let m = detect_server(s)?;
                if m.kind == SwarmKind::Resident
                    && m.agent
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(trimmed))
                {
                    Some(s.id.clone())
                } else {
                    None
                }
            })
            .collect()
    };
    {
        let key = Arc::as_ptr(state) as usize;
        let mut store = lockv(class_store());
        let entry = store.entry(key).or_default();
        match normalize_swarm_class(cls) {
            Some(valid) => {
                entry.insert(akey, valid.clone());
                for sid in matched_ids {
                    entry.insert(sid, valid.clone());
                }
            }
            None => {
                entry.remove(&akey);
                for sid in matched_ids {
                    entry.remove(&sid);
                }
            }
        }
    }
    persist_classes(state);
}

pub fn get_swarm_class(state: &Arc<AppState>, server_id: &str) -> Option<String> {
    ensure_classes_loaded(state);
    let key = Arc::as_ptr(state) as usize;
    let store = lockv(class_store());
    store.get(&key).and_then(|m| m.get(server_id)).cloned()
}

pub fn snapshot_swarm_classes(state: &Arc<AppState>) -> HashMap<String, String> {
    ensure_classes_loaded(state);
    let key = Arc::as_ptr(state) as usize;
    let store = lockv(class_store());
    store.get(&key).cloned().unwrap_or_default()
}

pub fn resolve_server_swarm_class<'a>(
    s: &Server,
    classes: &'a HashMap<String, String>,
) -> Option<&'a str> {
    if let Some(c) = classes.get(&s.id) {
        return Some(c.as_str());
    }
    let meta = detect_server(s)?;
    if meta.kind == SwarmKind::Resident {
        if let Some(ag) = meta.agent {
            return classes.get(&agent_class_key(&ag)).map(String::as_str);
        }
    }
    None
}
