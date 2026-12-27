use super::*;

pub(super) fn last_agents_cache() -> &'static std::sync::Mutex<HashMap<String, Vec<Value>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Vec<Value>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

pub(super) type TplCacheEntry = (Instant, Option<String>, Vec<Value>);

pub(super) fn templates_cache() -> &'static Mutex<HashMap<String, TplCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, TplCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) const TEMPLATES_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) fn invalidate_templates_cache(inst_id: &str) {
    if let Ok(mut cache) = templates_cache().lock() {
        cache.remove(inst_id);
    }
}

/// Délais d'un appel `run_control` : `(timeoutMs envoyé à swarm-control, délai du RPC en ms)`.
///
/// Un `wait` envoie **toujours** un `timeoutMs` (15 s par défaut, 1 s à 60 s si demandé) : sans
/// lui, swarm-control attendrait 15 minutes par défaut alors que ce RPC abandonne après le
/// délai demandé + 5 s. Les autres actions gardent un RPC de 15 s.
pub(super) fn control_timeouts(op: &str, requested: Option<u64>) -> (Option<u64>, u64) {
    let wait_ms = requested
        .map(|t| t.clamp(1_000, 60_000))
        .or((op == "wait").then_some(15_000));
    let rpc = if op == "wait" {
        wait_ms.unwrap_or(15_000).saturating_add(5_000)
    } else {
        15_000
    };
    (wait_ms, rpc)
}

pub(super) fn cached_list_templates(
    state: &Arc<AppState>,
    inst_id: &str,
    version: Option<&str>,
    force: bool,
) -> Result<(Vec<Value>, u64), String> {
    if !force {
        if let Ok(cache) = templates_cache().lock() {
            if let Some((ts, cached_ver, items)) = cache.get(inst_id) {
                if ts.elapsed() < TEMPLATES_CACHE_TTL && cached_ver.as_deref() == version {
                    return Ok((items.clone(), 0));
                }
            }
        }
    }
    let tpl_tool = tools::name(state, inst_id, Tool::Templates);
    let tpl_args = if tpl_tool == tools::LIST_AGENTS {
        json!({"templates": true})
    } else {
        json!({})
    };
    let (data, elapsed_ms) = call_and_unwrap(state, inst_id, tpl_tool, tpl_args, 8_000)?;
    let arr = data
        .get("templates")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Ok(mut cache) = templates_cache().lock() {
        cache.insert(
            inst_id.to_string(),
            (Instant::now(), version.map(ToOwned::to_owned), arr.clone()),
        );
    }
    Ok((arr, elapsed_ms))
}
