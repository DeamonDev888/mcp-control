//! Sondes locales, versions et mises à jour des harnais natifs (**Hermes**,
//! **Claude Code**, **Antigravity**, **AutoClaw**, **OpenCode**).
//!
//! Lecture seule sur les fichiers locaux : **aucun secret** (clé API, jeton OAuth,
//! cookie) n'est jamais lu ni renvoyé ; seuls les noms de clés d'environnement et
//! les métadonnées publiques (compte, plan, fournisseur, modèle, version) sont exposés.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[cfg(not(test))]
use std::path::{Path, PathBuf};
#[cfg(not(test))]
use std::time::{Duration, Instant};

#[cfg(not(test))]
const HARNESS_CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default)]
pub struct UpdateInfo {
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub note: Option<String>,
}

fn update_cache() -> &'static Mutex<HashMap<String, UpdateInfo>> {
    static CACHE: OnceLock<Mutex<HashMap<String, UpdateInfo>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn cached_update_info(harness: &str) -> UpdateInfo {
    update_cache()
        .lock()
        .ok()
        .and_then(|m| m.get(harness).cloned())
        .unwrap_or_default()
}

pub fn attach_update_info(harness: &str, mut val: Value) -> Value {
    let info = cached_update_info(harness);
    if let Some(obj) = val.as_object_mut() {
        obj.insert("latest_version".into(), json!(info.latest_version));
        obj.insert("update_available".into(), json!(info.update_available));
        if let Some(note) = info.note {
            obj.insert("update_note".into(), json!(note));
        }
    }
    val
}

#[cfg(not(test))]
const HERMES_CLI_CACHE_TTL: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HermesCliInfo {
    pub version: Option<String>,
    pub channel: Option<String>,
    pub commit: Option<String>,
    pub install_method: Option<String>,
    pub python_version: Option<String>,
    pub cli_up_to_date: Option<bool>,
}

#[cfg(not(test))]
fn hermes_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(test))]
fn hermes_cli_cache() -> &'static Mutex<Option<(Instant, HermesCliInfo)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, HermesCliInfo)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(test))]
fn hermes_probing_flag() -> &'static std::sync::atomic::AtomicBool {
    static FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &FLAG
}

#[cfg(not(test))]
fn claude_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(test))]
fn opencode_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(test))]
fn grokbot_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_cache(harness: &str) {
    #[cfg(not(test))]
    {
        if harness == "all" || harness == "hermes" {
            if let Ok(mut c) = hermes_cache().lock() {
                *c = None;
            }
            if let Ok(mut c) = hermes_cli_cache().lock() {
                *c = None;
            }
        }
        if harness == "all" || harness == "claude" {
            if let Ok(mut c) = claude_cache().lock() {
                *c = None;
            }
        }
        if harness == "all" || harness == "autoclaw" || harness == "zcode" {
            super::autoclaw::invalidate_cache();
        }
        if harness == "all" || harness == "opencode" {
            if let Ok(mut c) = opencode_cache().lock() {
                *c = None;
            }
        }
        if harness == "all" || harness == "grokbot" {
            if let Ok(mut c) = grokbot_cache().lock() {
                *c = None;
            }
        }
    }
    if let Ok(mut u) = update_cache().lock() {
        if harness == "all" {
            u.clear();
        } else {
            u.remove(harness);
        }
    }
}

// ---------------------------------------------------------------------------
// Versions de test (déterministes, zéro réseau / disque / sous-processus)
// ---------------------------------------------------------------------------

#[cfg(test)]
pub fn probe_hermes_meta() -> Value {
    attach_update_info(
        "hermes",
        json!({
            "installed": true,
            "version": "0.9.1",
            "version_live": true,
            "probing": false,
            "channel": "stable",
            "commit": "a6d60eda2aa6",
            "install_method": "git",
            "binary": "C:\\Users\\u\\AppData\\Local\\hermes\\bin\\hermes.exe",
            "profilesRoot": "C:\\Users\\u\\AppData\\Local\\hermes",
            "active_profile": "veille",
            "active_provider": "zai",
            "auth_providers": [
                {"name": "zai", "auth_types": ["api_key"], "pool_count": 2, "active_count": 2},
                {"name": "openrouter", "auth_types": ["api_key"], "pool_count": 1, "active_count": 1}
            ],
            "shared_env_keys": ["ZAI_API_KEY", "OPENROUTER_API_KEY"],
            "count": 2,
            "profiles": [
                {
                    "name": "default",
                    "is_default": true,
                    "is_active": false,
                    "delete_incomplete": false,
                    "path": "C:\\Users\\u\\AppData\\Local\\hermes",
                    "provider": "zai",
                    "model": "glm-5.4",
                    "base_url": "https://api.z.ai/api/paas/v4",
                    "mcp_count": 1,
                    "skills_count": 4,
                    "has_credentials": true,
                    "env_keys": ["ZAI_API_KEY", "OPENROUTER_API_KEY"]
                },
                {
                    "name": "veille",
                    "is_default": false,
                    "is_active": true,
                    "delete_incomplete": false,
                    "path": "C:\\Users\\u\\AppData\\Local\\hermes\\profiles\\veille",
                    "provider": "openrouter",
                    "model": "deepseek-chat",
                    "base_url": "",
                    "mcp_count": 0,
                    "skills_count": 2,
                    "has_credentials": true,
                    "env_keys": ["OPENROUTER_API_KEY"]
                }
            ],
            "update_cmd": "hermes update --yes",
        }),
    )
}

#[cfg(test)]
pub fn probe_claude_meta() -> Value {
    attach_update_info(
        "claude",
        json!({
            "installed": true,
            "version": "2.1.12",
            "binary": "C:\\Users\\u\\AppData\\Roaming\\npm\\claude.cmd",
            "auth_mode": "both",
            "account_email": "dev@example.test",
            "subscription": "max",
            "has_account": true,
            "has_api_key": true,
            "has_auth_token": false,
            "env_keys": ["ANTHROPIC_API_KEY"],
            "mcp_servers": ["mcp-control"],
            "update_cmd": "claude update",
        }),
    )
}

#[cfg(test)]
pub fn probe_opencode_meta() -> Value {
    attach_update_info(
        "opencode",
        json!({
            "installed": true,
            "version": "1.1.4",
            "binary": "C:\\Users\\u\\AppData\\Roaming\\npm\\opencode.cmd",
            "models": [
                {
                    "id": "opencode/big-pickle",
                    "name": "Big Pickle",
                    "provider": "opencode",
                    "free": true,
                    "context": 200000,
                    "output": 32000,
                    "variants": ["high", "low", "medium"]
                },
                {
                    "id": "anthropic/claude-sonnet-4-5",
                    "name": "Claude Sonnet 4.5",
                    "provider": "anthropic",
                    "free": false,
                    "context": 200000,
                    "output": 64000,
                    "variants": []
                }
            ],
            "free_count": 1,
            "total_count": 2,
            "update_cmd": "opencode upgrade",
        }),
    )
}

