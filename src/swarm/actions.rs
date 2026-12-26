//! Actions locales `swarm_*` (réservées `ADMIN_ACTIONS`, jamais exposées au
//! gateway `/mcp` ni au LAN).

use super::detect::{detect_server, SwarmKind};
use super::jobs;
use super::rpc::{call_bridge_loopback, call_server_mcp, unwrap_tool_json};
use super::tools::{self, Tool};
use crate::manage;
use crate::types::{lockv, AppState, SState, Server, Transport};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Cache mémoire `(server_id | "agent:<nom>") -> swarm_class` scopé par `AppState`
/// et persisté sous `<config_dir>/cache/swarm-classes.json`.
fn class_store() -> &'static Mutex<HashMap<usize, HashMap<String, String>>> {
    static STORE: OnceLock<Mutex<HashMap<usize, HashMap<String, String>>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn class_loaded_set() -> &'static Mutex<HashSet<usize>> {
    static LOADED: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    LOADED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn classes_cache_path(config_path: &str) -> Option<PathBuf> {
    let trimmed = config_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let base = Path::new(trimmed)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())?;
    Some(base.join("cache").join("swarm-classes.json"))
}

fn ensure_classes_loaded(state: &Arc<AppState>) {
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

fn persist_classes(state: &Arc<AppState>) {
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

fn last_agents_cache() -> &'static std::sync::Mutex<HashMap<String, Vec<Value>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Vec<Value>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

type TplCacheEntry = (Instant, Option<String>, Vec<Value>);

fn templates_cache() -> &'static Mutex<HashMap<String, TplCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, TplCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

const TEMPLATES_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(not(test))]
const ANTIGRAVITY_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);

#[cfg(not(test))]
fn antigravity_meta_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn agy_model_tier(id: &str) -> &'static str {
    let low = id.to_ascii_lowercase();
    if low.contains("orchestrator") {
        "orchestrator"
    } else if low.contains("-low") || low.contains("carbon") || low.contains("flash") {
        "eco"
    } else if low.contains("-xhigh") || low.contains("-high") || low.contains("opus") {
        "high"
    } else {
        "balanced"
    }
}

fn antigravity_fallback_models() -> Vec<Value> {
    [
        ("gemini-4-neon-medium", "Gemini 4 Neon (Medium)"),
        ("gemini-4-neon-high", "Gemini 4 Neon (High)"),
        ("gemini-4-neon-xhigh", "Gemini 4 Neon (XHigh)"),
        ("gemini-4-neon-low", "Gemini 4 Neon (Low)"),
        ("gemini-4-carbon-low", "Gemini 4 Carbon (Low)"),
        ("gemini-4-carbon-medium", "Gemini 4 Carbon (Medium)"),
        ("gemini-4-carbon-high", "Gemini 4 Carbon (High)"),
        ("gemini-4-hydrogen-low", "Gemini 4 Hydrogen (Low)"),
        ("gemini-4-hydrogen-medium", "Gemini 4 Hydrogen (Medium)"),
        ("gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"),
        ("gemini-4-hydrogen-xhigh", "Gemini 4 Hydrogen (XHigh)"),
        ("gemini-pro-orchestrator-neon", "Orchestrator (Neon)"),
        ("gemini-pro-orchestrator", "Orchestrator (Carbon)"),
        ("gemini-pro-orchestrator-argon", "Orchestrator (Argon)"),
        ("claude-sonnet-5-5-low", "Claude Sonnet 5.5 (Low)"),
        ("claude-sonnet-5-5-medium", "Claude Sonnet 5.5 (Medium)"),
        ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
        ("claude-opus-5-5-low", "Claude Opus 5.5 (Low)"),
        ("claude-opus-5-5-medium", "Claude Opus 5.5 (Medium)"),
        ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
    ]
    .into_iter()
    .map(|(id, label)| json!({"id": id, "label": label, "tier": agy_model_tier(id)}))
    .collect()
}

#[cfg(test)]
fn probe_antigravity_meta() -> Value {
    json!({
        "installed": true,
        "version": "1.5.24",
        "binary": "C:\\Users\\u\\AppData\\Local\\agy\\bin\\agy.exe",
        "auth_mode": "google_account",
        "logged_in": true,
        "account_email": "dev@example.test",
        "agy_account": Value::Null,
        "has_api_key": false,
        "has_adc": false,
        "usage": [
            {"group": "Gemini Models", "metric": "Weekly Limit Remaining", "remaining": "80%", "reset_at": "2026-12-15T00:00:00Z"}
        ],
        "probe_error": Value::Null,
        "models": antigravity_fallback_models(),
        "models_live": false,
        "probing": false,
        "global_skills": [],
    })
}

#[cfg(test)]
fn refresh_antigravity_meta() -> Value {
    probe_antigravity_meta()
}

#[cfg(not(test))]
fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(not(test))]
fn find_agy_binary() -> Option<PathBuf> {
    for var in ["AGY_BIN", "ANTIGRAVITY_BIN"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
    {
        let p = local.join("agy").join("bin").join("agy.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = user_home_dir() {
        let p = home.join(".local").join("bin").join("agy");
        if p.is_file() {
            return Some(p);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["agy.exe", "agy.cmd", "agy"]
    } else {
        &["agy"]
    };
    for dir in std::env::split_paths(&path_var) {
        for n in names {
            let cand = dir.join(n);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

#[cfg(not(test))]
fn run_agy_short(bin: &Path, args: &[&str], timeout_ms: u64) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // Jamais lu : un tube plein bloquerait le processus jusqu'au délai.
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let mut out_pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = out_pipe.read_to_string(&mut buf);
        buf
    });
    let deadline = Instant::now() + std::time::Duration::from_millis(timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let txt = reader.join().unwrap_or_default();
                return st.success().then_some(txt);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(_) => return None,
        }
    }
}

fn parse_agy_usage(raw: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains('\t') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
        if cols.len() < 3 || cols[0].is_empty() || cols[1].is_empty() || cols[2].is_empty() {
            continue;
        }
        let reset_at = cols.get(3).copied().filter(|s| !s.is_empty());
        out.push(json!({
            "group": cols[0],
            "metric": cols[1],
            "remaining": cols[2],
            "reset_at": reset_at,
        }));
    }
    out
}

fn compute_agy_auth_mode(logged_in: bool, has_api_key: bool, has_adc: bool) -> &'static str {
    let has_env = has_api_key || has_adc;
    if logged_in && has_env {
        "both"
    } else if has_adc {
        "adc"
    } else if has_api_key {
        "api_key"
    } else if logged_in {
        "google_account"
    } else {
        "unconfigured"
    }
}

#[cfg(not(test))]
fn agy_env_file_path() -> Option<PathBuf> {
    user_home_dir().map(|h| h.join(".gemini").join("antigravity-cli").join(".env"))
}

#[cfg(not(test))]
fn read_env_file_value(path: &Path, key: &str) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let prefix = format!("{key}=");
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            let val = rest.trim().trim_matches(|c| c == '"' || c == '\'');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(not(test))]
fn upsert_env_file_entries(path: &Path, updates: &[(&str, Option<&str>)]) -> Result<(), String> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().map(String::from).collect();
    for &(key, maybe_val) in updates {
        let prefix = format!("{key}=");
        let mut found = false;
        let mut next = Vec::with_capacity(lines.len() + 1);
        for line in lines.drain(..) {
            if line.trim_start().starts_with(&prefix) {
                found = true;
                if let Some(v) = maybe_val {
                    next.push(format!("{key}={v}"));
                }
            } else {
                next.push(line);
            }
        }
        if !found {
            if let Some(v) = maybe_val {
                next.push(format!("{key}={v}"));
            }
        }
        lines = next;
    }
    let mut body = lines.join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("impossible de créer '{}': {e}", parent.display()))?;
    }
    let tmp = path.with_extension("env.tmp-agy");
    std::fs::write(&tmp, &body)
        .map_err(|e| format!("impossible d'écrire '{}': {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("impossible de remplacer '{}': {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(not(test))]
fn agy_env_or_file(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    agy_env_file_path().and_then(|p| read_env_file_value(&p, key))
}

#[cfg(not(test))]
fn read_agy_account_email() -> Option<String> {
    let home = user_home_dir()?;
    let raw = std::fs::read_to_string(home.join(".gemini").join("google_accounts.json")).ok()?;
    let doc: Value = serde_json::from_str(&raw).ok()?;
    doc.get("active")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

#[cfg(not(test))]
fn detect_agy_env_flags() -> (bool, bool, Option<String>) {
    let has_adc = agy_env_or_file("GOOGLE_APPLICATION_CREDENTIALS").is_some();
    let has_api_key = agy_env_or_file("GEMINI_API_KEY").is_some();
    let agy_account = agy_env_or_file("AGY_ACCOUNT");
    (has_api_key, has_adc, agy_account)
}

#[cfg(not(test))]
fn list_global_agy_skills() -> Vec<String> {
    let Some(home) = user_home_dir() else {
        return Vec::new();
    };
    let dir = home.join(".agents").join("skills");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.is_dir() && p.join("SKILL.md").is_file() {
                p.file_name().and_then(|n| n.to_str()).map(String::from)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

#[cfg(not(test))]
fn parse_agy_models(raw: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (id, label) = match trimmed.split_once('\t') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => continue,
        };
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        {
            continue;
        }
        out.push(json!({
            "id": id,
            "label": if label.is_empty() { id } else { label },
            "tier": agy_model_tier(id),
        }));
    }
    out
}

#[cfg(not(test))]
fn agy_probing_flag() -> &'static std::sync::atomic::AtomicBool {
    static FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &FLAG
}

#[cfg(not(test))]
fn spawn_agy_meta_refresh(bin: PathBuf) {
    use std::sync::atomic::Ordering;
    if agy_probing_flag()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        let version = run_agy_short(&bin, &["--version"], 15_000)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let usage_raw = run_agy_short(&bin, &["usage"], 20_000);
        let (logged_in, usage, probe_error) = match usage_raw {
            Some(txt) => (true, parse_agy_usage(&txt), Value::Null),
            None => (
                false,
                Vec::new(),
                json!("Non connecté : lancez `agy` pour vous connecter au compte Google."),
            ),
        };
        let live_models = if logged_in {
            run_agy_short(&bin, &["models"], 35_000)
                .map(|s| parse_agy_models(&s))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let models_live = !live_models.is_empty();
        let models = if models_live {
            live_models
        } else {
            antigravity_fallback_models()
        };
        let (has_api_key, has_adc, agy_account) = detect_agy_env_flags();
        let auth_mode = compute_agy_auth_mode(logged_in, has_api_key, has_adc);
        let account_email = if logged_in {
            read_agy_account_email()
        } else {
            None
        };
        let meta = json!({
            "installed": true,
            "version": version,
            "binary": bin.display().to_string(),
            "auth_mode": auth_mode,
            "logged_in": logged_in,
            "account_email": account_email,
            "agy_account": agy_account,
            "has_api_key": has_api_key,
            "has_adc": has_adc,
            "usage": usage,
            "probe_error": probe_error,
            "models": models,
            "models_live": models_live,
            "probing": false,
            "global_skills": list_global_agy_skills(),
        });
        if let Ok(mut cache) = antigravity_meta_cache().lock() {
            *cache = Some((Instant::now(), meta));
        }
        agy_probing_flag().store(false, Ordering::SeqCst);
    });
}

#[cfg(not(test))]
fn probe_antigravity_meta() -> Value {
    let stale_cached = if let Ok(cache) = antigravity_meta_cache().lock() {
        if let Some((ts, ref val)) = *cache {
            if ts.elapsed() < ANTIGRAVITY_CACHE_TTL {
                return val.clone();
            }
            Some(val.clone())
        } else {
            None
        }
    } else {
        None
    };
    let bin = find_agy_binary();
    let installed = bin.is_some();
    let bin_str = bin.as_ref().map(|p| p.display().to_string());
    if let Some(b) = bin {
        spawn_agy_meta_refresh(b);
    }
    if let Some(mut prev) = stale_cached {
        if let Some(obj) = prev.as_object_mut() {
            obj.insert("probing".into(), json!(installed));
        }
        return prev;
    }
    let (has_api_key, has_adc, agy_account) = detect_agy_env_flags();
    let auth_mode = compute_agy_auth_mode(false, has_api_key, has_adc);
    json!({
        "installed": installed,
        "version": Value::Null,
        "binary": bin_str,
        "auth_mode": auth_mode,
        "logged_in": false,
        "account_email": Value::Null,
        "agy_account": agy_account,
        "has_api_key": has_api_key,
        "has_adc": has_adc,
        "usage": [],
        "probe_error": Value::Null,
        "models": antigravity_fallback_models(),
        "models_live": false,
        "probing": installed,
        "global_skills": list_global_agy_skills(),
    })
}

#[cfg(not(test))]
fn refresh_antigravity_meta() -> Value {
    if let Ok(mut cache) = antigravity_meta_cache().lock() {
        *cache = None;
    }
    probe_antigravity_meta()
}

#[cfg(test)]
fn agy_launch_login(_account: Option<&str>) -> Value {
    json!({
        "ok": true,
        "launched": true,
        "manual_required": false,
        "command": "agy",
        "message": "Fenêtre de connexion Antigravity lancée (test).",
    })
}

#[cfg(not(test))]
fn agy_launch_login(account: Option<&str>) -> Value {
    let Some(bin) = find_agy_binary() else {
        return json!({
            "ok": false,
            "error": "CLI `agy` introuvable sur cette machine. Installez Antigravity CLI puis réessayez.",
        });
    };
    let bin_str = bin.display().to_string();
    let acc_clean = account.map(str::trim).filter(|s| !s.is_empty());

    #[cfg(windows)]
    {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "start", "Antigravity Login", &bin_str])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(acc) = acc_clean {
            cmd.env("AGY_ACCOUNT", acc);
        }
        match cmd.spawn() {
            Ok(_) => json!({
                "ok": true,
                "launched": true,
                "manual_required": false,
                "command": bin_str,
                "message": "Terminal de connexion `agy` ouvert. Terminez la connexion Google puis cliquez sur Actualiser.",
            }),
            Err(e) => json!({
                "ok": false,
                "error": format!("Impossible d'ouvrir le terminal de connexion `agy` : {e}"),
            }),
        }
    }

    #[cfg(not(windows))]
    {
        let has_gui = std::env::var_os("DISPLAY").is_some()
            || std::env::var_os("WAYLAND_DISPLAY").is_some()
            || cfg!(target_os = "macos");
        if has_gui {
            use std::process::{Command, Stdio};
            #[cfg(target_os = "macos")]
            let spawned = {
                let mut c = Command::new("open");
                c.args(["-a", "Terminal", &bin_str])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                if let Some(acc) = acc_clean {
                    c.env("AGY_ACCOUNT", acc);
                }
                c.spawn().is_ok()
            };
            #[cfg(not(target_os = "macos"))]
            let spawned = {
                let terms: &[(&str, &[&str])] = &[
                    ("x-terminal-emulator", &["-e"]),
                    ("gnome-terminal", &["--"]),
                    ("konsole", &["-e"]),
                    ("xfce4-terminal", &["-e"]),
                    ("xterm", &["-e"]),
                ];
                let mut ok = false;
                for (term, flag) in terms {
                    let mut c = Command::new(term);
                    c.args(*flag)
                        .arg(&bin_str)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null());
                    if let Some(acc) = acc_clean {
                        c.env("AGY_ACCOUNT", acc);
                    }
                    if c.spawn().is_ok() {
                        ok = true;
                        break;
                    }
                }
                ok
            };
            if spawned {
                return json!({
                    "ok": true,
                    "launched": true,
                    "manual_required": false,
                    "command": bin_str,
                    "message": "Terminal de connexion `agy` ouvert. Terminez la connexion Google puis cliquez sur Actualiser.",
                });
            }
        }
        let cmd_hint = match acc_clean {
            Some(acc) => format!("AGY_ACCOUNT={acc} {bin_str}"),
            None => bin_str,
        };
        json!({
            "ok": true,
            "launched": false,
            "manual_required": true,
            "command": cmd_hint,
            "message": format!("Machine sans interface graphique : lancez `{cmd_hint}` dans un terminal SSH pour vous connecter au compte Google, puis cliquez sur Actualiser."),
        })
    }
}

