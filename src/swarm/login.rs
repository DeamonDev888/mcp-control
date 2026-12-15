//! Sessions de connexion OAuth interactives (capture de l'URL de login, envoi de code
//! sur stdin, suivi non bloquant et déconnexion) pour les harnais CLI :
//! **Antigravity (`agy`)**, **Claude Code (`claude`)** et **AutoClaw / `zcode`**.

use crate::types::AppState;
use serde_json::{json, Value};
use std::sync::Arc;

#[cfg(not(test))]
use super::detect::{detect_server, SwarmKind};
#[cfg(not(test))]
use crate::types::lockv;
#[cfg(not(test))]
use std::collections::HashMap;
#[cfg(not(test))]
use std::io::{Read, Write};
#[cfg(not(test))]
use std::path::PathBuf;
#[cfg(not(test))]
use std::process::{Child, ChildStdin, Command, Stdio};
#[cfg(not(test))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(test))]
use std::sync::{Mutex, OnceLock};
#[cfg(not(test))]
use std::time::{Duration, Instant};

#[cfg(not(test))]
const SESSION_TTL: Duration = Duration::from_secs(300);
#[cfg(not(test))]
const MAX_OUTPUT_BYTES: usize = 32 * 1024;
#[cfg(not(test))]
const POLL_STEP: Duration = Duration::from_millis(80);
#[cfg(not(test))]
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

/// Supprime les séquences ANSI CSI/OSC d'une sortie terminal.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for nc in chars.by_ref() {
                    if ('@'..='~').contains(&nc) {
                        break;
                    }
                }
                continue;
            }
            if matches!(chars.peek(), Some(']')) {
                chars.next();
                while let Some(nc) = chars.next() {
                    if nc == '\x07' {
                        break;
                    }
                    if nc == '\x1b' && matches!(chars.peek(), Some('\\')) {
                        chars.next();
                        break;
                    }
                }
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Extrait la première URL OAuth (`https://...`) d'une sortie CLI.
pub fn extract_login_url(raw: &str) -> Option<String> {
    let clean = strip_ansi(raw);
    for token in clean.split_whitespace() {
        let trimmed = token
            .trim_start_matches(['(', '[', '<', '"', '\'', '`'])
            .trim_end_matches([')', ']', '>', '"', '\'', '`', '.', ',', ';', ':']);
        if (trimmed.starts_with("https://") || trimmed.starts_with("http://127.0.0.1"))
            && trimmed.len() > 12
        {
            return Some(trimmed.to_string());
        }
    }
    None
}

#[cfg(not(test))]
struct LiveLogin {
    harness: String,
    command: String,
    child: Child,
    stdin: Option<ChildStdin>,
    buffer: Arc<Mutex<String>>,
    created_at: Instant,
    status: String,
    exit_code: Option<i32>,
    error: Option<String>,
}

#[cfg(not(test))]
fn sessions() -> &'static Mutex<HashMap<String, LiveLogin>> {
    static STORE: OnceLock<Mutex<HashMap<String, LiveLogin>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(not(test))]
fn reap_expired(map: &mut HashMap<String, LiveLogin>) {
    let expired: Vec<String> = map
        .iter()
        .filter(|(_, s)| s.created_at.elapsed() >= SESSION_TTL)
        .map(|(k, _)| k.clone())
        .collect();
    for id in expired {
        if let Some(mut s) = map.remove(&id) {
            let _ = s.child.kill();
            let _ = s.child.wait();
        }
    }
}