#[cfg(test)]
pub fn probe_grokbot_meta() -> Value {
    attach_update_info(
        "grokbot",
        json!({
            "installed": true,
            "version": "1.0.0",
            "binary": "C:\\Users\\u\\AppData\\Roaming\\npm\\grokbot.cmd",
            "has_api_key": true,
            "models": ["grok-4", "grok-4-fast", "grok-code-fast-1"],
        }),
    )
}

#[cfg(test)]
pub fn check_harness_update(harness: &str, current_version: Option<&str>) -> Value {
    let latest = match harness {
        "claude" => Some("2.1.15".to_string()),
        "hermes" => Some("0.9.2".to_string()),
        "antigravity" => Some("1.5.24".to_string()),
        "autoclaw" | "zcode" => current_version.map(String::from),
        "opencode" => Some("1.1.5".to_string()),
        "grokbot" => current_version.map(String::from),
        _ => None,
    };
    let avail = match (latest.as_deref(), current_version) {
        (Some(l), Some(c)) => crate::manage::version_newer(l, c),
        _ => false,
    };
    if let Ok(mut map) = update_cache().lock() {
        map.insert(
            harness.to_string(),
            UpdateInfo {
                latest_version: latest.clone(),
                update_available: avail,
                note: None,
            },
        );
    }
    json!({
        "harness": harness,
        "current_version": current_version,
        "latest_version": latest,
        "update_available": avail,
    })
}

#[cfg(test)]
pub fn run_harness_update(harness: &str) -> Result<Value, String> {
    if !matches!(
        harness,
        "claude" | "hermes" | "antigravity" | "autoclaw" | "zcode" | "opencode" | "grokbot"
    ) {
        return Err(format!("harnais inconnu : {harness}"));
    }
    Ok(json!({
        "harness": harness,
        "updated": true,
        "output": format!("simulation update {harness} OK"),
    }))
}

// ---------------------------------------------------------------------------
// Parseurs purs (partagés prod + tests)
// ---------------------------------------------------------------------------

fn extract_semver(text: &str) -> Option<String> {
    for tok in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-')) {
        let t = tok.trim_start_matches('v');
        let parts: Vec<&str> = t.split('.').collect();
        if parts.len() >= 2
            && parts[0].chars().all(|c| c.is_ascii_digit())
            && !parts[0].is_empty()
            && parts[1]
                .chars()
                .take_while(|c| *c != '-')
                .all(|c| c.is_ascii_digit())
            && !parts[1].is_empty()
        {
            return Some(t.to_string());
        }
    }
    None
}

/// Parse la sortie réelle de `hermes --version` :
/// ```text
/// Hermes Agent v0.23.6 (2026.9.24) · stable · local a6d60eda2aa6
/// Install directory: C:\Users\...\hermes\hermes-agent
/// Install method: git
/// Python: 3.14.9
/// OpenAI SDK: 2.54.0
/// Up to date
/// ```
pub(crate) fn parse_hermes_version_output(text: &str) -> HermesCliInfo {
    let mut info = HermesCliInfo::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if info.version.is_none()
            && (trimmed.starts_with("Hermes Agent") || trimmed.starts_with("hermes"))
        {
            // Extrait la version principale (avant la date entre parenthèses).
            let head = trimmed.split('(').next().unwrap_or(trimmed);
            info.version = extract_semver(head).or_else(|| extract_semver(trimmed));
            // Segments séparés par `·` : ex. `Hermes Agent v0.23.6 (2026.9.24) · stable · local a6d60eda2aa6`
            let segs: Vec<&str> = trimmed.split('\u{00b7}').map(str::trim).collect();
            for seg in segs.iter().skip(1) {
                let low = seg.to_ascii_lowercase();
                if let Some(rest) = low.strip_prefix("local ") {
                    let sha = rest.trim();
                    if !sha.is_empty() {
                        info.commit = Some(sha.to_string());
                    }
                } else if info.channel.is_none()
                    && !seg.is_empty()
                    && !seg.contains(' ')
                    && seg
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    info.channel = Some(seg.to_string());
                }
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Install method:") {
            let v = rest.trim();
            if !v.is_empty() {
                info.install_method = Some(v.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("Python:") {
            let v = rest.trim();
            if !v.is_empty() {
                info.python_version = Some(v.to_string());
            }
        } else if trimmed.eq_ignore_ascii_case("up to date") {
            info.cli_up_to_date = Some(true);
        } else if trimmed.to_ascii_lowercase().contains("update available") {
            info.cli_up_to_date = Some(false);
        }
    }
    if info.version.is_none() {
        info.version = extract_semver(text);
    }
    info
}

/// Parse la sortie de `hermes update --check` :
/// ```text
/// → Update channel: stable
/// ✓ Up to date with the latest release (stable v0.23.6 (a6d60eda2aa6)).
/// ```
pub(crate) fn parse_hermes_update_check(
    text: &str,
    current_version: Option<&str>,
) -> (Option<String>, Option<bool>, Option<String>) {
    let mut channel: Option<String> = None;
    let mut latest: Option<String> = None;
    let mut up_to_date: Option<bool> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        let low = trimmed.to_ascii_lowercase();
        if let Some(idx) = low.find("update channel:") {
            let ch = trimmed[idx + "update channel:".len()..].trim();
            if !ch.is_empty() {
                channel = Some(ch.to_string());
            }
        }
        if low.contains("up to date") {
            up_to_date = Some(true);
            if let Some(v) = extract_semver(trimmed) {
                latest = Some(v);
            }
        } else if low.contains("update available")
            || low.contains("behind")
            || low.contains("new release")
            || low.contains("latest:")
        {
            up_to_date = Some(false);
            if let Some(v) = extract_semver(trimmed) {
                latest = Some(v);
            }
        }
    }

    if latest.is_none() && up_to_date == Some(true) {
        latest = current_version.map(String::from);
    }

    let note = match (channel.as_deref(), up_to_date) {
        (Some(ch), Some(true)) => Some(format!(
            "Canal {ch} \u{00b7} v\u{00e9}rifi\u{00e9} via hermes update --check"
        )),
        (Some(ch), Some(false)) => Some(format!(
            "Canal {ch} \u{00b7} mise \u{00e0} jour disponible (hermes update --check)"
        )),
        (Some(ch), None) => Some(format!("Canal {ch} (hermes update --check)")),
        (None, Some(_)) => Some("V\u{00e9}rifi\u{00e9} via hermes update --check".to_string()),
        (None, None) => None,
    };

    (latest, up_to_date, note)
}

// ---------------------------------------------------------------------------
// Implémentation réelle (lecture seule disque + CLI version + check MAJ)
// ---------------------------------------------------------------------------

#[cfg(not(test))]
fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(not(test))]
fn local_app_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
}