#[cfg(test)]
fn agy_perform_logout() -> Value {
    json!({
        "ok": true,
        "removed_files": [],
        "message": "Déconnexion Antigravity effectuée (test).",
        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
    })
}

#[cfg(not(test))]
fn agy_perform_logout() -> Value {
    let mut removed = Vec::new();
    if let Some(home) = user_home_dir() {
        let candidates = [
            home.join(".gemini").join("oauth_creds.json"),
            home.join(".config")
                .join("antigravity")
                .join("plugin-secrets.json"),
        ];
        for path in candidates {
            if path.is_file() {
                if let Err(e) = std::fs::remove_file(&path) {
                    return json!({
                        "ok": false,
                        "error": format!("Impossible de supprimer '{}': {e}", path.display()),
                    });
                }
                removed.push(path.display().to_string());
            }
        }
    }
    let meta = refresh_antigravity_meta();
    let msg = if removed.is_empty() {
        "Aucun fichier de jeton local trouvé. Sur Windows/macOS (trousseau système), tapez `/logout` dans `agy`."
    } else {
        "Jetons locaux Antigravity supprimés."
    };
    json!({
        "ok": true,
        "removed_files": removed,
        "message": msg,
        "antigravity": super::harnesses::attach_update_info("antigravity", meta),
    })
}

#[cfg(test)]
fn agy_save_credentials(_state: &Arc<AppState>, req: &Value) -> Value {
    let mut updated = Vec::new();
    if req.get("api_key").is_some()
        || req.get("clear_api_key").and_then(Value::as_bool) == Some(true)
    {
        updated.push("GEMINI_API_KEY");
    }
    if req.get("account").is_some() {
        updated.push("AGY_ACCOUNT");
    }
    if req.get("adc_path").is_some() {
        updated.push("GOOGLE_APPLICATION_CREDENTIALS");
    }
    json!({
        "ok": true,
        "updated_keys": updated,
        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
    })
}

#[cfg(not(test))]
fn agy_save_credentials(state: &Arc<AppState>, req: &Value) -> Value {
    let mut updates: Vec<(&str, Option<String>)> = Vec::new();
    if req.get("clear_api_key").and_then(Value::as_bool) == Some(true) {
        updates.push(("GEMINI_API_KEY", None));
    } else if let Some(k) = req_str(req, "api_key")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        updates.push(("GEMINI_API_KEY", Some(k.to_string())));
    }
    if let Some(raw_acc) = req.get("account").and_then(Value::as_str) {
        let trimmed = raw_acc.trim();
        updates.push((
            "AGY_ACCOUNT",
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            },
        ));
    }
    if let Some(raw_adc) = req.get("adc_path").and_then(Value::as_str) {
        let trimmed = raw_adc.trim();
        updates.push((
            "GOOGLE_APPLICATION_CREDENTIALS",
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            },
        ));
    }
    if updates.is_empty() {
        return json!({
            "ok": false,
            "error": "Aucun champ credential fourni (api_key, account, adc_path, clear_api_key).",
        });
    }

    let pairs: Vec<(&str, Option<&str>)> =
        updates.iter().map(|(k, v)| (*k, v.as_deref())).collect();

    let Some(env_path) = agy_env_file_path() else {
        return json!({"ok": false, "error": "Répertoire utilisateur introuvable."});
    };
    if let Err(e) = upsert_env_file_entries(&env_path, &pairs) {
        return json!({"ok": false, "error": e});
    }

    // Propage aussi dans le `.env` des workspaces swarm-control locaux actifs afin que les
    // agents Antigravity héritent immédiatement des nouvelles credentials.
    let workspaces: Vec<PathBuf> = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .filter_map(detect_server)
            .filter(|m| m.kind == SwarmKind::Instance)
            .filter_map(|m| m.workspace)
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .collect()
    };
    for ws in workspaces {
        let _ = upsert_env_file_entries(&ws.join(".env"), &pairs);
    }

    let updated_keys: Vec<&str> = updates.iter().map(|(k, _)| *k).collect();
    manage::add_log(
        state,
        "info",
        &format!(
            "[swarm] credentials Antigravity mis à jour ({})",
            updated_keys.join(", ")
        ),
    );
    let meta = refresh_antigravity_meta();
    json!({
        "ok": true,
        "updated_keys": updated_keys,
        "antigravity": super::harnesses::attach_update_info("antigravity", meta),
    })
}

fn invalidate_templates_cache(inst_id: &str) {
    if let Ok(mut cache) = templates_cache().lock() {
        cache.remove(inst_id);
    }
}