#[cfg(not(test))]
fn spawn_pipe_reader(pipe: Option<impl Read + Send + 'static>, buf: Arc<Mutex<String>>) {
    let Some(mut reader) = pipe else {
        return;
    };
    std::thread::spawn(move || {
        let mut chunk = [0u8; 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&chunk[..n]);
                    if let Ok(mut guard) = buf.lock() {
                        if guard.len() < MAX_OUTPUT_BYTES {
                            guard.push_str(&text);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(not(test))]
fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(not(test))]
#[allow(unused_variables)]
fn find_binary(
    env_vars: &[&str],
    unix_local: Option<&str>,
    win_rel: Option<&[&str]>,
    names: &[&str],
) -> Option<PathBuf> {
    for var in env_vars {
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
    if let Some(segs) = win_rel {
        if let Some(local) = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
        {
            let mut p = local;
            for seg in segs {
                p = p.join(seg);
            }
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(not(windows))]
    if let (Some(home), Some(rel)) = (user_home_dir(), unix_local) {
        let p = home.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    let path_var = std::env::var_os("PATH")?;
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
fn find_autoclaw_runtime(state: &Arc<AppState>) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let env_bin = std::env::var("ZCODE_BIN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("AUTOCLAW_BIN")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    let env_eng = std::env::var("ZCODE_ENGINE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("AUTOCLAW_ENGINE")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    let workspace: Option<PathBuf> = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .filter_map(detect_server)
            .find(|m| m.kind == SwarmKind::Instance && m.workspace.is_some())
            .and_then(|m| m.workspace)
            .map(PathBuf::from)
    };

    let bin = env_bin
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            find_binary(
                &["ZCODE_BIN", "AUTOCLAW_BIN"],
                Some(".local/bin/node"),
                Some(&["Programs", "ZCode", "ZCode.exe"]),
                if cfg!(windows) {
                    &["ZCode.exe", "zcode.exe", "AutoClaw2.exe", "node.exe"]
                } else {
                    &["ZCode", "zcode", "AutoClaw2", "node"]
                },
            )
        })
        .or_else(|| {
            find_binary(
                &["AUTOCLAW_BIN"],
                None,
                Some(&["Programs", "AutoClaw2", "AutoClaw2.exe"]),
                if cfg!(windows) {
                    &["AutoClaw2.exe"]
                } else {
                    &["AutoClaw2"]
                },
            )
        })?;
    let engine = env_eng
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let parent = bin.parent()?;
            let glm_sibling = parent.join("resources").join("glm").join("zcode.cjs");
            if glm_sibling.is_file() {
                return Some(glm_sibling);
            }
            let sibling = parent
                .join("resources")
                .join("vendor")
                .join("zcode")
                .join("zcode.cjs");
            if sibling.is_file() {
                return Some(sibling);
            }
            user_home_dir()
                .map(|h| {
                    h.join(".local")
                        .join("share")
                        .join("autoclaw-zcode")
                        .join("zcode.cjs")
                })
                .filter(|p| p.is_file())
        })?;
    let ws = workspace
        .or_else(|| std::env::var_os("SWARM_WORKSPACE").map(PathBuf::from))
        .or_else(|| user_home_dir().map(|h| h.join("swarm-arena")))?;
    Some((bin, engine, ws))
}

#[cfg(not(test))]
fn ensure_autoclaw_secret(secret_path: &PathBuf) -> Result<(), String> {
    if secret_path.is_file() && std::fs::metadata(secret_path).is_ok_and(|m| m.len() >= 32) {
        return Ok(());
    }
    if let Some(parent) = secret_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    // 64 hex chars générés depuis un secret horodaté + PID (suffisant pour le trousseau local zcode)
    let mut seed = [0u8; 32];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    for (i, b) in seed.iter_mut().enumerate() {
        let mix = now
            .wrapping_mul(6364136223846793005)
            .wrapping_add(pid)
            .wrapping_add(i as u128 * 31);
        *b = ((mix >> ((i % 8) * 8)) & 0xFF) as u8;
    }
    let hex: String = seed.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(secret_path, hex).map_err(|e| format!("{}: {e}", secret_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(secret_path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(not(test))]
fn build_login_command(
    state: &Arc<AppState>,
    harness: &str,
    req: &Value,
) -> Result<(Command, String), String> {
    let req_str = |k: &str| {
        req.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    match harness {
        "claude" => {
            let bin = find_binary(
                &["CLAUDE_BIN"],
                Some(".local/bin/claude"),
                None,
                if cfg!(windows) { &["claude.exe", "claude.cmd", "claude"] } else { &["claude"] },
            )
            .ok_or_else(|| "CLI `claude` introuvable sur cette machine.".to_string())?;
            let mut cmd = Command::new(&bin);
            let mut args = vec!["auth", "login", "--claudeai"];
            if req.get("console").and_then(Value::as_bool) == Some(true) {
                args = vec!["auth", "login", "--console"];
            }
            cmd.args(&args)
                .env("BROWSER", "echo")
                .env_remove("ANTHROPIC_API_KEY")
                .env_remove("ANTHROPIC_AUTH_TOKEN");
            let display = format!("{} {}", bin.display(), args.join(" "));
            Ok((cmd, display))
        }
        "antigravity" => {
            let bin = find_binary(
                &["AGY_BIN", "ANTIGRAVITY_BIN"],
                Some(".local/bin/agy"),
                Some(&["agy", "bin", "agy.exe"]),
                if cfg!(windows) { &["agy.exe", "agy.cmd", "agy"] } else { &["agy"] },
            )
            .ok_or_else(|| "CLI `agy` introuvable sur cette machine.".to_string())?;
            let mut cmd = Command::new(&bin);
            cmd.env("BROWSER", "echo");
            if let Some(acc) = req_str("account") {
                cmd.env("AGY_ACCOUNT", acc);
            }
            let display = bin.display().to_string();
            Ok((cmd, display))
        }
        "autoclaw" | "zcode" => {
            let (bin, engine, ws) = find_autoclaw_runtime(state).ok_or_else(|| {
                "Moteur Zcode (`zcode.cjs`) introuvable — définis ZCODE_BIN et ZCODE_ENGINE."
                    .to_string()
            })?;
            let agent = req_str("agent").unwrap_or("autoclaw");
            let provider = req_str("provider").unwrap_or("zai");
            let base = ws.join("agents").join(agent).join(".autoclaw");
            let data_dir = base.join("zcode");
            let secret = base.join("credential-secret");
            std::fs::create_dir_all(&data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
            ensure_autoclaw_secret(&secret)?;

            let mut cmd = Command::new(&bin);
            cmd.arg(&engine)
                .args(["login", provider, "--no-browser"])
                .env("ELECTRON_RUN_AS_NODE", "1")
                .env("ZCODE_DATA_BASE_DIR", &data_dir)
                .env("ZCODE_CREDENTIAL_SECRET_FILE", &secret)
                .env("ZCODE_ENV", "production");
            let display = format!("{} {} login {provider} --no-browser", bin.display(), engine.display());
            Ok((cmd, display))
        }
        other => Err(format!(
            "Connexion OAuth non supportée pour '{other}' (attendu : antigravity | claude | autoclaw)"
        )),
    }
}

#[cfg(not(test))]
fn snapshot_json(id: &str, live: &mut LiveLogin) -> Value {
    if live.status == "pending" {
        if let Ok(Some(st)) = live.child.try_wait() {
            live.exit_code = st.code();
            live.status = if st.success() {
                "completed".into()
            } else {
                "failed".into()
            };
            if !st.success() && live.error.is_none() {
                live.error = Some(format!(
                    "Processus terminé avec le code {}",
                    st.code().map_or("?".into(), |c| c.to_string())
                ));
            }
        }
    }
    let raw = live.buffer.lock().map(|g| g.clone()).unwrap_or_default();
    let clean = strip_ansi(&raw);
    let login_url = extract_login_url(&clean);
    json!({
        "ok": true,
        "session_id": id,
        "harness": live.harness,
        "status": live.status,
        "login_url": login_url,
        "output": clean,
        "command": live.command,
        "exit_code": live.exit_code,
        "error": live.error,
        "manual_required": login_url.is_none() && live.status == "pending",
    })
}

#[cfg(test)]
pub fn start_harness_login(_state: &Arc<AppState>, harness: &str, _req: &Value) -> Value {
    let url = match harness {
        "claude" => "https://claude.ai/oauth/authorize?client_id=test",
        "antigravity" => "https://accounts.google.com/o/oauth2/v2/auth?client_id=test",
        "autoclaw" | "zcode" => "https://z.ai/oauth/authorize?client_id=test",
        other => {
            return json!({"ok": false, "error": format!("harnais non supporté : {other}")});
        }
    };
    json!({
        "ok": true,
        "session_id": format!("login-{harness}-test"),
        "harness": harness,
        "status": "pending",
        "login_url": url,
        "output": format!("Open: {url}"),
        "command": format!("{harness} login"),
        "exit_code": Value::Null,
        "error": Value::Null,
        "manual_required": false,
    })
}

#[cfg(not(test))]
pub fn start_harness_login(state: &Arc<AppState>, harness: &str, req: &Value) -> Value {
    let (mut cmd, display) = match build_login_command(state, harness, req) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return json!({"ok": false, "error": format!("Impossible de lancer `{display}` : {e}")})
        }
    };
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let buffer = Arc::new(Mutex::new(String::new()));
    spawn_pipe_reader(stdout, Arc::clone(&buffer));
    spawn_pipe_reader(stderr, Arc::clone(&buffer));

    let id = format!(
        "login-{harness}-{}",
        SESSION_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let live = LiveLogin {
        harness: harness.to_string(),
        command: display,
        child,
        stdin,
        buffer,
        created_at: Instant::now(),
        status: "pending".into(),
        exit_code: None,
        error: None,
    };
    if let Ok(mut map) = sessions().lock() {
        reap_expired(&mut map);
        map.insert(id.clone(), live);
    }

    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let snap = poll_harness_login(&id);
        let has_url = snap.get("login_url").and_then(Value::as_str).is_some();
        let pending = snap.get("status").and_then(Value::as_str) == Some("pending");
        if has_url || !pending || Instant::now() >= deadline {
            return snap;
        }
        std::thread::sleep(POLL_STEP);
    }
}

#[cfg(test)]
pub fn poll_harness_login(session_id: &str) -> Value {
    json!({
        "ok": true,
        "session_id": session_id,
        "harness": "claude",
        "status": "completed",
        "login_url": "https://claude.ai/oauth/authorize?client_id=test",
        "output": "Login successful.",
        "command": "claude auth login --claudeai",
        "exit_code": 0,
        "error": Value::Null,
        "manual_required": false,
    })
}

#[cfg(not(test))]
pub fn poll_harness_login(session_id: &str) -> Value {
    let Ok(mut map) = sessions().lock() else {
        return json!({"ok": false, "error": "Verrou session indisponible"});
    };
    reap_expired(&mut map);
    let Some(live) = map.get_mut(session_id) else {
        return json!({"ok": false, "error": format!("Session de connexion introuvable ou expirée : {session_id}")});
    };
    snapshot_json(session_id, live)
}

#[cfg(test)]
pub fn submit_harness_login_code(session_id: &str, code: &str) -> Value {
    if code.trim().is_empty() {
        return json!({"ok": false, "error": "Code OAuth vide"});
    }
    poll_harness_login(session_id)
}

#[cfg(not(test))]
pub fn submit_harness_login_code(session_id: &str, code: &str) -> Value {
    let clean = code.trim();
    if clean.is_empty() {
        return json!({"ok": false, "error": "Code OAuth vide"});
    }
    {
        let Ok(mut map) = sessions().lock() else {
            return json!({"ok": false, "error": "Verrou session indisponible"});
        };
        let Some(live) = map.get_mut(session_id) else {
            return json!({"ok": false, "error": format!("Session de connexion introuvable : {session_id}")});
        };
        let Some(stdin) = live.stdin.as_mut() else {
            return json!({"ok": false, "error": "Entrée standard fermée pour cette session"});
        };
        if let Err(e) = writeln!(stdin, "{clean}") {
            return json!({"ok": false, "error": format!("Impossible d'envoyer le code : {e}")});
        }
        let _ = stdin.flush();
    }
    std::thread::sleep(Duration::from_millis(800));
    poll_harness_login(session_id)
}

#[cfg(test)]
pub fn cancel_harness_login(session_id: &str) -> Value {
    json!({"ok": true, "session_id": session_id, "status": "cancelled"})
}

#[cfg(not(test))]
pub fn cancel_harness_login(session_id: &str) -> Value {
    let Ok(mut map) = sessions().lock() else {
        return json!({"ok": false, "error": "Verrou session indisponible"});
    };
    let Some(mut live) = map.remove(session_id) else {
        return json!({"ok": true, "session_id": session_id, "status": "cancelled"});
    };
    let _ = live.child.kill();
    let _ = live.child.wait();
    live.status = "cancelled".into();
    snapshot_json(session_id, &mut live)
}

#[cfg(test)]
pub fn logout_harness(_state: &Arc<AppState>, harness: &str, _req: &Value) -> Value {
    json!({"ok": true, "harness": harness, "message": format!("Déconnexion {harness} effectuée (test).")})
}

#[cfg(not(test))]
pub fn logout_harness(state: &Arc<AppState>, harness: &str, req: &Value) -> Value {
    let req_str = |k: &str| {
        req.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    match harness {
        "claude" => {
            let Some(bin) = find_binary(
                &["CLAUDE_BIN"],
                Some(".local/bin/claude"),
                None,
                if cfg!(windows) {
                    &["claude.exe", "claude.cmd", "claude"]
                } else {
                    &["claude"]
                },
            ) else {
                return json!({"ok": false, "error": "CLI `claude` introuvable."});
            };
            let mut cmd = Command::new(&bin);
            cmd.args(["auth", "logout"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            match cmd.status() {
                Ok(st) if st.success() => {
                    json!({"ok": true, "harness": "claude", "message": "Compte Claude déconnecté."})
                }
                Ok(st) => {
                    json!({"ok": false, "error": format!("`claude auth logout` a échoué (code {:?})", st.code())})
                }
                Err(e) => {
                    json!({"ok": false, "error": format!("Impossible de lancer `claude auth logout` : {e}")})
                }
            }
        }
        "autoclaw" | "zcode" => {
            let Some((bin, engine, ws)) = find_autoclaw_runtime(state) else {
                return json!({"ok": false, "error": "Moteur Zcode (`zcode.cjs`) introuvable."});
            };
            let agent = req_str("agent").unwrap_or("autoclaw");
            let base = ws.join("agents").join(agent).join(".autoclaw");
            let data_dir = base.join("zcode");
            let secret = base.join("credential-secret");
            let mut cmd = Command::new(&bin);
            cmd.arg(&engine)
                .arg("logout")
                .env("ELECTRON_RUN_AS_NODE", "1")
                .env("ZCODE_DATA_BASE_DIR", &data_dir)
                .env("ZCODE_CREDENTIAL_SECRET_FILE", &secret)
                .env("ZCODE_ENV", "production")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let _ = cmd.status();
            let creds = data_dir.join(".zcode").join("v2").join("credentials.json");
            if creds.is_file() {
                let _ = std::fs::remove_file(&creds);
            }
            json!({"ok": true, "harness": "autoclaw", "message": format!("Moteur AutoClaw déconnecté pour '{agent}'.")})
        }
        "antigravity" => {
            let mut removed = Vec::new();
            if let Some(home) = user_home_dir() {
                for p in [
                    home.join(".gemini").join("oauth_creds.json"),
                    home.join(".config")
                        .join("antigravity")
                        .join("plugin-secrets.json"),
                ] {
                    if p.is_file() && std::fs::remove_file(&p).is_ok() {
                        removed.push(p.display().to_string());
                    }
                }
            }
            let msg = if removed.is_empty() {
                "Aucun fichier de jeton local trouvé. Sur Windows/macOS, utilisez `/logout` dans `agy`."
            } else {
                "Jetons locaux Antigravity supprimés."
            };
            json!({"ok": true, "harness": "antigravity", "removed_files": removed, "message": msg})
        }
        other => json!({"ok": false, "error": format!("Déconnexion non supportée pour '{other}'")}),
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_login_url, strip_ansi};

    #[test]
    fn strip_ansi_et_extract_login_url_couvrent_les_trois_harnais() {
        assert_eq!(
            strip_ansi("\x1b[32mOK\x1b[0m https://claude.ai/oauth/authorize?a=1"),
            "OK https://claude.ai/oauth/authorize?a=1"
        );
        assert_eq!(
            extract_login_url("Visit (https://claude.ai/oauth/authorize?code=123).").as_deref(),
            Some("https://claude.ai/oauth/authorize?code=123")
        );
        assert_eq!(
            extract_login_url("Open: https://accounts.google.com/o/oauth2/auth?x=1").as_deref(),
            Some("https://accounts.google.com/o/oauth2/auth?x=1")
        );
        assert_eq!(
            extract_login_url("Authorize: `https://z.ai/oauth?state=abc`").as_deref(),
            Some("https://z.ai/oauth?state=abc")
        );
        assert_eq!(extract_login_url("no link"), None);
    }
}