/// Résout `HERMES_HOME` à l'identique du CLI officiel `hermes` :
/// `HERMES_HOME` env → `%LOCALAPPDATA%\hermes` sous Windows (repli `~/.hermes`) → `~/.hermes` ailleurs.
#[cfg(not(test))]
fn hermes_home_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("HERMES_HOME").filter(|s| !s.is_empty()) {
        return PathBuf::from(v);
    }
    if cfg!(windows) {
        if let Some(local) = local_app_data_dir() {
            let native = local.join("hermes");
            if native.is_dir() {
                return native;
            }
            if let Some(h) = user_home_dir() {
                let dot = h.join(".hermes");
                if dot.is_dir() {
                    return dot;
                }
            }
            return native;
        }
    }
    user_home_dir()
        .map(|h| h.join(".hermes"))
        .unwrap_or_default()
}

#[cfg(not(test))]
fn run_cmd_capture(
    bin: &Path,
    args: &[&str],
    timeout: Duration,
    extra_env: &[(&str, &std::ffi::OsStr)],
) -> Option<String> {
    use std::io::Read;
    let mut cmd = std::process::Command::new(bin);
    crate::probe::probe_hidden_cmd(&mut cmd);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().ok()?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let read_all = |pipe: Option<std::process::ChildStdout>| {
        let mut s = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut s);
        }
        s
    };
    let read_err = |pipe: Option<std::process::ChildStderr>| {
        let mut s = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut s);
        }
        s
    };
    let out_handle = std::thread::spawn(move || read_all(out_pipe));
    let err_handle = std::thread::spawn(move || read_err(err_pipe));
    let deadline = Instant::now() + timeout;
    let exited = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    if !exited {
        return None;
    }
    Some(format!("{stdout}\n{stderr}"))
}

#[cfg(not(test))]
fn run_version_cmd(bin: &Path, args: &[&str]) -> Option<String> {
    let combined = run_cmd_capture(bin, args, Duration::from_secs(5), &[])?;
    extract_semver(&combined)
}

#[cfg(not(test))]
fn find_agy_binary() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("AGY_BIN")
        .or_else(|| std::env::var_os("ANTIGRAVITY_BIN"))
        .filter(|s| !s.is_empty())
    {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(h) = user_home_dir() {
        let candidates: &[&str] = if cfg!(windows) {
            &["AppData/Local/agy/bin/agy.exe", ".local/bin/agy.exe"]
        } else {
            &[".local/bin/agy", ".antigravity/bin/agy"]
        };
        for rel in candidates {
            let p = h.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    find_on_path(if cfg!(windows) {
        &["agy.exe", "agy.cmd", "agy"]
    } else {
        &["agy"]
    })
}

#[cfg(not(test))]
fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(not(test))]
fn find_hermes_binary() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("HERMES_BIN").filter(|s| !s.is_empty()) {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    // Emplacements natifs de l'installeur officiel NousResearch/hermes-agent (prioritaires sur PATH
    // pour éviter les wrappers `.cmd` obsolètes comme overmind/hermes/bin/hermes.cmd).
    if cfg!(windows) {
        if let Some(local) = local_app_data_dir() {
            for rel in [
                "hermes/bin/hermes.exe",
                "hermes/hermes-agent/.venv/Scripts/hermes.exe",
                "hermes/hermes-agent/.hermes/bin/hermes.exe",
            ] {
                let p = local.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    if let Some(h) = user_home_dir() {
        let candidates: &[&str] = if cfg!(windows) {
            &[".local/bin/hermes.exe", ".hermes/venv/Scripts/hermes.exe"]
        } else {
            &[
                ".local/bin/hermes",
                ".hermes/bin/hermes",
                ".hermes/hermes-agent/venv/bin/hermes",
                ".hermes/venv/bin/hermes",
            ]
        };
        for rel in candidates {
            let p = h.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if cfg!(windows) {
        // Préfère toujours un vrai `hermes.exe` sur le PATH avant tout wrapper `.cmd`/`.bat`.
        find_on_path(&["hermes.exe"])
            .or_else(|| find_on_path(&["hermes.cmd", "hermes.bat", "hermes"]))
    } else {
        find_on_path(&["hermes"])
    }
}

#[cfg(not(test))]
fn find_claude_binary() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("CLAUDE_BIN").filter(|s| !s.is_empty()) {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(h) = user_home_dir() {
        for rel in [
            ".local/bin/claude.exe",
            ".local/bin/claude",
            "AppData/Roaming/npm/claude.cmd",
            ".npm-global/bin/claude",
        ] {
            let p = h.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if cfg!(windows) {
        find_on_path(&["claude.exe", "claude.cmd", "claude.bat", "claude"])
    } else {
        find_on_path(&["claude"])
    }
}

#[cfg(not(test))]
fn read_env_key_names(path: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if !key.is_empty() && !val.is_empty() {
                keys.push(key.to_string());
            }
        }
    }
    keys
}

#[cfg(not(test))]
fn parse_hermes_yaml_meta(path: &Path) -> (String, String, String, usize) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (String::new(), String::new(), String::new(), 0);
    };
    let mut section = "";
    let mut provider = String::new();
    let mut model = String::new();
    let mut base_url = String::new();
    let mut mcp_count: usize = 0;
    let mut mcp_indent: Option<usize> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            section = if trimmed == "model:" {
                "model"
            } else if trimmed == "mcp_servers:" {
                mcp_indent = None;
                "mcp_servers"
            } else {
                ""
            };
            continue;
        }
        if section == "model" {
            if let Some((k, v)) = trimmed.split_once(':') {
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match k.trim() {
                    "provider" => provider = val,
                    "default" => model = val,
                    "base_url" => base_url = val,
                    _ => {}
                }
            }
        } else if section == "mcp_servers" {
            let expected = *mcp_indent.get_or_insert(indent);
            if indent == expected && trimmed.ends_with(':') {
                mcp_count += 1;
            }
        }
    }
    (provider, model, base_url, mcp_count)
}

#[cfg(not(test))]
fn count_hermes_skills(skills_dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(skills_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy();
            if s.starts_with('.') {
                return false;
            }
            e.file_type()
                .ok()
                .is_some_and(|t| t.is_dir() || t.is_file())
        })
        .count()
}

/// Lit uniquement les métadonnées publiques d'un `auth.json` Hermes (zéro secret).
#[cfg(not(test))]
fn read_hermes_auth_into(
    dir: &Path,
    active_provider: &mut Option<String>,
    by_provider: &mut std::collections::BTreeMap<String, (Vec<String>, usize, usize)>,
) -> bool {
    let Ok(raw) = std::fs::read_to_string(dir.join("auth.json")) else {
        return false;
    };
    let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let mut found_any = false;
    if let Some(ap) = doc.get("active_provider").and_then(Value::as_str) {
        let t = ap.trim();
        if !t.is_empty() {
            *active_provider = Some(t.to_string());
        }
    }
    if let Some(provs) = doc.get("providers").and_then(Value::as_object) {
        for (name, val) in provs {
            found_any = true;
            let entry = by_provider.entry(name.clone()).or_default();
            if let Some(atype) = val
                .get("auth_type")
                .or_else(|| val.get("mode"))
                .and_then(Value::as_str)
            {
                let t = atype.trim();
                if !t.is_empty() && !entry.0.iter().any(|x| x == t) {
                    entry.0.push(t.to_string());
                }
            }
        }
    }
    if let Some(pools) = doc.get("credential_pool").and_then(Value::as_object) {
        for (name, arr) in pools {
            let Some(items) = arr.as_array() else {
                continue;
            };
            if items.is_empty() {
                continue;
            }
            found_any = true;
            let entry = by_provider.entry(name.clone()).or_default();
            entry.1 = items.len();
            entry.2 = items
                .iter()
                .filter(|item| {
                    item.get("status")
                        .and_then(Value::as_str)
                        .is_none_or(|s| s.eq_ignore_ascii_case("active"))
                })
                .count();
            for item in items {
                if let Some(atype) = item.get("auth_type").and_then(Value::as_str) {
                    let t = atype.trim();
                    if !t.is_empty() && !entry.0.iter().any(|x| x == t) {
                        entry.0.push(t.to_string());
                    }
                }
            }
        }
    }
    found_any
}

/// Lecture rapide (<50 ms) de la version Hermes sur disque (install-stamp.json ou git tag)
/// pendant que la sonde CLI `hermes --version` tourne en arrière-plan.
#[cfg(not(test))]
fn fast_hermes_version_from_disk(root: &Path) -> HermesCliInfo {
    let mut info = HermesCliInfo::default();
    let repo = root.join("hermes-agent");
    // 1. Paquet / Docker / Nix / Desktop : install-stamp.json
    if let Ok(raw) = std::fs::read_to_string(repo.join("install-stamp.json")) {
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(v) = doc
                .get("base_version")
                .or_else(|| doc.get("version"))
                .and_then(Value::as_str)
                .and_then(extract_semver)
            {
                info.version = Some(v);
            }
            if let Some(c) = doc.get("commit").and_then(Value::as_str) {
                let s = c.trim();
                if !s.is_empty() {
                    info.commit = Some(s.chars().take(12).collect());
                }
            }
            if info.version.is_some() {
                return info;
            }
        }
    }
    // 2. Installation git officielle : `git -C <root>/hermes-agent describe --tags --abbrev=0`
    if repo.join(".git").exists() {
        let git_bin = Path::new("git");
        let repo_str = repo.to_string_lossy().into_owned();
        if let Some(out) = run_cmd_capture(
            git_bin,
            &["-C", &repo_str, "describe", "--tags", "--abbrev=0"],
            Duration::from_secs(2),
            &[],
        ) {
            if let Some(v) = extract_semver(&out) {
                info.version = Some(v);
                info.install_method = Some("git".to_string());
            }
        }
        if let Some(sha_out) = run_cmd_capture(
            git_bin,
            &["-C", &repo_str, "rev-parse", "--short=12", "HEAD"],
            Duration::from_secs(2),
            &[],
        ) {
            let sha = sha_out.lines().next().unwrap_or("").trim();
            if !sha.is_empty() && sha.chars().all(|c| c.is_ascii_hexdigit()) {
                info.commit = Some(sha.to_string());
            }
        }
    }
    info
}