/// Délais d'un appel `run_control` : `(timeoutMs envoyé à swarm-control, délai du RPC en ms)`.
///
/// Un `wait` envoie **toujours** un `timeoutMs` (15 s par défaut, 1 s à 60 s si demandé) : sans
/// lui, swarm-control attendrait 15 minutes par défaut alors que ce RPC abandonne après le
/// délai demandé + 5 s. Les autres actions gardent un RPC de 15 s.
fn control_timeouts(op: &str, requested: Option<u64>) -> (Option<u64>, u64) {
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

fn cached_list_templates(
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

fn extract_swarm_class(v: &Value) -> Option<String> {
    normalize_swarm_class(v.get("class").and_then(Value::as_str))
}

fn server_tool_accepts_prop(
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

fn agent_class_key(agent_name: &str) -> String {
    format!("agent:{}", agent_name.trim().to_ascii_lowercase())
}

fn set_swarm_class(state: &Arc<AppState>, server_id: &str, cls: Option<&str>) {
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

fn set_agent_class_by_name(state: &Arc<AppState>, agent_name: &str, cls: Option<&str>) {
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

/// Enregistre automatiquement dans MCP Control l'URL HTTP d'un agent résident
/// nouvellement démarré (s'il n'est pas déjà suivi sur ce port).
/// Hôte effectif d'un serveur HTTP (`None` = local/loopback, `Some(ip)` = distant) + drapeau `via_ssh`.
fn server_host_scope(s: &crate::types::Server) -> (Option<String>, bool) {
    match &s.transport {
        Transport::Http { host, .. } => {
            let remote = host
                .as_deref()
                .filter(|h| !h.trim().is_empty() && !crate::is_loopback_bind(h))
                .map(str::to_string);
            (remote, s.via_ssh)
        }
        _ => (None, false),
    }
}

fn instance_host_scope(state: &Arc<AppState>, inst_id: &str) -> (Option<String>, bool) {
    let servers = lockv(&state.servers);
    servers
        .iter()
        .find(|s| s.id == inst_id)
        .map(server_host_scope)
        .unwrap_or((None, false))
}

/// Suivi **automatique** (au simple affichage) : l'URL vient de l'instance, on
/// ne l'accepte que vers la loopback, l'hôte de l'instance ou cette machine.
/// Tout autre hôte demande une action explicite.
fn auto_follow_allowed(state: &Arc<AppState>, inst_id: &str, url: &str) -> bool {
    let Some((host, ..)) = parse_http_url_parts_tls(url) else {
        return false;
    };
    let Some(host) = host else {
        return true;
    };
    if crate::is_loopback_bind(&host) {
        return true;
    }
    let same = |other: &str| other.eq_ignore_ascii_case(&host);
    match instance_host_scope(state, inst_id).0 {
        Some(inst_host) => same(&inst_host),
        None => lockv(&state.allowed_hosts).iter().any(|h| same(h)),
    }
}

fn auto_follow_resident_url(
    state: &Arc<AppState>,
    inst_id: &str,
    url: &str,
    fallback_agent: &str,
    explicit_label: Option<&str>,
    cls: Option<&str>,
) -> Option<String> {
    let (raw_host, port, path, tls) = parse_http_url_parts_tls(url)?;
    let (inst_host, inst_via_ssh) = instance_host_scope(state, inst_id);
    let url_is_local = raw_host
        .as_deref()
        .map(crate::is_loopback_bind)
        .unwrap_or(true);
    let (eff_host, eff_via_ssh) = if url_is_local && inst_host.is_some() {
        (inst_host, inst_via_ssh)
    } else {
        (
            raw_host.filter(|h| !crate::is_loopback_bind(h)),
            inst_via_ssh && url_is_local,
        )
    };
    let existing_id = {
        let servers = lockv(&state.servers);
        servers.iter().find_map(|s| match &s.transport {
            Transport::Http { port: p, .. } if *p == port => {
                let (sh, _) = server_host_scope(s);
                if sh == eff_host {
                    Some(s.id.clone())
                } else {
                    None
                }
            }
            _ => None,
        })
    };
    let expected_label = explicit_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("swarm-{fallback_agent}"));
    if let Some(id) = existing_id {
        if cls.is_some() {
            set_swarm_class(state, &id, cls);
        }
        // Si un autre agent résident a repris ce port, resynchronise le label auto-généré
        // `swarm-<ancien>` vers `swarm-<nouveau>` pour éviter les doublons / faux noms.
        if !fallback_agent.trim().is_empty() {
            let renamed = {
                let mut servers = lockv(&state.servers);
                if let Some(srv) = servers.iter_mut().find(|s| s.id == id) {
                    if srv.label.starts_with("swarm-") && srv.label != expected_label {
                        let prev = std::mem::replace(&mut srv.label, expected_label.clone());
                        Some(prev)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(prev) = renamed {
                manage::save_config(state);
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] port {port} réattribué : '{prev}' → '{expected_label}'"),
                );
            }
        }
        return Some(id);
    }
    let label = expected_label;
    let mut add_req = json!({
        "action": "add",
        "label": label,
        "transport": "http",
        "port": port,
        "path": path,
        "tls": tls,
    });
    if let Some(h) = eff_host {
        add_req["host"] = json!(h);
        if eff_via_ssh {
            add_req["via_ssh"] = json!(true);
        }
    }
    let added = manage::handle_action(state, &add_req.to_string());
    if added.get("ok").and_then(Value::as_bool) == Some(true) {
        let fid = added
            .get("id")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        if let Some(ref id) = fid {
            if cls.is_some() {
                set_swarm_class(state, id, cls);
            }
        }
        fid
    } else {
        None
    }
}

fn req_str<'a>(req: &'a Value, key: &str) -> Option<&'a str> {
    req.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Runners natifs de swarm-control : les seuls qui ont un profil d'agent
/// (`create_agent`, résidence, pairs injectés).
pub(crate) const NATIVE_RUNNERS: &[&str] = &[
    "claude",
    "hermes",
    "antigravity",
    "autoclaw",
    "opencode",
    "grokbot",
];

/// Règle de nom d'un runner de `run_agent` (swarm-control 0.4.0, docs/RUNNERS.md) :
/// `[a-z0-9][a-z0-9_-]*`. Refuse donc la chaîne vide, les majuscules, `/`, `\` et `..`
/// (le nom d'un runner du workspace devient un nom de fichier `runners/<nom>.json`).
/// L'existence du runner n'est pas vérifiée ici : c'est l'instance qui tranche, et
/// son erreur est relayée telle quelle (instance 0.2.x / 0.3.0 comprise).
pub(crate) fn validate_runner_name(runner: &str) -> Result<(), String> {
    let mut chars = runner.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest_ok =
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(format!(
            "runner invalide « {runner} » : attendu [a-z0-9][a-z0-9_-]* (ex. claude, gemini, faux)"
        ))
    }
}

fn server_url_str(transport: &Transport, bound_host: Option<&str>) -> Option<String> {
    match transport {
        Transport::Http {
            host,
            port,
            path,
            tls,
            ..
        } => {
            let h = bound_host.or(host.as_deref()).unwrap_or("127.0.0.1");
            let p = if path.starts_with('/') {
                path.as_str()
            } else {
                "/mcp"
            };
            let scheme = if *tls { "https" } else { "http" };
            Some(format!("{scheme}://{h}:{port}{p}"))
        }
        Transport::Stdio { .. } => None,
    }
}

fn parse_http_url_parts_tls(url: &str) -> Option<(Option<String>, u16, String, bool)> {
    let trimmed = url.trim();
    let (tls, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else {
        let r = trimmed.strip_prefix("http://")?;
        (false, r)
    };
    let (hostport, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/mcp"),
    };
    let (host, port_s) = hostport.rsplit_once(':')?;
    let port = port_s.parse::<u16>().ok()?;
    let h = if crate::is_loopback_bind(host) {
        None
    } else {
        Some(host.to_string())
    };
    Some((h, port, path.to_string(), tls))
}

fn call_and_unwrap(
    state: &Arc<AppState>,
    server_id: &str,
    tool: &str,
    args: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    let (raw, elapsed_ms) = call_server_mcp(state, server_id, tool, args, timeout_ms)?;
    let data = unwrap_tool_json(&raw)?;
    Ok((data, elapsed_ms))
}

/// Applique la réponse de `agent_resident {action:"list"}` (swarm-control 0.3.0+,
/// `{count, residents:[{name, runner, class, instance, url}]}`) aux agents de
/// `list_agents {details:true}` : elle fait foi pour le champ `resident`
/// (`{instance, url}`, même forme que list_agents) d'un agent de même nom et runner.
/// Un agent absent de la liste n'est plus résident ; `class` ne comble qu'un manque.
fn merge_resident_list(agents: &mut [Value], list: &Value) {
    let Some(residents) = list.get("residents").and_then(Value::as_array) else {
        return;
    };
    for agent in agents.iter_mut() {
        let Some(obj) = agent.as_object_mut() else {
            continue;
        };
        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
        let runner = obj.get("runner").and_then(Value::as_str);
        let hit = residents.iter().find(|r| {
            r.get("name").and_then(Value::as_str) == Some(name)
                && (runner.is_none() || r.get("runner").and_then(Value::as_str) == runner)
        });
        match hit {
            Some(r) => {
                obj.insert(
                    "resident".into(),
                    json!({
                        "instance": r.get("instance").cloned().unwrap_or(Value::Null),
                        "url": r.get("url").cloned().unwrap_or(Value::Null),
                    }),
                );
                let missing_class = obj
                    .get("class")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty);
                if missing_class {
                    if let Some(c) = r.get("class").and_then(Value::as_str) {
                        obj.insert("class".into(), json!(c));
                    }
                }
            }
            None => {
                obj.remove("resident");
            }
        }
    }
}

/// (date de compilation en secondes Unix, ligne `--version`) d'un binaire d'agent.
type BinInfo = crate::probe::BinaryInfo;

/// Durée de vie du cache des sondes de binaires (un exec SSH par instance au plus).
const BINARY_INFO_TTL: std::time::Duration = std::time::Duration::from_secs(120);

/// Cache par instance : instant de la sonde, chemins demandés, résultats.
type BinCache = HashMap<String, (Instant, Vec<String>, HashMap<String, BinInfo>)>;

fn binary_info_cache() -> &'static Mutex<BinCache> {
    static C: OnceLock<Mutex<BinCache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Oublie la sonde d'une instance (après un rebuild : la date doit suivre).
fn invalidate_binary_info(inst_id: &str) {
    if let Ok(mut c) = binary_info_cache().lock() {
        c.remove(inst_id);
    }
}

/// Date de compilation et version des binaires dédiés des agents d'une instance
/// (`executable` de `list_agents`), sur la machine de l'instance : fichiers locaux,
/// ou un seul exec SSH pour tous les chemins. Mis en cache [`BINARY_INFO_TTL`].
fn agent_binaries_info(
    state: &Arc<AppState>,
    inst_id: &str,
    via_ssh: bool,
    mut paths: Vec<String>,
) -> HashMap<String, BinInfo> {
    paths.sort();
    paths.dedup();
    if let Ok(c) = binary_info_cache().lock() {
        if let Some((at, p, map)) = c.get(inst_id) {
            if at.elapsed() < BINARY_INFO_TTL && *p == paths {
                return map.clone();
            }
        }
    }
    let map: HashMap<String, BinInfo> = if via_ssh {
        match manage::ssh_server_context(state, inst_id) {
            Some((sh, _, _, os)) => crate::probe::ssh_binaries_info(
                &crate::probe::SshTarget::from_host(&sh),
                os.as_deref(),
                &paths,
            )
            .unwrap_or_default(),
            None => HashMap::new(),
        }
    } else {
        paths
            .iter()
            .filter_map(|p| crate::probe::local_binary_info(p).map(|i| (p.clone(), i)))
            .collect()
    };
    if let Ok(mut c) = binary_info_cache().lock() {
        c.insert(inst_id.to_string(), (Instant::now(), paths, map.clone()));
    }
    map
}

/// Ajoute `binary_built_at` / `binary_version` aux agents compilés d'une instance.
fn enrich_agents_binaries(state: &Arc<AppState>, inst_id: &str, via_ssh: bool, agents: &mut Value) {
    let Some(arr) = agents.as_array_mut() else {
        return;
    };
    let paths: Vec<String> = arr
        .iter()
        .filter_map(|a| a.get("executable").and_then(Value::as_str))
        .filter(|p| !p.trim().is_empty())
        .map(String::from)
        .collect();
    if paths.is_empty() {
        return;
    }
    let info = agent_binaries_info(state, inst_id, via_ssh, paths);
    for a in arr {
        let Some(p) = a
            .get("executable")
            .and_then(Value::as_str)
            .map(String::from)
        else {
            continue;
        };
        if let (Some((mtime, ver)), Some(obj)) = (info.get(&p), a.as_object_mut()) {
            obj.insert("binary_built_at".into(), json!(mtime));
            obj.insert("binary_version".into(), json!(ver));
        }
    }
}

/// Nom d'agent sûr pour une ligne de commande (`[A-Za-z0-9_-]`, 1..=64).
fn agent_name_safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Workspace passé à une commande swarm-control (`-w X`, `--workspace X`, `--workspace=X`).
fn workspace_from_args(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-w" || a == "--workspace" {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix("--workspace=") {
            return Some(v.to_string());
        }
    }
    None
}

/// Arguments de `swarm-control [-w WS] build AGENT`.
fn build_args(workspace: Option<&str>, agent: &str) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|w| !w.is_empty()) {
        args.push("--workspace".to_string());
        args.push(ws.to_string());
    }
    args.push("build".to_string());
    args.push(agent.to_string());
    args
}

/// Déduit le workspace depuis le chemin d'un binaire compilé (`<ws>/bin/<agent>`).
fn workspace_from_executable(exe: Option<&str>) -> Option<String> {
    let raw = exe?.trim();
    if raw.is_empty() {
        return None;
    }
    let sep = if raw.contains('\\') && !raw.contains('/') {
        '\\'
    } else {
        '/'
    };
    let trimmed = raw.trim_end_matches(['/', '\\']);
    let (dir, _) = trimmed.rsplit_once(sep)?;
    let (ws, bin_dir) = dir.rsplit_once(sep)?;
    if bin_dir.eq_ignore_ascii_case("bin") && !ws.is_empty() {
        Some(ws.to_string())
    } else {
        None
    }
}

