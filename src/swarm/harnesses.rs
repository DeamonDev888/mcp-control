//! Sondes locales, versions et mises à jour des harnais natifs (**Hermes**,
//! **Claude Code**, **Antigravity**, **AutoClaw**).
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
fn hermes_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(not(test))]
fn claude_cache() -> &'static Mutex<Option<(Instant, Value)>> {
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
        }
        if harness == "all" || harness == "claude" {
            if let Ok(mut c) = claude_cache().lock() {
                *c = None;
            }
        }
        if harness == "all" || harness == "autoclaw" {
            super::autoclaw::invalidate_cache();
        }
    }
    #[cfg(test)]
    let _ = harness;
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
            "binary": "C:\\Users\\u\\.local\\bin\\hermes.exe",
            "profilesRoot": "C:\\Users\\u\\.hermes",
            "count": 2,
            "profiles": [
                {
                    "name": "default",
                    "is_default": true,
                    "path": "C:\\Users\\u\\.hermes",
                    "provider": "zai",
                    "model": "glm-5.4",
                    "base_url": "https://api.z.ai/api/paas/v4",
                    "env_keys": ["ZAI_API_KEY", "OPENROUTER_API_KEY"]
                },
                {
                    "name": "veille",
                    "is_default": false,
                    "path": "C:\\Users\\u\\.hermes\\profiles\\veille",
                    "provider": "openrouter",
                    "model": "deepseek-chat",
                    "base_url": "",
                    "env_keys": ["OPENROUTER_API_KEY"]
                }
            ],
            "update_cmd": "hermes update",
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
pub fn check_harness_update(harness: &str, current_version: Option<&str>) -> Value {
    let latest = match harness {
        "claude" => Some("2.1.15".to_string()),
        "hermes" => Some("0.9.2".to_string()),
        "antigravity" => Some("1.5.24".to_string()),
        "autoclaw" => current_version.map(String::from),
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
    if !matches!(harness, "claude" | "hermes" | "antigravity" | "autoclaw") {
        return Err(format!("harnais inconnu : {harness}"));
    }
    Ok(json!({
        "harness": harness,
        "updated": true,
        "output": format!("simulation update {harness} OK"),
    }))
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

#[cfg(not(test))]
fn run_version_cmd(bin: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(bin);
    crate::probe::probe_hidden_cmd(&mut cmd);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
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
    if let Some(h) = user_home_dir() {
        for rel in [
            ".local/bin/hermes.exe",
            ".local/bin/hermes",
            ".hermes/venv/Scripts/hermes.exe",
            ".hermes/venv/bin/hermes",
        ] {
            let p = h.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if cfg!(windows) {
        find_on_path(&["hermes.exe", "hermes.cmd", "hermes.bat", "hermes"])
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
fn parse_hermes_yaml_model(path: &Path) -> (String, String, String) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (String::new(), String::new(), String::new());
    };
    let mut in_model = false;
    let mut provider = String::new();
    let mut model = String::new();
    let mut base_url = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            in_model = trimmed == "model:";
            continue;
        }
        if in_model {
            if let Some((k, v)) = trimmed.split_once(':') {
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match k.trim() {
                    "provider" => provider = val,
                    "default" => model = val,
                    "base_url" => base_url = val,
                    _ => {}
                }
            }
        }
    }
    (provider, model, base_url)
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
    let version = bin
        .as_deref()
        .and_then(|b| run_version_cmd(b, &["--version"]));
    let root = user_home_dir()
        .map(|h| h.join(".hermes"))
        .unwrap_or_default();
    let mut profiles = Vec::new();
    if root.is_dir() {
        let (provider, model, base_url) = parse_hermes_yaml_model(&root.join("config.yaml"));
        let env_keys = read_env_key_names(&root.join(".env"));
        if !provider.is_empty() || !model.is_empty() || !env_keys.is_empty() {
            profiles.push(json!({
                "name": "default",
                "is_default": true,
                "path": root.display().to_string(),
                "provider": provider,
                "model": model,
                "base_url": base_url,
                "env_keys": env_keys,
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
                    let dir = e.path();
                    let (provider, model, base_url) =
                        parse_hermes_yaml_model(&dir.join("config.yaml"));
                    let env_keys = read_env_key_names(&dir.join(".env"));
                    Some(json!({
                        "name": name,
                        "is_default": false,
                        "path": dir.display().to_string(),
                        "provider": provider,
                        "model": model,
                        "base_url": base_url,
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
        "version": version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "profilesRoot": root.display().to_string(),
        "count": profiles.len(),
        "profiles": profiles,
        "update_cmd": "hermes update",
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
        "autoclaw" => (
            current_version.map(String::from),
            Some(
                if cfg!(any(windows, target_os = "macos")) {
                    "Mise \u{00e0} jour g\u{00e9}r\u{00e9}e par l'application desktop AutoClaw"
                } else {
                    "Linux : mise \u{00e0} jour par r\u{00e9}installation du paquet AutoClaw"
                }
                .to_string(),
            ),
        ),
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
pub fn run_harness_update(harness: &str) -> Result<Value, String> {
    let (bin, args): (PathBuf, &[&str]) = match harness {
        "claude" => (
            find_claude_binary()
                .ok_or_else(|| "CLI claude introuvable sur cette machine".to_string())?,
            &["update"],
        ),
        "hermes" => (
            find_hermes_binary()
                .ok_or_else(|| "CLI hermes introuvable sur cette machine".to_string())?,
            &["update"],
        ),
        "antigravity" => {
            let bin = find_agy_binary()
                .ok_or_else(|| "CLI agy introuvable sur cette machine".to_string())?;
            (bin, &["update"])
        }
        "autoclaw" => {
            return Ok(json!({
                "harness": "autoclaw",
                "updated": false,
                "output": if cfg!(any(windows, target_os = "macos")) {
                    "AutoClaw se met \u{00e0} jour directement depuis sa fen\u{00ea}tre desktop (ouvrez un profil AutoClaw)."
                } else {
                    "Linux : AutoClaw n'a pas de mise \u{00e0} jour en ligne de commande. R\u{00e9}installez le paquet plus r\u{00e9}cent (site officiel Z.AI) puis relancez la sonde ; mcp-control ne t\u{00e9}l\u{00e9}charge pas cet installeur."
                },
            }));
        }
        other => return Err(format!("harnais inconnu : {other}")),
    };
    let mut cmd = std::process::Command::new(&bin);
    crate::probe::probe_hidden_cmd(&mut cmd);
    let out = cmd
        .args(args)
        .output()
        .map_err(|e| format!("impossible de lancer {} : {e}", bin.display()))?;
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