#[cfg(not(test))]
fn spawn_hermes_cli_probe(bin: PathBuf, root: PathBuf) {
    use std::sync::atomic::Ordering;
    if hermes_probing_flag()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        let env = [
            ("HERMES_HOME", root.as_os_str()),
            ("PYTHONIOENCODING", std::ffi::OsStr::new("utf-8")),
        ];
        if let Some(out) = run_cmd_capture(&bin, &["--version"], Duration::from_secs(20), &env) {
            let parsed = parse_hermes_version_output(&out);
            if parsed.version.is_some() {
                if let Ok(mut cache) = hermes_cli_cache().lock() {
                    *cache = Some((Instant::now(), parsed));
                }
                // Invalide le cache global pour que le prochain poll récupère la version CLI live.
                if let Ok(mut mc) = hermes_cache().lock() {
                    *mc = None;
                }
            }
        }
        hermes_probing_flag().store(false, Ordering::SeqCst);
    });
}

#[cfg(not(test))]
pub fn probe_hermes_meta() -> Value {
    if let Ok(cache) = hermes_cache().lock() {
        if let Some((ts, ref val)) = *cache {
            if ts.elapsed() < HARNESS_CACHE_TTL {
                return attach_update_info("hermes", val.clone());
            }
        }
    }
    let bin = find_hermes_binary();
    let installed = bin.as_deref().is_some_and(|b| b.is_file());
    let root = hermes_home_dir();

    // Version CLI en cache (5 min) ou lecture rapide disque + sonde CLI en arrière-plan.
    let (cli_info, version_live) = {
        let cached = hermes_cli_cache()
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|(ts, _)| ts.elapsed() < HERMES_CLI_CACHE_TTL);
        if let Some((_, info)) = cached {
            (info, true)
        } else {
            if let Some(ref b) = bin {
                spawn_hermes_cli_probe(b.clone(), root.clone());
            }
            (fast_hermes_version_from_disk(&root), false)
        }
    };
    let probing = !version_live
        && installed
        && hermes_probing_flag().load(std::sync::atomic::Ordering::SeqCst);

    let active_profile = std::fs::read_to_string(root.join("active_profile"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut active_provider: Option<String> = None;
    let mut shared_auth_map: std::collections::BTreeMap<String, (Vec<String>, usize, usize)> =
        std::collections::BTreeMap::new();
    let shared_has_auth = read_hermes_auth_into(&root, &mut active_provider, &mut shared_auth_map);
    let shared_env_keys = read_env_key_names(&root.join(".env"));
    let shared_has_creds = shared_has_auth || !shared_env_keys.is_empty();

    let auth_providers: Vec<Value> = shared_auth_map
        .iter()
        .map(|(name, (types, pool_count, active_count))| {
            json!({
                "name": name,
                "auth_types": types,
                "pool_count": pool_count,
                "active_count": active_count,
            })
        })
        .collect();

    let deleted_dir = root.join("profiles").join(".deleted");
    let mut profiles = Vec::new();
    if root.is_dir() {
        let (provider, model, base_url, mcp_count) =
            parse_hermes_yaml_meta(&root.join("config.yaml"));
        let skills_count = count_hermes_skills(&root.join("skills"));
        let is_active = active_profile.as_deref().is_none_or(|p| p == "default");
        if !provider.is_empty()
            || !model.is_empty()
            || !shared_env_keys.is_empty()
            || shared_has_auth
        {
            profiles.push(json!({
                "name": "default",
                "is_default": true,
                "is_active": is_active,
                "delete_incomplete": false,
                "path": root.display().to_string(),
                "provider": provider,
                "model": model,
                "base_url": base_url,
                "mcp_count": mcp_count,
                "skills_count": skills_count,
                "has_credentials": shared_has_creds,
                "env_keys": shared_env_keys,
            }));
        }
        if let Ok(entries) = std::fs::read_dir(root.join("profiles")) {
            let mut named: Vec<Value> = entries
                .flatten()
                .filter_map(|e| {
                    if !e.file_type().ok()?.is_dir() {
                        return None;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    // Ignore les dossiers internes/cachés (.deleted, _backups_*, etc.)
                    if name.starts_with('.') || name.starts_with('_') {
                        return None;
                    }
                    let dir = e.path();
                    let has_config = dir.join("config.yaml").is_file();
                    let delete_incomplete = deleted_dir.join(&name).exists();
                    if !has_config && !delete_incomplete {
                        return None;
                    }
                    // Si supprimé ET sans config.yaml, résidu vide : on l'ignore comme `hermes profile list`.
                    if !has_config && delete_incomplete {
                        return None;
                    }
                    let (provider, model, base_url, mcp_count) =
                        parse_hermes_yaml_meta(&dir.join("config.yaml"));
                    let env_keys = read_env_key_names(&dir.join(".env"));
                    let skills_count = count_hermes_skills(&dir.join("skills"));
                    let mut p_ap = None;
                    let mut p_auth_map = std::collections::BTreeMap::new();
                    let own_auth = read_hermes_auth_into(&dir, &mut p_ap, &mut p_auth_map);
                    let has_credentials = own_auth || !env_keys.is_empty() || shared_has_creds;
                    let is_active = active_profile.as_deref() == Some(name.as_str());
                    Some(json!({
                        "name": name,
                        "is_default": false,
                        "is_active": is_active,
                        "delete_incomplete": delete_incomplete,
                        "path": dir.display().to_string(),
                        "provider": provider,
                        "model": model,
                        "base_url": base_url,
                        "mcp_count": mcp_count,
                        "skills_count": skills_count,
                        "has_credentials": has_credentials,
                        "env_keys": env_keys,
                    }))
                })
                .collect();
            named.sort_by(|a, b| {
                a.get("name")
                    .and_then(Value::as_str)
                    .cmp(&b.get("name").and_then(Value::as_str))
            });
            profiles.extend(named);
        }
    }
    let meta = json!({
        "installed": installed,
        "version": cli_info.version,
        "version_live": version_live,
        "probing": probing,
        "channel": cli_info.channel,
        "commit": cli_info.commit,
        "install_method": cli_info.install_method,
        "python_version": cli_info.python_version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "profilesRoot": root.display().to_string(),
        "active_profile": active_profile,
        "active_provider": active_provider,
        "auth_providers": auth_providers,
        "shared_env_keys": shared_env_keys,
        "count": profiles.len(),
        "profiles": profiles,
        "update_cmd": "hermes update --yes",
    });
    if let Ok(mut cache) = hermes_cache().lock() {
        *cache = Some((Instant::now(), meta.clone()));
    }
    attach_update_info("hermes", meta)
}

#[cfg(not(test))]
pub fn probe_claude_meta() -> Value {
    if let Ok(cache) = claude_cache().lock() {
        if let Some((ts, ref val)) = *cache {
            if ts.elapsed() < HARNESS_CACHE_TTL {
                return attach_update_info("claude", val.clone());
            }
        }
    }
    repair_npm_native_stub("claude");
    let bin = find_claude_binary();
    let installed = bin.as_deref().is_some_and(|b| b.is_file());
    let version = bin
        .as_deref()
        .and_then(|b| run_version_cmd(b, &["--version"]));
    let home = user_home_dir().unwrap_or_default();
    let claude_dir = home.join(".claude");
    let creds_file = claude_dir.join(".credentials.json");
    let has_creds_file = creds_file.is_file();

    let mut account_email = String::new();
    let mut subscription = String::new();
    let mut mcp_servers: Vec<String> = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(home.join(".claude.json")) {
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(oa) = doc.get("oauthAccount").and_then(Value::as_object) {
                account_email = oa
                    .get("emailAddress")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                subscription = oa
                    .get("billingType")
                    .or_else(|| oa.get("subscriptionType"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
            }
            if let Some(mcps) = doc.get("mcpServers").and_then(Value::as_object) {
                mcp_servers = mcps.keys().cloned().collect();
                mcp_servers.sort();
            }
        }
    }
    if subscription.is_empty() && has_creds_file {
        if let Ok(raw) = std::fs::read_to_string(&creds_file) {
            if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
                subscription = doc
                    .pointer("/claudeAiOauth/subscriptionType")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
            }
        }
    }

    let mut env_keys: Vec<String> = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(claude_dir.join("settings.json")) {
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(env_obj) = doc.get("env").and_then(Value::as_object) {
                for (k, v) in env_obj {
                    if !v.as_str().unwrap_or_default().is_empty() {
                        env_keys.push(k.clone());
                    }
                }
            }
        }
    }
    let has_api_key = std::env::var_os("ANTHROPIC_API_KEY").is_some_and(|v| !v.is_empty())
        || env_keys.iter().any(|k| k == "ANTHROPIC_API_KEY");
    let has_auth_token = std::env::var_os("ANTHROPIC_AUTH_TOKEN").is_some_and(|v| !v.is_empty())
        || env_keys.iter().any(|k| k == "ANTHROPIC_AUTH_TOKEN");
    let has_account = has_creds_file || !account_email.is_empty();
    let has_token = has_api_key || has_auth_token;
    let auth_mode = match (has_account, has_token) {
        (true, true) => "both",
        (true, false) => "account",
        (false, true) => "token",
        (false, false) => "unconfigured",
    };

    let meta = json!({
        "installed": installed,
        "version": version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "auth_mode": auth_mode,
        "account_email": account_email,
        "subscription": subscription,
        "has_account": has_account,
        "has_api_key": has_api_key,
        "has_auth_token": has_auth_token,
        "env_keys": env_keys,
        "mcp_servers": mcp_servers,
        "update_cmd": "claude update",
    });
    if let Ok(mut cache) = claude_cache().lock() {
        *cache = Some((Instant::now(), meta.clone()));
    }
    attach_update_info("claude", meta)
}

#[cfg(not(test))]
fn find_opencode_binary() -> Option<PathBuf> {
    if let Some(env_bin) = std::env::var_os("OPENCODE_BIN").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(env_bin);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        let candidates: Vec<PathBuf> = if cfg!(windows) {
            let mut v = vec![h.join(".opencode").join("bin").join("opencode.exe")];
            let roaming = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| h.join("AppData").join("Roaming"));
            v.push(roaming.join("npm").join("opencode.cmd"));
            v
        } else {
            vec![
                h.join(".opencode").join("bin").join("opencode"),
                h.join(".local").join("bin").join("opencode"),
            ]
        };
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        let names: &[&str] = if cfg!(windows) {
            &["opencode.exe", "opencode.cmd", "opencode"]
        } else {
            &["opencode"]
        };
        for dir in std::env::split_paths(&path) {
            for name in names {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

#[cfg(not(test))]
fn parse_opencode_models_verbose(raw: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut header: Option<String> = None;
    let mut buf = String::new();
    let mut depth: i32 = 0;
    let mut in_json = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if !in_json {
            if trimmed == "{" || trimmed.starts_with('{') {
                buf.clear();
                buf.push_str(line);
                buf.push('\n');
                depth = opencode_brace_delta(line);
                if depth <= 0 {
                    if let Ok(v) = serde_json::from_str::<Value>(&buf) {
                        if let Some(m) = opencode_model_entry(header.as_deref(), &v) {
                            out.push(m);
                        }
                    }
                    header = None;
                    buf.clear();
                } else {
                    in_json = true;
                }
            } else if !trimmed.is_empty() && trimmed.contains('/') && !trimmed.contains(' ') {
                header = Some(trimmed.to_string());
            }
        } else {
            buf.push_str(line);
            buf.push('\n');
            depth += opencode_brace_delta(line);
            if depth <= 0 {
                in_json = false;
                if let Ok(v) = serde_json::from_str::<Value>(&buf) {
                    if let Some(m) = opencode_model_entry(header.as_deref(), &v) {
                        out.push(m);
                    }
                }
                header = None;
                buf.clear();
            }
        }
    }
    out
}

#[cfg(not(test))]
fn opencode_brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

#[cfg(not(test))]
fn opencode_model_entry(header: Option<&str>, v: &Value) -> Option<Value> {
    let raw_id = v.get("id").and_then(Value::as_str).unwrap_or("");
    let provider = v
        .get("providerID")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| header.and_then(|h| h.split('/').next()).map(String::from))
        .unwrap_or_default();
    let full_id = match header {
        Some(h) if h.contains('/') => h.to_string(),
        _ if !provider.is_empty() && !raw_id.is_empty() => format!("{provider}/{raw_id}"),
        _ if !raw_id.is_empty() => raw_id.to_string(),
        _ => return None,
    };
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_id)
        .to_string();
    let ci = v.pointer("/cost/input").and_then(Value::as_f64);
    let co = v.pointer("/cost/output").and_then(Value::as_f64);
    let free = match (ci, co) {
        (Some(i), Some(o)) => i == 0.0 && o == 0.0,
        _ => full_id.ends_with("-free") || full_id.ends_with(":free"),
    };
    let context = v.pointer("/limit/context").and_then(Value::as_u64);
    let output = v.pointer("/limit/output").and_then(Value::as_u64);
    let mut variants: Vec<String> = v
        .get("variants")
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    variants.sort();
    Some(json!({
        "id": full_id,
        "name": name,
        "provider": provider,
        "free": free,
        "context": context,
        "output": output,
        "variants": variants,
    }))
}