/// Chemin du journal de compilation `logs/build-<agent>.log`.
fn build_log_path(workspace: Option<&str>, agent: &str, is_win: bool) -> String {
    if let Some(ws) = workspace.map(str::trim).filter(|w| !w.is_empty()) {
        let sep = if is_win || (ws.contains('\\') && !ws.contains('/')) {
            '\\'
        } else {
            '/'
        };
        let base = ws.trim_end_matches(['/', '\\']);
        format!("{base}{sep}logs{sep}build-{agent}.log")
    } else if is_win {
        format!("logs\\build-{agent}.log")
    } else {
        format!("/tmp/mcc-build-{agent}.log")
    }
}

/// Script POSIX de rebuild distant : expose `~/.cargo/bin` (absent du PATH SSH
/// non-interactif), capture stdout/stderr dans le journal, renomme l'ancien
/// binaire (`.old`) pour éviter ETXTBSY et le restaure en cas d'échec.
const UNIX_REBUILD_SCRIPT: &str = "\
bin=\"$1\"; shift; log=\"$1\"; shift; exe=\"$1\"; shift; \
export PATH=\"$HOME/.cargo/bin:$HOME/.local/bin:/usr/local/cargo/bin:/usr/local/bin:$PATH\"; \
[ -f \"$HOME/.cargo/env\" ] && . \"$HOME/.cargo/env\"; \
mkdir -p \"$(dirname \"$log\")\" 2>/dev/null || true; \
{ echo \"=== [$(date -Iseconds 2>/dev/null || date)] rebuild: $exe $* ===\"; \
  [ -n \"$bin\" ] && [ -f \"$bin\" ] && mv -f \"$bin\" \"$bin.old\"; \
  if \"$exe\" \"$@\"; then \
    [ -n \"$bin\" ] && rm -f \"$bin.old\"; \
    echo \"=== BUILD OK ===\"; \
  else \
    rc=$?; \
    [ -n \"$bin\" ] && [ ! -f \"$bin\" ] && [ -f \"$bin.old\" ] && mv -f \"$bin.old\" \"$bin\"; \
    echo \"=== BUILD FAILED (exit $rc) ===\"; \
    exit $rc; \
  fi; \
} >>\"$log\" 2>&1";

/// Lance en arrière-plan `swarm-control build <agent>` sur la machine de l'instance
/// (régénère le crate à la version de l'instance puis recompile le binaire dédié ;
/// journal dans `<ws>/logs/build-<agent>.log`). Sous Linux, l'ancien binaire est
/// d'abord renommé (`.old`) : un binaire en cours d'exécution ne peut pas être écrasé
/// (ETXTBSY), et il est restauré si la compilation échoue.
fn rebuild_agent(state: &Arc<AppState>, inst_id: &str, agent: &str) -> Result<Value, String> {
    if !agent_name_safe(agent) {
        return Err(format!("nom d'agent invalide : {agent}"));
    }
    let (via_ssh, start_cmd, detected_ws) = {
        let servers = lockv(&state.servers);
        let s = servers
            .iter()
            .find(|s| s.id == inst_id)
            .ok_or_else(|| "instance Swarm-control inconnue".to_string())?;
        let ws = detect_server(s).and_then(|m| m.workspace);
        (s.via_ssh, s.start_cmd.clone(), ws)
    };
    // Chemin du binaire de l'agent, connu par le dernier list_agents de l'instance.
    let agent_exe: Option<String> = last_agents_cache().lock().ok().and_then(|c| {
        c.get(inst_id).and_then(|arr| {
            arr.iter()
                .find(|a| a.get("name").and_then(Value::as_str) == Some(agent))
                .and_then(|a| a.get("executable").and_then(Value::as_str))
                .map(String::from)
        })
    });
    let inferred_ws = workspace_from_executable(agent_exe.as_deref());
    if via_ssh {
        let (sh, port, _, os) = manage::ssh_server_context(state, inst_id)
            .ok_or("machine SSH non enregistrée — réenregistre-la dans Machines")?;
        let target = crate::probe::SshTarget::from_host(&sh);
        let proc_info = crate::probe::ssh_inspect_port_process(&target, os.as_deref(), port)?;
        let workspace = workspace_from_args(&proc_info.args)
            .or(detected_ws)
            .or(inferred_ws);
        let args = build_args(workspace.as_deref(), agent);
        let is_win = os
            .as_deref()
            .is_some_and(|o| o.to_ascii_lowercase().contains("win"));
        let log_path = build_log_path(workspace.as_deref(), agent, is_win);
        let cmd = if is_win {
            crate::types::StartCmd {
                program: proc_info.exe.clone(),
                args,
                workdir: proc_info.cwd.clone(),
                env: Vec::new(),
            }
        } else {
            // sh -c '...' : chemins passés en arguments positionnels, jamais
            // interpolés dans le script.
            let mut sh_args = vec![
                "-c".to_string(),
                UNIX_REBUILD_SCRIPT.to_string(),
                "mcc-rebuild".to_string(),
                agent_exe.clone().unwrap_or_default(),
                log_path.clone(),
                proc_info.exe.clone(),
            ];
            sh_args.extend(args);
            crate::types::StartCmd {
                program: "sh".to_string(),
                args: sh_args,
                workdir: proc_info.cwd.clone(),
                env: Vec::new(),
            }
        };
        let pid = crate::probe::ssh_spawn_remote(&target, os.as_deref(), &cmd)?;
        invalidate_binary_info(inst_id);
        manage::add_log(
            state,
            "info",
            &format!(
                "[swarm] rebuild '{agent}' lancé sur {} ({}, log: {log_path})",
                sh.ip, proc_info.exe
            ),
        );
        return Ok(json!({
            "ok": true,
            "pid": pid,
            "host": sh.ip,
            "workspace": workspace,
            "log_path": log_path
        }));
    }
    let sc = start_cmd.ok_or(
        "instance locale non lancée par MCP Control : lancez `swarm-control build <agent>` à la main",
    )?;
    let workspace = workspace_from_args(&sc.args)
        .or(detected_ws)
        .or(inferred_ws);
    let args = build_args(workspace.as_deref(), agent);
    let log_path = build_log_path(workspace.as_deref(), agent, cfg!(windows));
    crate::probe::spawn_process(&sc.program, &args, sc.workdir.as_deref(), &sc.env)?;
    invalidate_binary_info(inst_id);
    manage::add_log(
        state,
        "info",
        &format!("[swarm] rebuild '{agent}' lancé en local ({})", sc.program),
    );
    Ok(json!({"ok": true, "workspace": workspace, "log_path": log_path}))
}

fn build_overview(state: &Arc<AppState>) -> Value {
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

    json!({
        "ok": true,
        "auto_followed": auto_followed.load(std::sync::atomic::Ordering::Relaxed),
        "instances": instances_json,
        "residents": residents_json,
        "announcements": announcements,
        "jobs": jobs::list_jobs(state),
        "mcp_targets": mcp_targets,
        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
        "autoclaw": super::harnesses::attach_update_info("autoclaw", super::autoclaw::probe_meta()),
        "hermes": super::harnesses::probe_hermes_meta(),
        "claude": super::harnesses::probe_claude_meta(),
        "opencode": super::harnesses::probe_opencode_meta(),
        "grokbot": super::harnesses::probe_grokbot_meta(),
    })
}

