use super::*;

#[cfg(not(test))]
pub(super) const ANTIGRAVITY_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);

#[cfg(not(test))]
pub(super) fn antigravity_meta_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub(super) fn agy_model_tier(id: &str) -> &'static str {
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

pub(super) fn antigravity_fallback_models() -> Vec<Value> {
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
pub(super) fn probe_antigravity_meta() -> Value {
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
pub(super) fn refresh_antigravity_meta() -> Value {
    probe_antigravity_meta()
}

#[cfg(not(test))]
pub(super) fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(not(test))]
pub(super) fn find_agy_binary() -> Option<PathBuf> {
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
pub(super) fn run_agy_short(bin: &Path, args: &[&str], timeout_ms: u64) -> Option<String> {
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

pub(super) fn parse_agy_usage(raw: &str) -> Vec<Value> {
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

pub(super) fn compute_agy_auth_mode(
    logged_in: bool,
    has_api_key: bool,
    has_adc: bool,
) -> &'static str {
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
pub(super) fn agy_env_file_path() -> Option<PathBuf> {
    user_home_dir().map(|h| h.join(".gemini").join("antigravity-cli").join(".env"))
}

#[cfg(not(test))]
pub(super) fn read_env_file_value(path: &Path, key: &str) -> Option<String> {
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
pub(super) fn upsert_env_file_entries(
    path: &Path,
    updates: &[(&str, Option<&str>)],
) -> Result<(), String> {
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
pub(super) fn agy_env_or_file(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    agy_env_file_path().and_then(|p| read_env_file_value(&p, key))
}

#[cfg(not(test))]
pub(super) fn read_agy_account_email() -> Option<String> {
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
pub(super) fn detect_agy_env_flags() -> (bool, bool, Option<String>) {
    let has_adc = agy_env_or_file("GOOGLE_APPLICATION_CREDENTIALS").is_some();
    let has_api_key = agy_env_or_file("GEMINI_API_KEY").is_some();
    let agy_account = agy_env_or_file("AGY_ACCOUNT");
    (has_api_key, has_adc, agy_account)
}

#[cfg(not(test))]
pub(super) fn list_global_agy_skills() -> Vec<String> {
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
pub(super) fn parse_agy_models(raw: &str) -> Vec<Value> {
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
pub(super) fn agy_probing_flag() -> &'static std::sync::atomic::AtomicBool {
    static FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &FLAG
}

#[cfg(not(test))]
pub(super) fn spawn_agy_meta_refresh(bin: PathBuf) {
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
pub(super) fn probe_antigravity_meta() -> Value {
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
pub(super) fn refresh_antigravity_meta() -> Value {
    if let Ok(mut cache) = antigravity_meta_cache().lock() {
        *cache = None;
    }
    probe_antigravity_meta()
}

#[cfg(test)]
pub(super) fn agy_launch_login(_account: Option<&str>) -> Value {
    json!({
        "ok": true,
        "launched": true,
        "manual_required": false,
        "command": "agy",
        "message": "Fenêtre de connexion Antigravity lancée (test).",
    })
}

#[cfg(not(test))]
pub(super) fn agy_launch_login(account: Option<&str>) -> Value {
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
pub(super) fn agy_perform_logout() -> Value {
    json!({
        "ok": true,
        "removed_files": [],
        "message": "Déconnexion Antigravity effectuée (test).",
        "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
    })
}

#[cfg(not(test))]
pub(super) fn agy_perform_logout() -> Value {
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
        "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", meta),
    })
}

#[cfg(test)]
pub(super) fn agy_save_credentials(_state: &Arc<AppState>, req: &Value) -> Value {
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
        "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", probe_antigravity_meta()),
    })
}

#[cfg(not(test))]
pub(super) fn agy_save_credentials(state: &Arc<AppState>, req: &Value) -> Value {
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
        "antigravity": crate::swarm::harnesses::attach_update_info("antigravity", meta),
    })
}