/// Délai maximal accordé à la mise à jour d'un harnais : `hermes update`
/// effectue un snapshot multi-profils, un `git pull`, un `uv sync` Python,
/// les dépendances Node, le build TUI + Web UI + app desktop et la sync des skills
/// (~13 min mesurées sur Windows).
fn harness_update_timeout(harness: &str) -> std::time::Duration {
    match harness {
        "hermes" => std::time::Duration::from_secs(1200),
        _ => std::time::Duration::from_secs(180),
    }
}

#[cfg(not(test))]
fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let mut tk = crate::probe::system_command("taskkill");
        crate::probe::probe_hidden_cmd(&mut tk);
        let _ = tk
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(test))]
fn run_cmd_with_timeout(
    cmd: &mut std::process::Command,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("impossible de lancer la commande : {e}"))?;
    let out_reader = child.stdout.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let err_reader = child.stderr.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            buf
        })
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_process_tree(&mut child);
                    let stdout = out_reader.and_then(|h| h.join().ok()).unwrap_or_default();
                    let stderr = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
                    let last_line = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&stdout),
                        String::from_utf8_lossy(&stderr)
                    )
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|l| l.chars().take(160).collect::<String>());
                    return Err(match last_line {
                        Some(tail) => format!(
                            "d\u{00e9}lai d\u{00e9}pass\u{00e9} ({} s) — commande interrompue (derni\u{00e8}re \u{00e9}tape : {tail})",
                            timeout.as_secs()
                        ),
                        None => format!(
                            "d\u{00e9}lai d\u{00e9}pass\u{00e9} ({} s) — commande interrompue",
                            timeout.as_secs()
                        ),
                    });
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("attente processus : {e}")),
        }
    };
    let stdout = out_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