pub fn handle_swarm_action(state: &Arc<AppState>, action: &str, req: &Value) -> Option<Value> {
    let out = match action {
        "swarm_overview" => build_overview(state),

        "swarm_refresh_antigravity" => json!({
            "ok": true,
            "antigravity": super::harnesses::attach_update_info("antigravity", refresh_antigravity_meta()),
        }),

        "swarm_harness_action" => {
            // Cible distante SSH : transfère l'action complète vers le moteur `mcp-control`
            // de l'hôte distant afin de lire SES propres versions, profils et identifiants.
            if let Some(remote_host) = req_str(req, "host")
                .map(str::trim)
                .filter(|h| !h.is_empty() && *h != "local" && !crate::is_loopback_bind(h))
            {
                #[cfg(not(test))]
                {
                    return Some(crate::manage::ssh_remote_action(state, remote_host, req));
                }
                #[cfg(test)]
                {
                    return Some(json!({
                        "ok": true,
                        "host": remote_host,
                        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                        "autoclaw": super::harnesses::attach_update_info("autoclaw", super::autoclaw::probe_meta()),
                        "hermes": super::harnesses::probe_hermes_meta(),
                        "claude": super::harnesses::probe_claude_meta(),
                        "opencode": super::harnesses::probe_opencode_meta(),
                        "grokbot": super::harnesses::probe_grokbot_meta(),
                    }));
                }
            }
            let op = req_str(req, "op").unwrap_or("refresh").to_ascii_lowercase();
            let harness = req_str(req, "harness")
                .unwrap_or("all")
                .to_ascii_lowercase();
            match op.as_str() {
                "refresh" => {
                    if harness == "all" || harness == "antigravity" {
                        let _ = refresh_antigravity_meta();
                    }
                    super::harnesses::invalidate_cache(&harness);
                    json!({
                        "ok": true,
                        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                        "autoclaw": super::harnesses::attach_update_info("autoclaw", super::autoclaw::probe_meta()),
                        "hermes": super::harnesses::probe_hermes_meta(),
                        "claude": super::harnesses::probe_claude_meta(),
                        "opencode": super::harnesses::probe_opencode_meta(),
                        "grokbot": super::harnesses::probe_grokbot_meta(),
                    })
                }
                "check_update" => {
                    let targets: Vec<&str> = if harness == "all" {
                        vec![
                            "autoclaw",
                            "hermes",
                            "antigravity",
                            "claude",
                            "opencode",
                            "grokbot",
                        ]
                    } else {
                        vec![harness.as_str()]
                    };
                    let mut results = Map::new();
                    for h in targets {
                        let meta = match h {
                            "autoclaw" => super::autoclaw::probe_meta(),
                            "hermes" => super::harnesses::probe_hermes_meta(),
                            "antigravity" => probe_antigravity_meta(),
                            "claude" => super::harnesses::probe_claude_meta(),
                            "opencode" => super::harnesses::probe_opencode_meta(),
                            "grokbot" => super::harnesses::probe_grokbot_meta(),
                            _ => continue,
                        };
                        let cur = meta.get("version").and_then(Value::as_str);
                        results.insert(h.into(), super::harnesses::check_harness_update(h, cur));
                    }
                    json!({
                        "ok": true,
                        "results": results,
                        "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                        "autoclaw": super::harnesses::attach_update_info("autoclaw", super::autoclaw::probe_meta()),
                        "hermes": super::harnesses::probe_hermes_meta(),
                        "claude": super::harnesses::probe_claude_meta(),
                        "opencode": super::harnesses::probe_opencode_meta(),
                        "grokbot": super::harnesses::probe_grokbot_meta(),
                    })
                }
                "install" | "update" => {
                    let verb = if op == "install" {
                        "installation"
                    } else {
                        "mise à jour"
                    };
                    manage::add_log(
                        state,
                        "info",
                        &format!("[swarm] {verb} du harnais {harness}"),
                    );
                    match super::harnesses::run_harness_update(&harness) {
                        Ok(data) => {
                            if harness == "antigravity" {
                                let _ = refresh_antigravity_meta();
                            }
                            json!({
                                "ok": true,
                                "data": data,
                                "antigravity": super::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
                                "autoclaw": super::harnesses::attach_update_info("autoclaw", super::autoclaw::probe_meta()),
                                "hermes": super::harnesses::probe_hermes_meta(),
                                "claude": super::harnesses::probe_claude_meta(),
                                "opencode": super::harnesses::probe_opencode_meta(),
                                "grokbot": super::harnesses::probe_grokbot_meta(),
                            })
                        }
                        Err(e) => json!({"ok": false, "error": e}),
                    }
                }
                "agy_login" => {
                    let account = req_str(req, "account");
                    manage::add_log(
                        state,
                        "info",
                        "[swarm] lancement connexion Antigravity (agy)",
                    );
                    agy_launch_login(account)
                }
                "agy_logout" => {
                    manage::add_log(state, "info", "[swarm] déconnexion Antigravity (agy)");
                    agy_perform_logout()
                }
                "agy_set_credentials" => agy_save_credentials(state, req),
                "harness_login_start" => {
                    manage::add_log(
                        state,
                        "info",
                        &format!("[swarm] démarrage connexion OAuth ({harness})"),
                    );
                    super::login::start_harness_login(state, &harness, req)
                }
                "harness_login_poll" => {
                    let Some(sid) = req_str(req, "session_id") else {
                        return Some(json!({"ok": false, "error": "session_id manquant"}));
                    };
                    let mut res = super::login::poll_harness_login(sid);
                    if res.get("status").and_then(Value::as_str) == Some("completed") {
                        let h = res
                            .get("harness")
                            .and_then(Value::as_str)
                            .unwrap_or(&harness)
                            .to_string();
                        if h == "antigravity" {
                            let _ = refresh_antigravity_meta();
                        }
                        super::harnesses::invalidate_cache(&h);
                        if let Some(obj) = res.as_object_mut() {
                            obj.insert(
                                "antigravity".into(),
                                super::harnesses::attach_update_info(
                                    "antigravity",
                                    probe_antigravity_meta(),
                                ),
                            );
                            obj.insert("claude".into(), super::harnesses::probe_claude_meta());
                            obj.insert(
                                "autoclaw".into(),
                                super::harnesses::attach_update_info(
                                    "autoclaw",
                                    super::autoclaw::probe_meta(),
                                ),
                            );
                        }
                    }
                    res
                }
                "harness_login_code" => {
                    let Some(sid) = req_str(req, "session_id") else {
                        return Some(json!({"ok": false, "error": "session_id manquant"}));
                    };
                    let Some(code) = req_str(req, "code") else {
                        return Some(json!({"ok": false, "error": "code OAuth manquant"}));
                    };
                    let mut res = super::login::submit_harness_login_code(sid, code);
                    if res.get("status").and_then(Value::as_str) == Some("completed") {
                        let h = res
                            .get("harness")
                            .and_then(Value::as_str)
                            .unwrap_or(&harness)
                            .to_string();
                        if h == "antigravity" {
                            let _ = refresh_antigravity_meta();
                        }
                        super::harnesses::invalidate_cache(&h);
                        if let Some(obj) = res.as_object_mut() {
                            obj.insert(
                                "antigravity".into(),
                                super::harnesses::attach_update_info(
                                    "antigravity",
                                    probe_antigravity_meta(),
                                ),
                            );
                            obj.insert("claude".into(), super::harnesses::probe_claude_meta());
                            obj.insert(
                                "autoclaw".into(),
                                super::harnesses::attach_update_info(
                                    "autoclaw",
                                    super::autoclaw::probe_meta(),
                                ),
                            );
                        }
                    }
                    res
                }
                "harness_login_cancel" => {
                    let Some(sid) = req_str(req, "session_id") else {
                        return Some(json!({"ok": false, "error": "session_id manquant"}));
                    };
                    super::login::cancel_harness_login(sid)
                }
                "harness_logout" => {
                    manage::add_log(
                        state,
                        "info",
                        &format!("[swarm] déconnexion compte ({harness})"),
                    );
                    let mut res = super::login::logout_harness(state, &harness, req);
                    if harness == "antigravity" {
                        let _ = refresh_antigravity_meta();
                    }
                    super::harnesses::invalidate_cache(&harness);
                    if let Some(obj) = res.as_object_mut() {
                        obj.insert(
                            "antigravity".into(),
                            super::harnesses::attach_update_info(
                                "antigravity",
                                probe_antigravity_meta(),
                            ),
                        );
                        obj.insert("claude".into(), super::harnesses::probe_claude_meta());
                        obj.insert(
                            "autoclaw".into(),
                            super::harnesses::attach_update_info(
                                "autoclaw",
                                super::autoclaw::probe_meta(),
                            ),
                        );
                    }
                    res
                }
                other => {
                    json!({"ok": false, "error": format!("op inconnue '{other}' (refresh | check_update | update | agy_login | agy_logout | agy_set_credentials | harness_login_start | harness_login_poll | harness_login_code | harness_login_cancel | harness_logout)")})
                }
            }
        }

        "swarm_create_agent" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let prompt = req_str(req, "prompt");
            let template = req_str(req, "template");
            if prompt.is_none() && template.is_none() {
                return Some(json!({"ok": false, "error": "prompt ou template requis"}));
            }
            // Un runner générique (gemini, opencode, runners/<nom>.json…) n'a ni profil,
            // ni résidence, ni pairs : swarm-control refuse d'en créer l'agent. On le dit
            // ici, avant l'appel, plutôt que de laisser remonter son refus.
            if let Some(r) = req_str(req, "runner") {
                if !NATIVE_RUNNERS.contains(&r) {
                    return Some(json!({
                        "ok": false,
                        "error": format!(
                            "runner « {r} » : create_agent n'accepte que les runners natifs \
                             (claude, hermes, antigravity, autoclaw) ; un runner générique \
                             se lance par run_agent, sans profil ni résidence"
                        )
                    }));
                }
            }
            let wanted_class = normalize_swarm_class(req_str(req, "class"));
            let mut args = Map::new();
            args.insert("name".into(), json!(name));
            if let Some(p) = prompt {
                args.insert("prompt".into(), json!(p));
            }
            if let Some(t) = template {
                args.insert("template".into(), json!(t));
            }
            let create_tool = tools::name(state, inst, Tool::CreateAgent);
            let req_runner = req_str(req, "runner");
            let is_autoclaw_req = req_runner == Some("autoclaw");
            let wanted_resident = !is_autoclaw_req
                && req
                    .get("resident")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let mut agy_env = Map::new();
            for (req_k, env_k) in [
                ("agyEffort", "AGY_EFFORT"),
                ("agyMode", "AGY_MODE"),
                ("agyAccount", "AGY_ACCOUNT"),
                ("agyAgent", "AGY_AGENT"),
                ("agyProject", "AGY_PROJECT"),
                ("agyPrintTimeout", "AGY_PRINT_TIMEOUT"),
                ("agyJsonSchema", "AGY_JSON_SCHEMA"),
                ("agyAddDirs", "AGY_ADD_DIRS"),
            ] {
                if let Some(v) = req_str(req, req_k) {
                    agy_env.insert(env_k.into(), json!(v));
                }
            }
            if req.get("agySandbox").and_then(Value::as_bool) == Some(true) {
                agy_env.insert("AGY_SANDBOX".into(), json!("1"));
            }
            if req.get("agySkipPermissions").and_then(Value::as_bool) == Some(false) {
                agy_env.insert("AGY_SKIP_PERMISSIONS".into(), json!("0"));
            }
            if req.get("agyDisableSlash").and_then(Value::as_bool) == Some(true) {
                agy_env.insert("AGY_DISABLE_SLASH_COMMANDS".into(), json!("1"));
            }
            if req.get("agyRemoteAgent").and_then(Value::as_bool) == Some(true) {
                agy_env.insert("AGY_REMOTE_AGENT".into(), json!("1"));
            }
            if req.get("agyRemoteControl").and_then(Value::as_bool) == Some(true) {
                agy_env.insert("AGY_REMOTE_CONTROL".into(), json!("1"));
            }
            let mut oc_env = Map::new();
            for (req_k, env_k) in [
                ("ocVariant", "OPENCODE_VARIANT"),
                ("ocAgent", "OPENCODE_AGENT"),
                ("ocFallbackModels", "OPENCODE_FALLBACK_MODELS"),
                ("ocAttach", "OPENCODE_ATTACH"),
                ("ocTitle", "OPENCODE_TITLE"),
            ] {
                if let Some(v) = req_str(req, req_k) {
                    oc_env.insert(env_k.into(), json!(v));
                }
            }
            if req.get("ocAutoApprove").and_then(Value::as_bool) == Some(false) {
                oc_env.insert("OPENCODE_AUTO_APPROVE".into(), json!("0"));
            }
            let has_post_create_cfg = req_str(req, "skill").is_some()
                || ((req_runner.is_none() || req_runner == Some("antigravity"))
                    && !agy_env.is_empty())
                || (req_runner == Some("opencode") && !oc_env.is_empty());
            let defer_resident = wanted_resident && has_post_create_cfg;

            for k in [
                "runner",
                "model",
                "provider",
                "copyEnvFrom",
                "cloneFrom",
                "config",
            ] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            if let Some(am) = req_str(req, "authMode") {
                if server_tool_accepts_prop(state, inst, create_tool, "authMode") {
                    args.insert("authMode".into(), json!(am));
                }
            }
            if is_autoclaw_req {
                args.insert("resident".into(), json!(false));
            } else {
                for k in ["resident", "executable", "unit"] {
                    if let Some(b) = req.get(k).and_then(Value::as_bool) {
                        let val = if k == "resident" && defer_resident {
                            false
                        } else {
                            b
                        };
                        args.insert(k.into(), json!(val));
                    }
                }
            }
            // Envoyer `class` uniquement si l'instance cible l'accepte dans son schéma `.strict()`.
            if let Some(ref cls) = wanted_class {
                if server_tool_accepts_prop(state, inst, create_tool, "class") {
                    args.insert("class".into(), json!(cls));
                }
            }
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {create_tool} '{name}' sur {inst}"),
            );
            match call_and_unwrap(state, inst, create_tool, Value::Object(args), 25_000) {
                Ok((mut data, elapsed_ms)) => {
                    invalidate_templates_cache(inst);
                    let runner_owned = req_runner
                        .map(String::from)
                        .or_else(|| data.get("runner").and_then(Value::as_str).map(String::from));
                    let runner_str = runner_owned.as_deref();
                    let req_config = req_str(req, "config");
                    let cfg_tool = tools::name(state, inst, Tool::ConfigSet);
                    if let Some(skill_md) = req_str(req, "skill") {
                        let mut cfg_args = Map::new();
                        if cfg_tool == tools::AGENT_CONFIG {
                            cfg_args.insert("action".into(), json!("set"));
                        }
                        cfg_args.insert("name".into(), json!(name));
                        if let Some(r) = runner_str {
                            cfg_args.insert("runner".into(), json!(r));
                        }
                        if let Some(c) = req_config {
                            cfg_args.insert("config".into(), json!(c));
                        }
                        cfg_args.insert("file".into(), json!("skill.md"));
                        cfg_args.insert("content".into(), json!(skill_md));
                        if let Err(e) =
                            call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                        {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("skillError".into(), json!(e));
                            }
                        }
                    }
                    if runner_str == Some("antigravity") && !agy_env.is_empty() {
                        let mut cfg_args = Map::new();
                        if cfg_tool == tools::AGENT_CONFIG {
                            cfg_args.insert("action".into(), json!("set"));
                        }
                        cfg_args.insert("name".into(), json!(name));
                        cfg_args.insert("runner".into(), json!("antigravity"));
                        if let Some(c) = req_config {
                            cfg_args.insert("config".into(), json!(c));
                        }
                        cfg_args.insert("env".into(), Value::Object(agy_env));
                        if let Err(e) =
                            call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                        {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("profileError".into(), json!(e));
                            }
                        }
                    }
                    if runner_str == Some("opencode") && !oc_env.is_empty() {
                        let mut cfg_args = Map::new();
                        if cfg_tool == tools::AGENT_CONFIG {
                            cfg_args.insert("action".into(), json!("set"));
                        }
                        cfg_args.insert("name".into(), json!(name));
                        cfg_args.insert("runner".into(), json!("opencode"));
                        if let Some(c) = req_config {
                            cfg_args.insert("config".into(), json!(c));
                        }
                        cfg_args.insert("env".into(), Value::Object(oc_env));
                        if let Err(e) =
                            call_and_unwrap(state, inst, cfg_tool, Value::Object(cfg_args), 10_000)
                        {
                            if let Some(obj) = data.as_object_mut() {
                                obj.insert("profileError".into(), json!(e));
                            }
                        }
                    }
                    if runner_str == Some("autoclaw") {
                        if let Some(ac_mode) = req_str(req, "autoclawMode") {
                            let mut cfg_args = Map::new();
                            if cfg_tool == tools::AGENT_CONFIG {
                                cfg_args.insert("action".into(), json!("set"));
                            }
                            cfg_args.insert("name".into(), json!(name));
                            cfg_args.insert("runner".into(), json!("autoclaw"));
                            if let Some(c) = req_config {
                                cfg_args.insert("config".into(), json!(c));
                            }
                            cfg_args.insert("mode".into(), json!(ac_mode));
                            if let Err(e) = call_and_unwrap(
                                state,
                                inst,
                                cfg_tool,
                                Value::Object(cfg_args),
                                10_000,
                            ) {
                                if let Some(obj) = data.as_object_mut() {
                                    obj.insert("profileError".into(), json!(e));
                                }
                            }
                        }
                        super::autoclaw::invalidate_cache();
                    }
                    if defer_resident {
                        let res_tool = tools::name(state, inst, Tool::ResidentStart);
                        let mut res_args = Map::new();
                        if res_tool == tools::AGENT_RESIDENT {
                            res_args.insert("action".into(), json!("start"));
                        }
                        res_args.insert("name".into(), json!(name));
                        if let Some(r) = runner_str {
                            res_args.insert("runner".into(), json!(r));
                        }
                        if let Some(c) = req_config {
                            res_args.insert("config".into(), json!(c));
                        }
                        match call_and_unwrap(
                            state,
                            inst,
                            res_tool,
                            Value::Object(res_args),
                            20_000,
                        ) {
                            Ok((res_data, _)) => {
                                if let Some(obj) = data.as_object_mut() {
                                    obj.insert("resident".into(), res_data);
                                }
                            }
                            Err(e) => {
                                if let Some(obj) = data.as_object_mut() {
                                    obj.insert("residentError".into(), json!(e));
                                }
                            }
                        }
                    }
                    let effective_cls = wanted_class.or_else(|| {
                        normalize_swarm_class(
                            data.get("class")
                                .or_else(|| data.get("template").and_then(|t| t.get("class")))
                                .and_then(Value::as_str),
                        )
                    });
                    if let Some(ref cls) = effective_cls {
                        set_agent_class_by_name(state, name, Some(cls));
                    }
                    let followed_id = data.get("resident").and_then(|r| {
                        let url = r.get("url")?.as_str()?;
                        let lbl = r.get("name").and_then(Value::as_str);
                        auto_follow_resident_url(
                            state,
                            inst,
                            url,
                            name,
                            lbl,
                            effective_cls.as_deref(),
                        )
                    });
                    json!({
                        "ok": true,
                        "data": data,
                        "elapsed_ms": elapsed_ms,
                        "followed_id": followed_id,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_delete_agent" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let mut args = Map::new();
            args.insert("name".into(), json!(name));
            for k in ["runner", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            let del_tool = tools::name(state, inst, Tool::DeleteAgent);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {del_tool} '{name}' sur {inst}"),
            );
            let first = call_and_unwrap(state, inst, del_tool, Value::Object(args.clone()), 15_000);
            let outcome = match first {
                Err(ref e)
                    if e.contains("résident")
                        || e.contains(tools::AGENT_RESIDENT)
                        || e.contains(tools::AGENT_STOP) =>
                {
                    let stop_tool = tools::name(state, inst, Tool::ResidentStop);
                    let mut stop_args = args.clone();
                    if stop_tool == tools::AGENT_RESIDENT {
                        stop_args.insert("action".into(), json!("stop"));
                    }
                    let _ =
                        call_and_unwrap(state, inst, stop_tool, Value::Object(stop_args), 15_000);
                    call_and_unwrap(state, inst, del_tool, Value::Object(args), 15_000)
                }
                other => other,
            };
            match outcome {
                Ok((data, elapsed_ms)) => {
                    set_agent_class_by_name(state, name, None);
                    // Si un serveur résident suivi sur la MÊME machine correspondait à cet agent supprimé, le retirer proprement.
                    let (inst_host, _) = instance_host_scope(state, inst);
                    let stale_ids: Vec<String> = {
                        let servers = lockv(&state.servers);
                        servers
                            .iter()
                            .filter_map(|s| {
                                let m = detect_server(s)?;
                                let (sh, _) = server_host_scope(s);
                                if sh == inst_host
                                    && m.kind == SwarmKind::Resident
                                    && m.agent
                                        .as_deref()
                                        .is_some_and(|a| a.eq_ignore_ascii_case(name))
                                {
                                    Some(s.id.clone())
                                } else {
                                    None
                                }
                            })
                            .collect()
                    };
                    for sid in &stale_ids {
                        let _ = manage::handle_action(
                            state,
                            &json!({"action": "remove", "id": sid}).to_string(),
                        );
                    }
                    json!({
                        "ok": true,
                        "data": data,
                        "elapsed_ms": elapsed_ms,
                        "removed_residents": stale_ids,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_get_configs" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let cfg_tool = tools::name(state, inst, Tool::ConfigGet);
            let mut args = Map::new();
            if cfg_tool == tools::AGENT_CONFIG {
                args.insert("action".into(), json!("get"));
            }
            args.insert("name".into(), json!(name));
            for k in ["runner", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            match call_and_unwrap(state, inst, cfg_tool, Value::Object(args), 10_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_update_config" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let cfg_tool = tools::name(state, inst, Tool::ConfigSet);
            let mut args = Map::new();
            if cfg_tool == tools::AGENT_CONFIG {
                args.insert("action".into(), json!("set"));
            }
            args.insert("name".into(), json!(name));
            for k in ["runner", "model", "prompt", "mode", "file", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            for k in ["provider", "authMode"] {
                if let Some(v) = req_str(req, k) {
                    if server_tool_accepts_prop(state, inst, cfg_tool, k) {
                        args.insert(k.into(), json!(v));
                    }
                }
            }
            if let Some(v) = req.get("content").and_then(Value::as_str) {
                args.insert("content".into(), json!(v));
            }
            if args.contains_key("file") != args.contains_key("content") {
                return Some(json!({
                    "ok": false,
                    "error": "file et content doivent être fournis ensemble"
                }));
            }
            let class_arg = req.get("class").and_then(Value::as_str);
            if let Some(cls) = class_arg {
                if server_tool_accepts_prop(state, inst, cfg_tool, "class") {
                    args.insert("class".into(), json!(cls));
                }
            }
            if let Some(arr) = req.get("mcpServers").and_then(Value::as_array) {
                args.insert("mcpServers".into(), Value::Array(arr.clone()));
            }
            if let Some(obj) = req.get("env").and_then(Value::as_object) {
                args.insert("env".into(), Value::Object(obj.clone()));
            }
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {cfg_tool} '{name}' sur {inst}"),
            );
            match call_and_unwrap(state, inst, cfg_tool, Value::Object(args), 15_000) {
                Ok((data, elapsed_ms)) => {
                    if let Some(cls) = class_arg {
                        let trimmed = cls.trim();
                        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
                            set_agent_class_by_name(state, name, None);
                        } else if let Some(norm) = normalize_swarm_class(Some(trimmed)) {
                            set_agent_class_by_name(state, name, Some(&norm));
                        }
                    }
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_agent_start" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let res_tool = tools::name(state, inst, Tool::ResidentStart);
            let mut args = Map::new();
            if res_tool == tools::AGENT_RESIDENT {
                args.insert("action".into(), json!("start"));
            }
            args.insert("name".into(), json!(name));
            for k in ["runner", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {res_tool} start '{name}' sur {inst}"),
            );
            match call_and_unwrap(state, inst, res_tool, Value::Object(args), 20_000) {
                Ok((data, elapsed_ms)) => {
                    let saved_cls = snapshot_swarm_classes(state)
                        .get(&agent_class_key(name))
                        .cloned();
                    let followed_id = if req.get("follow").and_then(Value::as_bool).unwrap_or(false)
                    {
                        data.get("url").and_then(Value::as_str).and_then(|url| {
                            auto_follow_resident_url(
                                state,
                                inst,
                                url,
                                name,
                                data.get("name").and_then(Value::as_str),
                                saved_cls.as_deref(),
                            )
                        })
                    } else {
                        None
                    };
                    json!({
                        "ok": true,
                        "data": data,
                        "elapsed_ms": elapsed_ms,
                        "followed_id": followed_id,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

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

        "swarm_agent_stop" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(name) = req_str(req, "name") else {
                return Some(json!({"ok": false, "error": "nom d'agent manquant"}));
            };
            let res_tool = tools::name(state, inst, Tool::ResidentStop);
            let mut args = Map::new();
            if res_tool == tools::AGENT_RESIDENT {
                args.insert("action".into(), json!("stop"));
            }
            args.insert("name".into(), json!(name));
            for k in ["runner", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {res_tool} stop '{name}' sur {inst}"),
            );
            match call_and_unwrap(state, inst, res_tool, Value::Object(args), 15_000) {
                Ok((data, elapsed_ms)) => {
                    let (inst_host, _) = instance_host_scope(state, inst);
                    let matching_ids: Vec<String> = {
                        let servers = lockv(&state.servers);
                        servers
                            .iter()
                            .filter_map(|s| {
                                let m = detect_server(s)?;
                                let (sh, _) = server_host_scope(s);
                                if sh == inst_host
                                    && m.kind == SwarmKind::Resident
                                    && m.agent
                                        .as_deref()
                                        .is_some_and(|a| a.eq_ignore_ascii_case(name))
                                {
                                    Some(s.id.clone())
                                } else {
                                    None
                                }
                            })
                            .collect()
                    };
                    for sid in &matching_ids {
                        let _ = manage::handle_action(
                            state,
                            &json!({"action": "refresh", "id": sid}).to_string(),
                        );
                    }
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_status" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            match call_and_unwrap(state, sid, tools::RES_STATUS, json!({}), 5_000) {
                Ok((data, elapsed_ms)) => {
                    let swarm_class = extract_swarm_class(&data);
                    set_swarm_class(state, sid, swarm_class.as_deref());
                    json!({
                        "ok": true,
                        "data": data,
                        "swarm_class": swarm_class,
                        "elapsed_ms": elapsed_ms,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_stop" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let clear = req
                .get("clearQueue")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] resident stop sur {sid} (clearQueue={clear})"),
            );
            match call_and_unwrap(
                state,
                sid,
                tools::RES_STOP,
                json!({"clearQueue": clear}),
                10_000,
            ) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_ask" => {
            let Some(sid) = req_str(req, "server_id").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let Some(prompt) = req_str(req, "prompt").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "prompt manquant"}));
            };
            let mut args = Map::new();
            args.insert("prompt".into(), json!(prompt));
            args.insert(
                "from".into(),
                json!(req_str(req, "from").unwrap_or("mcp-control")),
            );
            if let Some(m) = req_str(req, "model") {
                args.insert("model".into(), json!(m));
            }
            if let Some(via) = req.get("via").and_then(Value::as_array) {
                args.insert("via".into(), Value::Array(via.clone()));
            }
            let req_timeout = req
                .get("timeoutMs")
                .and_then(Value::as_u64)
                .unwrap_or(180_000)
                .clamp(5_000, 600_000);
            args.insert("timeoutMs".into(), json!(req_timeout));

            let agent_name = {
                let servers = lockv(&state.servers);
                servers
                    .iter()
                    .find(|s| s.id == sid)
                    .and_then(|s| detect_server(s).and_then(|m| m.agent))
            };
            let job_id = jobs::start_job(state, "ask", &sid, agent_name, &prompt);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] ask lancé sur {sid} ({job_id})"),
            );
            let st = Arc::clone(state);
            let jid = job_id.clone();
            let http_timeout = req_timeout.saturating_add(15_000).clamp(30_000, 615_000);
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let res =
                    call_and_unwrap(&st, &sid, tools::RES_ASK, Value::Object(args), http_timeout)
                        .map(|(v, _)| v);
                jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
            });
            json!({"ok": true, "job_id": job_id})
        }

        "swarm_run_agent" => {
            let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(runner) = req_str(req, "runner").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "runner manquant"}));
            };
            if let Err(e) = validate_runner_name(&runner) {
                return Some(json!({"ok": false, "error": e}));
            }
            let Some(prompt) = req_str(req, "prompt").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "prompt manquant"}));
            };
            let background = req
                .get("background")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let verify = req.get("verify").and_then(Value::as_bool).unwrap_or(false);
            if verify && background {
                return Some(json!({
                    "ok": false,
                    "error": "verify:true exige background:false (tour synchrone)"
                }));
            }
            let mut args = Map::new();
            args.insert("runner".into(), json!(runner));
            args.insert("prompt".into(), json!(prompt));
            args.insert("background".into(), json!(background));
            if verify {
                args.insert("verify".into(), json!(true));
            }
            for k in [
                "agentName",
                "archetype",
                "provider",
                "model",
                "path",
                "sessionId",
                "config",
            ] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            if let Some(ar) = req.get("autoResume").and_then(Value::as_bool) {
                args.insert("autoResume".into(), json!(ar));
            }
            let req_timeout = req
                .get("timeoutMs")
                .and_then(Value::as_u64)
                .unwrap_or(180_000)
                .clamp(5_000, 600_000);

            let run_tool = tools::name(state, &inst, Tool::RunAgent);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {run_tool} ({runner}, bg={background}) sur {inst}"),
            );
            if background {
                match call_and_unwrap(state, &inst, run_tool, Value::Object(args), 20_000) {
                    Ok((data, elapsed_ms)) => {
                        json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                let agent_name = req_str(req, "agentName").map(ToOwned::to_owned);
                let job_id = jobs::start_job(state, "run_agent", &inst, agent_name, &prompt);
                let st = Arc::clone(state);
                let jid = job_id.clone();
                let http_timeout = req_timeout.saturating_add(15_000).clamp(30_000, 615_000);
                std::thread::spawn(move || {
                    let t0 = Instant::now();
                    let res =
                        call_and_unwrap(&st, &inst, run_tool, Value::Object(args), http_timeout)
                            .map(|(v, _)| v);
                    jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
                });
                json!({"ok": true, "job_id": job_id})
            }
        }

        "swarm_run_parallel" => {
            let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(raw_tasks) = req
                .get("tasks")
                .or_else(|| req.get("agents"))
                .and_then(Value::as_array)
                .cloned()
            else {
                return Some(json!({"ok": false, "error": "tasks (tableau) manquant"}));
            };
            if raw_tasks.is_empty() || raw_tasks.len() > 10 {
                return Some(
                    json!({"ok": false, "error": "tasks doit contenir entre 1 et 10 tâches"}),
                );
            }
            let par_tool = tools::name(state, &inst, Tool::RunParallel);
            let is_v030 = par_tool == tools::RUN_AGENT;
            let clean_tasks = match sanitize_parallel_tasks(&raw_tasks, is_v030) {
                Ok(v) => v,
                Err(e) => return Some(json!({"ok": false, "error": e})),
            };
            let wait_all = req.get("waitAll").and_then(Value::as_bool).unwrap_or(true);
            let count = clean_tasks.len();
            let args = if is_v030 {
                json!({
                    "tasks": clean_tasks,
                    "waitAll": wait_all,
                })
            } else {
                json!({
                    "agents": clean_tasks,
                    "waitAll": wait_all,
                })
            };
            let job_id = jobs::start_job(
                state,
                "run_parallel",
                &inst,
                None,
                &format!("{count} agents en parallèle"),
            );
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {par_tool} ({count}) sur {inst} ({job_id})"),
            );
            let st = Arc::clone(state);
            let jid = job_id.clone();
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let res = call_and_unwrap(&st, &inst, par_tool, args, 300_000).map(|(v, _)| v);
                jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
            });
            json!({"ok": true, "job_id": job_id})
        }

        "swarm_agent_control" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            let Some(op) = req_str(req, "op") else {
                return Some(
                    json!({"ok": false, "error": "op manquant (status|stream|wait|kill|list)"}),
                );
            };
            if !matches!(op, "status" | "stream" | "wait" | "kill" | "list") {
                return Some(
                    json!({"ok": false, "error": "op invalide (status|stream|wait|kill|list attendu)"}),
                );
            }
            let mut args = Map::new();
            args.insert("action".into(), json!(op));
            for k in ["agentName", "runId", "runner", "config"] {
                if let Some(v) = req_str(req, k) {
                    args.insert(k.into(), json!(v));
                }
            }
            let (wait_timeout_ms, rpc_timeout) =
                control_timeouts(op, req.get("timeoutMs").and_then(Value::as_u64));
            if let Some(t) = wait_timeout_ms {
                args.insert("timeoutMs".into(), json!(t));
            }
            if let Some(ts) = req.get("sinceTimestamp").and_then(Value::as_u64) {
                args.insert("sinceTimestamp".into(), json!(ts));
            }
            let ctrl_tool = tools::name(state, inst, Tool::Control);
            match call_and_unwrap(state, inst, ctrl_tool, Value::Object(args), rpc_timeout) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_bridge_action" => {
            let Some(port) = req
                .get("port")
                .and_then(Value::as_u64)
                .filter(|p| (1..=65535).contains(p))
                .map(|p| p as u16)
            else {
                return Some(json!({"ok": false, "error": "port bridge invalide"}));
            };
            let op = req_str(req, "op").unwrap_or("status");
            if op == "send" && !req.get("async").and_then(Value::as_bool).unwrap_or(false) {
                let Some(msg) = req_str(req, "message").map(ToOwned::to_owned) else {
                    return Some(json!({"ok": false, "error": "message bridge requis"}));
                };
                let job_id =
                    jobs::start_job(state, "bridge_send", &format!("bridge:{port}"), None, &msg);
                manage::add_log(
                    state,
                    "info",
                    &format!("[swarm] bridge POST /send sur 127.0.0.1:{port} ({job_id})"),
                );
                let st = Arc::clone(state);
                let jid = job_id.clone();
                let payload_owned = req.clone();
                std::thread::spawn(move || {
                    let t0 = Instant::now();
                    let res = call_bridge_loopback(port, "send", Some(&payload_owned), 120_000);
                    jobs::finish_job(&st, &jid, t0.elapsed().as_millis() as u64, res);
                });
                json!({"ok": true, "job_id": job_id})
            } else {
                match call_bridge_loopback(port, op, Some(req), 8_000) {
                    Ok(data) => json!({"ok": true, "data": data}),
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
        }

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

        "swarm_sync_logos" => {
            let detected_ver = {
                let servers = lockv(&state.servers);
                servers.iter().find_map(|s| {
                    if s.state == SState::Up && detect_server(s).is_some() {
                        s.version.clone().filter(|v| !v.trim().is_empty())
                    } else {
                        None
                    }
                })
            };
            let rep = super::logos::sync_now(state, detected_ver.as_deref());
            if rep.busy {
                json!({"ok": false, "error": "synchronisation des logos déjà en cours"})
            } else {
                manage::add_log(
                    state,
                    "info",
                    &format!(
                        "[swarm] sync logos manuelle : {} mis à jour, {} inchangés, {} erreur(s)",
                        rep.updated, rep.unchanged, rep.errors
                    ),
                );
                json!({
                    "ok": true,
                    "updated": rep.updated,
                    "unchanged": rep.unchanged,
                    "errors": rep.errors,
                    "rev": rep.rev,
                })
            }
        }

        "swarm_autoclaw" => {
            // Harnais AutoClaw : relais vers l'outil `autoclaw_profile` de l'instance
            // (list · inspect · launch · stop · adopt · purge · models · doctor).
            // `op:"meta"` rend la sonde locale sans instance (binaire, moteur,
            // racine, profils, catalogue) ; `op:"list"` rafraîchit aussi le cache.
            let op = req_str(req, "op").unwrap_or("list").to_ascii_lowercase();
            if op == "meta" {
                return Some(json!({"ok": true, "data": super::autoclaw::probe_meta()}));
            }
            if !matches!(
                op.as_str(),
                "list" | "inspect" | "launch" | "stop" | "adopt" | "purge" | "models" | "doctor"
            ) {
                return Some(json!({
                    "ok": false,
                    "error": "op AutoClaw invalide (list|inspect|launch|stop|adopt|purge|models|doctor|meta)"
                }));
            }
            let Some(inst) = req_str(req, "instance_id").map(ToOwned::to_owned) else {
                return Some(json!({
                    "ok": false,
                    "error": "instance_id manquant (ou op:\"meta\" pour la sonde locale du harnais)"
                }));
            };
            let known_tools = {
                let servers = lockv(&state.servers);
                servers
                    .iter()
                    .find(|s| s.id == inst)
                    .map(|s| !s.tools.is_empty() && !tools::has_tool(s, tools::AUTOCLAW_PROFILE))
                    .unwrap_or(true)
            };
            if known_tools {
                return Some(json!({
                    "ok": false,
                    "error": "l'instance n'expose pas l'outil autoclaw_profile (swarm-control 0.7.0 \
                             requis) : mettez à jour l'instance, ou op:\"meta\" pour la sonde locale"
                }));
            }
            let mut args = Map::new();
            args.insert("action".into(), json!(op));
            if let Some(p) = req_str(req, "profile") {
                if !p.is_empty() {
                    args.insert("profile".into(), json!(p));
                }
            }
            if let Some(cfg) = req_str(req, "config") {
                args.insert("config".into(), json!(cfg));
            }
            if let Some(f) = req.get("force").and_then(Value::as_bool) {
                args.insert("force".into(), json!(f));
            }
            let ac_tool = tools::name(state, &inst, Tool::AutoclawProfile);
            manage::add_log(
                state,
                "info",
                &format!("[swarm] {ac_tool} {{{} }} sur {inst}", op),
            );
            let timeout = if op == "list" || op == "doctor" {
                15_000
            } else {
                30_000
            };
            match call_and_unwrap(state, &inst, ac_tool, Value::Object(args), timeout) {
                Ok((data, elapsed_ms)) => {
                    if matches!(op.as_str(), "list" | "launch" | "stop" | "adopt" | "purge") {
                        super::autoclaw::invalidate_cache();
                    }
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_history" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let mut args = Map::new();
            if let Some(lim) = req.get("limit").and_then(Value::as_u64) {
                args.insert("limit".into(), json!(lim.clamp(1, 500)));
            }
            if let Some(before) = req.get("before").and_then(Value::as_u64) {
                args.insert("before".into(), json!(before));
            }
            match call_and_unwrap(state, sid, tools::RES_HISTORY, Value::Object(args), 8_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_logs" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let mut args = Map::new();
            if let Some(tail) = req.get("tail").and_then(Value::as_u64) {
                args.insert("tail".into(), json!(tail.clamp(1, 65_536)));
            }
            match call_and_unwrap(state, sid, tools::RES_LOGS, Value::Object(args), 8_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_session" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let op = req_str(req, "op").unwrap_or("show");
            if !matches!(op, "show" | "reset" | "set") {
                return Some(
                    json!({"ok": false, "error": "op invalide (show | reset | set attendu)"}),
                );
            }
            let mut args = Map::new();
            args.insert("action".into(), json!(op));
            if op == "set" {
                let Some(sess_id) = req_str(req, "session_id") else {
                    return Some(json!({"ok": false, "error": "session_id requis pour op=set"}));
                };
                args.insert("id".into(), json!(sess_id));
            }
            manage::add_log(
                state,
                "info",
                &format!("[swarm] resident session '{op}' sur {sid}"),
            );
            match call_and_unwrap(state, sid, tools::RES_SESSION, Value::Object(args), 8_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_config" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            match call_and_unwrap(state, sid, tools::RES_CONFIG, json!({}), 8_000) {
                Ok((data, elapsed_ms)) => {
                    // Normalise `files: [{name, content}]` (outil résident `config`)
                    // au même format `{ name, runner, files: { ... } }` que la config d'instance.
                    let mut files_map = Map::new();
                    if let Some(arr) = data.get("files").and_then(Value::as_array) {
                        for item in arr {
                            if let (Some(n), Some(c)) = (
                                item.get("name").and_then(Value::as_str),
                                item.get("content").and_then(Value::as_str),
                            ) {
                                let norm_name = if n == "prompt" { "prompt.md" } else { n };
                                files_map.insert(norm_name.to_string(), json!(c));
                            }
                        }
                    } else if let Some(obj) = data.get("files").and_then(Value::as_object) {
                        files_map = obj.clone();
                    }
                    let agent = data
                        .get("agent")
                        .or_else(|| data.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let runner = data.get("runner").and_then(Value::as_str);
                    json!({
                        "ok": true,
                        "data": {
                            "name": agent,
                            "runner": runner,
                            "files": files_map,
                            "read_only": true,
                        },
                        "elapsed_ms": elapsed_ms,
                    })
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_set_agent_class" => {
            let cls_raw = req.get("class").and_then(Value::as_str).map(str::trim);
            let clear = cls_raw.is_none_or(|s| s.is_empty() || s == "auto");
            let valid = if clear {
                None
            } else {
                let Some(c) = normalize_swarm_class(cls_raw) else {
                    return Some(json!({"ok": false, "error": "classe d'agent invalide"}));
                };
                Some(c)
            };
            let agent = req_str(req, "agent").map(ToOwned::to_owned);
            let sid = req_str(req, "server_id").map(ToOwned::to_owned);
            if agent.is_none() && sid.is_none() {
                return Some(json!({"ok": false, "error": "agent ou server_id requis"}));
            }
            let mut target_agent = agent.clone();
            if let Some(ref ag) = agent {
                set_agent_class_by_name(state, ag, valid.as_deref());
            }
            if let Some(ref id) = sid {
                set_swarm_class(state, id, valid.as_deref());
                if target_agent.is_none() {
                    let inferred = {
                        let servers = lockv(&state.servers);
                        servers
                            .iter()
                            .find(|s| &s.id == id)
                            .and_then(|s| detect_server(s).and_then(|m| m.agent))
                    };
                    if let Some(ag) = inferred {
                        set_agent_class_by_name(state, &ag, valid.as_deref());
                        target_agent = Some(ag);
                    }
                }
            }
            if let Some(ref ag_name) = target_agent {
                let runner_arg = req_str(req, "runner");
                let inst_id = req_str(req, "instance_id")
                    .map(ToOwned::to_owned)
                    .or_else(|| {
                        let servers = lockv(&state.servers);
                        servers.iter().find_map(|s| {
                            let m = detect_server(s)?;
                            if s.state == SState::Up && m.kind == SwarmKind::Instance {
                                Some(s.id.clone())
                            } else {
                                None
                            }
                        })
                    });
                if let Some(ref iid) = inst_id {
                    let cfg_tool = tools::name(state, iid, Tool::ConfigSet);
                    if server_tool_accepts_prop(state, iid, cfg_tool, "class") {
                        let mut cfg_args = json!({
                            "name": ag_name,
                            "class": valid.as_deref().unwrap_or("auto"),
                        });
                        if let Some(r) = runner_arg {
                            if server_tool_accepts_prop(state, iid, cfg_tool, "runner") {
                                cfg_args["runner"] = json!(r);
                            }
                        }
                        if cfg_tool == tools::AGENT_CONFIG {
                            cfg_args["action"] = json!("set");
                        }
                        let _ = call_and_unwrap(state, iid, cfg_tool, cfg_args, 8_000);
                    }
                }
            }
            json!({"ok": true, "class": valid})
        }

        "swarm_list_templates" => {
            let Some(inst) = req_str(req, "instance_id") else {
                return Some(json!({"ok": false, "error": "instance_id manquant"}));
            };
            if let Some(cfg) = req_str(req, "config") {
                let tpl_tool = tools::name(state, inst, Tool::Templates);
                let tpl_args = if tpl_tool == tools::LIST_AGENTS {
                    json!({"templates": true, "config": cfg})
                } else {
                    json!({"config": cfg})
                };
                match call_and_unwrap(state, inst, tpl_tool, tpl_args, 10_000) {
                    Ok((data, elapsed_ms)) => {
                        json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            } else {
                match cached_list_templates(state, inst, None, true) {
                    Ok((templates, elapsed_ms)) => {
                        let count = templates.len();
                        json!({
                            "ok": true,
                            "data": {"count": count, "templates": templates},
                            "elapsed_ms": elapsed_ms,
                        })
                    }
                    Err(e) => json!({"ok": false, "error": e}),
                }
            }
        }

        "swarm_resident_memory_search" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let Some(query) = req_str(req, "query") else {
                return Some(json!({"ok": false, "error": "query manquant"}));
            };
            let mut args = Map::new();
            args.insert("query".into(), json!(query));
            if let Some(lim) = req.get("limit").and_then(Value::as_u64) {
                args.insert("limit".into(), json!(lim.clamp(1, 100)));
            }
            if let Some(scope) = req_str(req, "scope") {
                if !matches!(scope, "self" | "swarm") {
                    return Some(
                        json!({"ok": false, "error": "scope invalide (self | swarm attendu)"}),
                    );
                }
                args.insert("scope".into(), json!(scope));
            }
            match call_and_unwrap(
                state,
                sid,
                tools::RES_MEMORY_SEARCH,
                Value::Object(args),
                8_000,
            ) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_memory_store" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let Some(text) = req_str(req, "text") else {
                return Some(json!({"ok": false, "error": "text manquant"}));
            };
            let mut args = Map::new();
            args.insert("text".into(), json!(text));
            if let Some(arr) = req.get("tags").and_then(Value::as_array) {
                let tags: Vec<Value> = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(32)
                    .map(|s| json!(s))
                    .collect();
                if !tags.is_empty() {
                    args.insert("tags".into(), Value::Array(tags));
                }
            }
            manage::add_log(state, "info", &format!("[swarm] memory_store sur {sid}"));
            match call_and_unwrap(
                state,
                sid,
                tools::RES_MEMORY_STORE,
                Value::Object(args),
                8_000,
            ) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_memory_forget" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            let Some(id) = req_str(req, "id") else {
                return Some(json!({"ok": false, "error": "id du souvenir manquant"}));
            };
            manage::add_log(state, "info", &format!("[swarm] memory_forget sur {sid}"));
            match call_and_unwrap(
                state,
                sid,
                tools::RES_MEMORY_FORGET,
                json!({"id": id}),
                8_000,
            ) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        "swarm_resident_reload" => {
            let Some(sid) = req_str(req, "server_id") else {
                return Some(json!({"ok": false, "error": "server_id manquant"}));
            };
            manage::add_log(
                state,
                "info",
                &format!("[swarm] resident reload (.env) sur {sid}"),
            );
            match call_and_unwrap(state, sid, tools::RES_RELOAD, json!({}), 8_000) {
                Ok((data, elapsed_ms)) => {
                    json!({"ok": true, "data": data, "elapsed_ms": elapsed_ms})
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }

        _ => return None,
    };
    Some(out)
}

fn sanitize_parallel_tasks(
    raw: &[Value],
    allow_archetype_verify: bool,
) -> Result<Vec<Value>, String> {
    const COMMON_ALLOWED: &[&str] = &[
        "agentName",
        "autoResume",
        "config",
        "model",
        "path",
        "prompt",
        "provider",
        "runner",
        "sessionId",
        "taskId",
    ];
    let mut out = Vec::with_capacity(raw.len());
    for (idx, item) in raw.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Err(format!("tâche #{} invalide (objet attendu)", idx + 1));
        };
        let runner = obj
            .get("runner")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("tâche #{}: runner manquant", idx + 1))?;
        validate_runner_name(runner).map_err(|e| format!("tâche #{}: {e}", idx + 1))?;
        let prompt = obj
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("tâche #{}: prompt manquant", idx + 1))?;
        let mut clean = Map::new();
        for &k in COMMON_ALLOWED {
            if let Some(v) = obj.get(k) {
                if !v.is_null() {
                    if let Some(s) = v.as_str() {
                        let t = s.trim();
                        if !t.is_empty() {
                            clean.insert(k.to_string(), json!(t));
                        }
                    } else {
                        clean.insert(k.to_string(), v.clone());
                    }
                }
            }
        }
        if allow_archetype_verify {
            if let Some(arch) = obj
                .get("archetype")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                clean.insert("archetype".into(), json!(arch));
            }
            if let Some(ver) = obj.get("verify").and_then(Value::as_bool) {
                clean.insert("verify".into(), json!(ver));
            }
        }
        clean.insert("runner".into(), json!(runner));
        clean.insert("prompt".into(), json!(prompt));
        out.push(Value::Object(clean));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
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
            input_schema: Some(
                json!({"type": "object", "properties": {"class": {"type": "string"}}}),
            ),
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
        let (cached, elapsed) =
            cached_list_templates(&state, "inst-c", Some("0.2.0"), false).unwrap();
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
        let mut intact =
            vec![json!({"name": "alice", "runner": "claude", "resident": {"url": "u"}})];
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
        assert_eq!(item.version, "0.7.16");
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
}

#[cfg(test)]
mod control_timeouts_tests {
    use super::control_timeouts;

    #[test]
    fn un_wait_sans_delai_envoie_quinze_secondes_et_attend_vingt() {
        assert_eq!(control_timeouts("wait", None), (Some(15_000), 20_000));
    }

    #[test]
    fn un_wait_borne_son_delai_entre_une_et_soixante_secondes() {
        assert_eq!(
            control_timeouts("wait", Some(30_000)),
            (Some(30_000), 35_000)
        );
        assert_eq!(control_timeouts("wait", Some(100)), (Some(1_000), 6_000));
        assert_eq!(
            control_timeouts("wait", Some(999_999)),
            (Some(60_000), 65_000)
        );
    }

    #[test]
    fn le_rpc_attend_toujours_plus_longtemps_que_swarm_control() {
        for t in [
            None,
            Some(0),
            Some(1_000),
            Some(15_000),
            Some(60_000),
            Some(u64::MAX),
        ] {
            let (wait, rpc) = control_timeouts("wait", t);
            assert!(
                rpc > wait.expect("un wait a toujours un délai"),
                "{t:?} : {rpc}"
            );
        }
    }

    #[test]
    fn les_autres_actions_gardent_un_rpc_de_quinze_secondes_sans_delai_force() {
        for op in ["status", "stream", "kill", "list"] {
            assert_eq!(control_timeouts(op, None), (None, 15_000), "{op}");
        }
        // Un délai explicite est transmis tel quel (borné), mais ne change pas le RPC.
        assert_eq!(
            control_timeouts("stream", Some(5_000)),
            (Some(5_000), 15_000)
        );
    }
}