/// Détecte un faux exécutable Windows `.exe` laissé par npm 12+ quand les scripts
/// `postinstall` sont ignorés par défaut (ex. fichier texte `echo "Error: ..."`
/// de quelques centaines d'octets sans en-tête PE `MZ`).
fn is_broken_windows_exe_stub(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() >= 4096 {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    !bytes.starts_with(b"MZ")
}

/// Sous Windows, si npm 12+ a sauté le script `postinstall` d'`opencode-ai` ou
/// `@anthropic-ai/claude-code`, exécute automatiquement le script d'installation
/// du binaire natif (`postinstall.mjs` / `install.cjs`) pour éviter la popup
/// « Application 16 bits non prise en charge ».
#[cfg(not(test))]
fn repair_npm_native_stub(harness: &str) {
    if !cfg!(windows) {
        return;
    }
    let Some((pkg_rel, bin_rel, script_rel)) = (match harness {
        "opencode" => Some(("opencode-ai", "bin\\opencode.exe", "postinstall.mjs")),
        "claude" => Some((
            "@anthropic-ai\\claude-code",
            "bin\\claude.exe",
            "install.cjs",
        )),
        _ => None,
    }) else {
        return;
    };
    let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) else {
        return;
    };
    let pkg_dir = PathBuf::from(appdata)
        .join("npm")
        .join("node_modules")
        .join(pkg_rel);
    let exe_path = pkg_dir.join(bin_rel);
    let script_path = pkg_dir.join(script_rel);
    if !is_broken_windows_exe_stub(&exe_path) || !script_path.is_file() {
        return;
    }
    let mut cmd = std::process::Command::new("node");
    crate::probe::probe_hidden_cmd(&mut cmd);
    cmd.current_dir(&pkg_dir).arg(&script_path);
    let _ = run_cmd_with_timeout(&mut cmd, Duration::from_secs(60));
}

#[cfg(not(test))]
pub fn probe_opencode_meta() -> Value {
    if let Ok(cache) = opencode_cache().lock() {
        if let Some((ts, cached)) = cache.as_ref() {
            if ts.elapsed() < HARNESS_CACHE_TTL {
                return attach_update_info("opencode", cached.clone());
            }
        }
    }
    repair_npm_native_stub("opencode");
    let bin = find_opencode_binary();
    let installed = bin.is_some();
    let version = bin
        .as_deref()
        .and_then(|b| run_version_cmd(b, &["--version"]));
    let models = bin
        .as_deref()
        .and_then(|b| {
            let mut cmd = std::process::Command::new(b);
            crate::probe::probe_hidden_cmd(&mut cmd);
            cmd.args(["models", "--verbose"]);
            run_cmd_with_timeout(&mut cmd, Duration::from_secs(15)).ok()
        })
        .filter(|o| o.status.success())
        .map(|o| parse_opencode_models_verbose(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    let free_count = models
        .iter()
        .filter(|m| m.get("free").and_then(Value::as_bool).unwrap_or(false))
        .count();
    let total_count = models.len();
    let meta = json!({
        "installed": installed,
        "version": version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "models": models,
        "free_count": free_count,
        "total_count": total_count,
        "update_cmd": "opencode upgrade",
    });
    if let Ok(mut cache) = opencode_cache().lock() {
        *cache = Some((Instant::now(), meta.clone()));
    }
    attach_update_info("opencode", meta)
}

#[cfg(not(test))]
fn find_grokbot_binary() -> Option<PathBuf> {
    if let Some(env_bin) = std::env::var_os("GROKBOT_BIN").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(env_bin);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        let candidates: Vec<PathBuf> = if cfg!(windows) {
            let mut v = vec![
                h.join(".grokbot").join("bin").join("grokbot.exe"),
                h.join(".cargo").join("bin").join("grokbot.exe"),
            ];
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                v.push(
                    PathBuf::from(local)
                        .join("Programs")
                        .join("grokbot")
                        .join("grokbot.exe"),
                );
            }
            let roaming = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| h.join("AppData").join("Roaming"));
            v.push(roaming.join("npm").join("grokbot.cmd"));
            v.push(roaming.join("npm").join("grok.cmd"));
            v
        } else {
            vec![
                h.join(".grokbot").join("bin").join("grokbot"),
                h.join(".cargo").join("bin").join("grokbot"),
                h.join(".local").join("bin").join("grokbot"),
                h.join(".local").join("bin").join("grok"),
            ]
        };
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        let names: &[&str] = if cfg!(windows) {
            &[
                "grokbot.exe",
                "grokbot.cmd",
                "grokbot",
                "grok.exe",
                "grok.cmd",
                "grok",
            ]
        } else {
            &["grokbot", "grok"]
        };
        for dir in std::env::split_paths(&path) {
            for name in names {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

#[cfg(not(test))]
pub fn probe_grokbot_meta() -> Value {
    if let Ok(cache) = grokbot_cache().lock() {
        if let Some((ts, cached)) = cache.as_ref() {
            if ts.elapsed() < HARNESS_CACHE_TTL {
                return attach_update_info("grokbot", cached.clone());
            }
        }
    }
    let bin = find_grokbot_binary();
    let installed = bin.is_some();
    let version = bin
        .as_deref()
        .and_then(|b| run_version_cmd(b, &["--version"]));
    let has_api_key = std::env::var_os("XAI_API_KEY").is_some_and(|v| !v.is_empty());
    let meta = json!({
        "installed": installed,
        "version": version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "has_api_key": has_api_key,
        "models": ["grok-4", "grok-4-fast", "grok-code-fast-1", "grok-3", "grok-3-mini"],
    });
    if let Ok(mut cache) = grokbot_cache().lock() {
        *cache = Some((Instant::now(), meta.clone()));
    }
    attach_update_info("grokbot", meta)
}

#[cfg(not(test))]
fn fetch_https_json(url: &str) -> Option<Value> {
    let mut c = crate::probe::system_command("curl");
    crate::probe::probe_hidden_cmd(&mut c);
    let out = c
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "-m",
            "8",
            "-H",
            "User-Agent: mcp-control",
            url,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout).ok()
}

#[cfg(not(test))]
pub fn check_harness_update(harness: &str, current_version: Option<&str>) -> Value {
    let (latest, note): (Option<String>, Option<String>) = match harness {
        "claude" => {
            let v = fetch_https_json("https://registry.npmjs.org/@anthropic-ai/claude-code/latest")
                .and_then(|d| d.get("version").and_then(Value::as_str).map(String::from));
            (v, None)
        }
        "hermes" => {
            // Aligne la vérification sur le CLI officiel `hermes update --check` (respecte le canal
            // configuré stable/canary/main et le commit local), avec repli GitHub/PyPI si absent.
            let root = hermes_home_dir();
            let cli_check = find_hermes_binary().and_then(|b| {
                let env = [
                    ("HERMES_HOME", root.as_os_str()),
                    ("PYTHONIOENCODING", std::ffi::OsStr::new("utf-8")),
                ];
                run_cmd_capture(&b, &["update", "--check"], Duration::from_secs(20), &env)
                    .map(|out| parse_hermes_update_check(&out, current_version))
            });
            if let Some((latest, up_to_date, note)) = cli_check {
                if latest.is_some() || up_to_date.is_some() {
                    let avail = match (up_to_date, latest.as_deref(), current_version) {
                        (Some(true), _, _) => false,
                        (Some(false), _, _) => true,
                        (None, Some(l), Some(c)) => crate::manage::version_newer(l, c),
                        _ => false,
                    };
                    if let Ok(mut map) = update_cache().lock() {
                        map.insert(
                            "hermes".to_string(),
                            UpdateInfo {
                                latest_version: latest.clone(),
                                update_available: avail,
                                note: note.clone(),
                            },
                        );
                    }
                    return json!({
                        "harness": "hermes",
                        "current_version": current_version,
                        "latest_version": latest,
                        "update_available": avail,
                        "note": note,
                    });
                }
            }
            let v = fetch_https_json(
                "https://api.github.com/repos/NousResearch/hermes-agent/releases/latest",
            )
            .and_then(|d| {
                d.get("tag_name")
                    .and_then(Value::as_str)
                    .map(|s| s.trim_start_matches('v').to_string())
            })
            .or_else(|| {
                fetch_https_json("https://pypi.org/pypi/hermes-agent/json").and_then(|d| {
                    d.pointer("/info/version")
                        .and_then(Value::as_str)
                        .map(String::from)
                })
            });
            (v, None)
        }
        "antigravity" => {
            let v = find_agy_binary().and_then(|b| run_version_cmd(&b, &["update", "--check"]));
            (
                v.or_else(|| current_version.map(String::from)),
                Some("V\u{00e9}rification via agy CLI".to_string()),
            )
        }
        "autoclaw" | "zcode" => (
            current_version.map(String::from),
            Some(
                if cfg!(any(windows, target_os = "macos")) {
                    "Mise \u{00e0} jour g\u{00e9}r\u{00e9}e par l'application desktop Zcode"
                } else {
                    "Linux : mise \u{00e0} jour par r\u{00e9}installation du paquet Zcode"
                }
                .to_string(),
            ),
        ),
        "opencode" => {
            let v = fetch_https_json("https://registry.npmjs.org/opencode-ai/latest")
                .and_then(|d| d.get("version").and_then(Value::as_str).map(String::from));
            (v, None)
        }
        "grokbot" => {
            let v = fetch_https_json("https://registry.npmjs.org/grokbot/latest")
                .and_then(|d| d.get("version").and_then(Value::as_str).map(String::from));
            (v, None)
        }
        _ => (None, None),
    };
    let avail = match (latest.as_deref(), current_version) {
        (Some(l), Some(c)) => crate::manage::version_newer(l, c),
        _ => false,
    };
    if let Ok(mut map) = update_cache().lock() {
        map.insert(
            harness.to_string(),
            UpdateInfo {
                latest_version: latest.clone(),
                update_available: avail,
                note: note.clone(),
            },
        );
    }
    json!({
        "harness": harness,
        "current_version": current_version,
        "latest_version": latest,
        "update_available": avail,
        "note": note,
    })
}

#[cfg(not(test))]
fn install_command_for(harness: &str) -> Option<(PathBuf, Vec<String>)> {
    let ps = |script: &str| {
        (
            PathBuf::from("powershell"),
            vec![
                "-NoProfile".into(),
                "-ExecutionPolicy".into(),
                "Bypass".into(),
                "-Command".into(),
                script.into(),
            ],
        )
    };
    let sh = |script: &str| (PathBuf::from("sh"), vec!["-c".into(), script.into()]);
    let npm = |pkg: &str| {
        (
            PathBuf::from(if cfg!(windows) { "npm.cmd" } else { "npm" }),
            vec![
                "install".into(),
                "-g".into(),
                "--ignore-scripts=false".into(),
                "--no-audit".into(),
                "--no-fund".into(),
                pkg.into(),
            ],
        )
    };
    match harness {
        "claude" => Some(if cfg!(windows) {
            ps("irm https://claude.ai/install.ps1 | iex")
        } else {
            sh("curl -fsSL https://claude.ai/install.sh | bash")
        }),
        "hermes" => Some(if cfg!(windows) {
            ps("irm https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.ps1 | iex")
        } else {
            sh("curl -fsSL https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.sh | bash")
        }),
        "antigravity" => Some(if cfg!(windows) {
            ps("irm https://antigravity.google/cli/install.ps1 | iex")
        } else {
            sh("curl -fsSL https://antigravity.google/cli/install.sh | bash")
        }),
        "opencode" => Some(if cfg!(windows) {
            npm("opencode-ai@latest")
        } else {
            sh("curl -fsSL https://opencode.ai/install | bash")
        }),
        "grokbot" => Some(npm("grokbot@latest")),
        _ => None,
    }
}

#[cfg(not(test))]
pub fn run_harness_update(harness: &str) -> Result<Value, String> {
    if harness == "autoclaw" || harness == "zcode" {
        return Ok(json!({
            "harness": harness,
            "updated": false,
            "docs_url": "https://zcode.z.ai",
            "output": if cfg!(any(windows, target_os = "macos")) {
                "Zcode est une application desktop : t\u{00e9}l\u{00e9}chargez ou mettez \u{00e0} jour Zcode depuis https://zcode.z.ai puis actualisez la sonde."
            } else {
                "Linux : t\u{00e9}l\u{00e9}chargez le paquet Zcode officiel (https://zcode.z.ai) puis actualisez la sonde."
            },
        }));
    }
    let (bin, args): (PathBuf, Vec<String>) = match harness {
        "claude" => match find_claude_binary() {
            Some(b) => (b, vec!["update".into()]),
            None => install_command_for("claude").unwrap(),
        },
        "hermes" => match find_hermes_binary() {
            Some(b) => (b, vec!["update".into(), "--yes".into()]),
            None => install_command_for("hermes").unwrap(),
        },
        "antigravity" => match find_agy_binary() {
            Some(b) => (b, vec!["update".into()]),
            None => install_command_for("antigravity").unwrap(),
        },
        "opencode" => match find_opencode_binary() {
            Some(b) => (b, vec!["upgrade".into()]),
            None => install_command_for("opencode").unwrap(),
        },
        "grokbot" => install_command_for("grokbot").unwrap(),
        other => return Err(format!("harnais inconnu : {other}")),
    };
    repair_npm_native_stub(harness);
    let mut cmd = std::process::Command::new(&bin);
    crate::probe::probe_hidden_cmd(&mut cmd);
    // npm 12+ ignore les scripts `postinstall` par défaut : on force leur
    // exécution pour que `claude update` / `opencode upgrade` / `npm install -g`
    // téléchargent bien le vrai binaire natif Windows 64 bits.
    cmd.env("npm_config_ignore_scripts", "false");
    if harness == "hermes" {
        cmd.env("HERMES_HOME", hermes_home_dir())
            .env("PYTHONIOENCODING", "utf-8");
    }
    cmd.args(&args);
    let out = run_cmd_with_timeout(&mut cmd, harness_update_timeout(harness))
        .map_err(|e| format!("{} : {e}", bin.display()))?;
    repair_npm_native_stub(harness);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    invalidate_cache(harness);
    if !out.status.success() {
        return Err(if combined.is_empty() {
            format!(
                "mise \u{00e0} jour {harness} \u{00e9}chou\u{00e9}e (code {:?})",
                out.status.code()
            )
        } else {
            combined
        });
    }
    Ok(json!({
        "harness": harness,
        "updated": true,
        "output": if combined.is_empty() { format!("{harness} mis \u{00e0} jour") } else { combined },
    }))
}

#[cfg(test)]
mod tests {
    use super::{parse_hermes_update_check, parse_hermes_version_output};

    #[test]
    fn parse_hermes_version_real_cli_output() {
        let sample = "\
Hermes Agent v0.23.6 (2026.9.24) · stable · local a6d60eda2aa6
Install directory: C:\\Users\\Deamon\\AppData\\Local\\hermes\\hermes-agent
Install method: git
Python: 3.14.9
OpenAI SDK: 2.54.0
Up to date
";
        let info = parse_hermes_version_output(sample);
        assert_eq!(info.version.as_deref(), Some("0.23.6"));
        assert_eq!(info.channel.as_deref(), Some("stable"));
        assert_eq!(info.commit.as_deref(), Some("a6d60eda2aa6"));
        assert_eq!(info.install_method.as_deref(), Some("git"));
        assert_eq!(info.python_version.as_deref(), Some("3.14.9"));
        assert_eq!(info.cli_up_to_date, Some(true));
    }

    #[test]
    fn parse_hermes_update_check_real_cli_output() {
        let up_to_date = "\
→ Update channel: stable
✓ Up to date with the latest release (stable v0.23.6 (a6d60eda2aa6)).
";
        let (latest, ok, note) = parse_hermes_update_check(up_to_date, Some("0.23.6"));
        assert_eq!(latest.as_deref(), Some("0.23.6"));
        assert_eq!(ok, Some(true));
        assert!(note.as_deref().unwrap_or("").contains("stable"));

        let outdated = "\
→ Update channel: stable
Update available: v0.24.0
";
        let (latest2, ok2, note2) = parse_hermes_update_check(outdated, Some("0.23.6"));
        assert_eq!(latest2.as_deref(), Some("0.24.0"));
        assert_eq!(ok2, Some(false));
        assert!(note2.as_deref().unwrap_or("").contains("stable"));
    }

    #[test]
    fn detecte_stub_exe_npm12_non_pe() {
        let dir = std::env::temp_dir().join(format!("mcc_stub_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let stub = dir.join("opencode.exe");
        std::fs::write(&stub, b"echo \"Error: postinstall not run\"\nexit 1\n").unwrap();
        assert!(super::is_broken_windows_exe_stub(&stub));

        let pe = dir.join("real.exe");
        std::fs::write(&pe, b"MZ\x90\x00\x03\x00\x00\x00").unwrap();
        assert!(!super::is_broken_windows_exe_stub(&pe));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn timeout_update_hermes_suffisant() {
        assert!(super::harness_update_timeout("hermes").as_secs() >= 1200);
        assert!(super::harness_update_timeout("claude").as_secs() >= 180);
        assert!(super::harness_update_timeout("opencode").as_secs() >= 180);
    }
}
