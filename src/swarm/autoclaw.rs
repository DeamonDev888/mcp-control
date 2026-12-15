//! Sonde locale du harnais **AutoClaw** (Z.AI) : binaire, moteur `zcode.cjs`, racine des
//! profils, comptes publics et catalogue de modèles — en lecture seule, sans jamais
//! toucher aux identifiants (`account-credentials.enc` reste chiffré côté application).
//!
//! Un profil AutoClaw = un dossier de données = un compte ; un agent swarm-control
//! `autoclaw` adopte ce profil. La même fiche est servie par l'outil MCP
//! `autoclaw_profile` d'une instance 0.7.0+ : la sonde sert de repli quand aucune
//! instance n'est branchée, et alimente le bandeau du studio de création.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
#[cfg(not(test))]
use std::time::Duration;
use std::time::Instant;

#[cfg(not(test))]
const AUTOCLAW_CACHE_TTL: Duration = Duration::from_secs(30);

fn meta_cache() -> &'static Mutex<Option<(Instant, Value)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Catalogue de repli (identifiateurs vus sur les catalogues Z.AI/BigModel réels).
fn fallback_models() -> Vec<Value> {
    [
        ("zai_auto", "Auto", "Low"),
        ("zai_auto-fast", "Auto-Fast", "Medium"),
        ("zaicoding_glm-5.3", "GLM-5.3", "High"),
        ("zai_glm-5.3-flash", "GLM-5.3-Flash", "Low"),
        ("zai_glm-5.3-flashx-legal", "GLM-5.3-FlashX-Legal", "Medium"),
        ("zai_glm-x-preview", "GLM-X-Preview", "High"),
        ("zai_glm-5.4", "GLM-5.4", "High"),
    ]
    .into_iter()
    .map(|(id, label, credit)| {
        json!({
            "id": id,
            "label": label,
            "credit": credit,
            "reasoning": !id.contains("auto-fast") && !id.contains("flash"),
            "contextWindow": 1_000_000,
        })
    })
    .collect()
}

/// Version de test : un harnais installé avec deux profils, dont un connecté.
#[cfg(test)]
pub fn probe_meta() -> Value {
    json!({
        "installed": true,
        "version": "44.7.0",
        "binary": "C:\\AutoClaw2\\AutoClaw2.exe",
        "engine": "C:\\AutoClaw2\\resources\\vendor\\zcode\\zcode.cjs",
        "engineInstalled": true,
        "profilesRoot": "C:\\Users\\u\\AutoClaw-profils",
        "count": 2,
        "connected": 1,
        "running": 1,
        "profiles": [
            {"name": "compte9", "path": "C:\\Users\\u\\AutoClaw-profils\\compte9",
             "account": "c9@example.test", "provider": "zai",
             "models": 5, "running": true, "exists": true},
            {"name": "neuf", "path": "C:\\Users\\u\\AutoClaw-profils\\neuf",
             "account": "", "provider": "", "models": 0, "running": false, "exists": true},
        ],
        "models": fallback_models(),
        "models_live": false,
    })
}

/// Force la re-sonde au prochain appel (après launch/stop/purge/adopt).
pub fn invalidate_cache() {
    if let Ok(mut cache) = meta_cache().lock() {
        *cache = None;
    }
}

#[cfg(not(test))]
pub fn probe_meta() -> Value {
    if let Ok(cache) = meta_cache().lock() {
        if let Some((ts, ref val)) = *cache {
            if ts.elapsed() < AUTOCLAW_CACHE_TTL {
                return val.clone();
            }
        }
    }
    let meta = build_meta();
    if let Ok(mut cache) = meta_cache().lock() {
        *cache = Some((Instant::now(), meta.clone()));
    }
    meta
}

#[cfg(not(test))]
fn build_meta() -> Value {
    let bin = find_binary();
    let installed = bin.as_deref().is_some_and(|b| b.is_file());
    let engine = bin.as_deref().map(engine_path);
    let engine_installed = engine.as_deref().is_some_and(|e| e.is_file());
    let version = bin
        .as_deref()
        .and_then(|b| b.parent())
        .and_then(|dir| std::fs::read_to_string(dir.join("version")).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if let (Some(b), Some(e)) = (bin.as_deref(), engine.as_deref()) {
                if b.is_file() && e.is_file() {
                    return probe_engine_version(b, e);
                }
            }
            None
        });
    let root = profiles_root();
    let running = scan_running_dirs();
    let profiles = list_profiles(&root, &running);
    let connected = profiles
        .iter()
        .filter(|p| {
            p.get("account")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        })
        .count();
    let models = union_models(&profiles);
    let models_live = !models.is_empty();
    json!({
        "installed": installed,
        "version": version,
        "binary": bin.as_deref().map(|b| b.display().to_string()),
        "engine": engine.as_deref().map(|e| e.display().to_string()),
        "engineInstalled": engine_installed,
        "profilesRoot": root.display().to_string(),
        "count": profiles.len(),
        "connected": connected,
        "running": running.len(),
        "profiles": profiles,
        "models": if models_live { models } else { fallback_models() },
        "models_live": models_live,
        "os": os_label(Os::current()),
        "installHint": if installed { Value::Null } else { json!(install_hint(Os::current())) },
    })
}

#[cfg(not(test))]
fn os_label(os: Os) -> &'static str {
    match os {
        Os::Windows => "windows",
        Os::Macos => "macos",
        Os::Linux => "linux",
    }
}

/// Que faire quand Zcode est absent : où le chercher et comment le déclarer.
pub(crate) fn install_hint(os: Os) -> &'static str {
    match os {
        Os::Windows => "Installer Zcode (installeur Windows de Z.AI) : %LOCALAPPDATA%/Programs/ZCode, ou définir ZCODE_BIN.",
        Os::Macos => "Installer ZCode.app dans /Applications, ou définir ZCODE_BIN.",
        Os::Linux => "Installer le paquet Linux de Zcode (site officiel Z.AI) sous /opt/ZCode, ~/.local/share/ZCode ou /usr/local/bin ; ailleurs, définir ZCODE_BIN (et ZCODE_ENGINE si le moteur zcode.cjs est séparé).",
    }
}

#[cfg(not(test))]
fn probe_engine_version(bin: &Path, engine: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(bin);
    cmd.arg(engine)
        .arg("--version")
        .env("ELECTRON_RUN_AS_NODE", "1")
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(String::from)
}

/// Fiche minimale par profil : nom, compte public, nombre de modèles, fenêtre ouverte.
#[cfg(not(test))]
fn list_profiles(root: &Path, running: &[String]) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<Value> = entries
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let ok = (2..=40).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if !ok {
                return None;
            }
            let path = entry.path();
            let accounts_dir = path.join("accounts");
            let active = read_json(&path.join("device").join("active-product-account.json"))
                .and_then(|d| {
                    d.get("accountKey")
                        .and_then(Value::as_str)
                        .map(String::from)
                });
            let account_dir = active
                .map(|key| accounts_dir.join(key))
                .or_else(|| first_dir(&accounts_dir));
            let (account, provider, models) = account_dir
                .map(|dir| {
                    let profile = read_json(&dir.join("account-profile.json"));
                    let acc = profile
                        .as_ref()
                        .and_then(|p| p.pointer("/profile/email").and_then(Value::as_str))
                        .or_else(|| {
                            profile.as_ref().and_then(|p| {
                                p.pointer("/profile/displayName").and_then(Value::as_str)
                            })
                        })
                        .map(String::from);
                    let prov = profile.as_ref().and_then(|p| {
                        p.get("lastOAuthProvider")
                            .and_then(Value::as_str)
                            .map(String::from)
                    });
                    let count = read_json(
                        &dir.join("runtime")
                            .join("model-catalog")
                            .join("remote-snapshot.json"),
                    )
                    .and_then(|s| s.get("models").and_then(Value::as_array).map(Vec::len))
                    .unwrap_or(0);
                    (acc, prov, count)
                })
                .unwrap_or((None, None, 0));
            let is_running = running.iter().any(|r| same_path(r, &path));
            Some(json!({
                "name": name,
                "path": path.display().to_string(),
                "exists": true,
                "account": account.unwrap_or_default(),
                "provider": provider.unwrap_or_default(),
                "models": models,
                "running": is_running,
            }))
        })
        .collect();
    out.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    out
}

/// Union des catalogues de tous les profils (identifiants uniques, ordre de première
/// rencontre) — la fiche complète vient de l'instance (`autoclaw_profile {list}`).
#[cfg(not(test))]
fn union_models(_profiles: &[Value]) -> Vec<Value> {
    let root = profiles_root();
    let mut out: Vec<Value> = Vec::new();
    let Ok(profiles) = std::fs::read_dir(&root) else {
        return out;
    };
    for profile in profiles.flatten() {
        if !profile.file_type().ok().is_some_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(accounts) = std::fs::read_dir(profile.path().join("accounts")) else {
            continue;
        };
        for account in accounts.flatten() {
            let snapshot = account
                .path()
                .join("runtime")
                .join("model-catalog")
                .join("remote-snapshot.json");
            if let Some(doc) = read_json(&snapshot) {
                if let Some(models) = doc.get("models").and_then(Value::as_array) {
                    for m in models {
                        let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
                        if id.is_empty()
                            || out
                                .iter()
                                .any(|v| v.get("id").and_then(Value::as_str) == Some(id))
                        {
                            continue;
                        }
                        out.push(json!({
                            "id": id,
                            "label": m.get("name").and_then(Value::as_str).unwrap_or(id),
                            "reasoning": m.get("reasoning").and_then(Value::as_bool).unwrap_or(false),
                            "contextWindow": m.get("contextWindow").and_then(Value::as_u64),
                            "credit": m.get("creditConsumptionLevel").and_then(Value::as_str),
                        }));
                    }
                }
            }
        }
    }
    out
}

#[cfg(not(test))]
fn read_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

#[cfg(not(test))]
fn first_dir(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_type().ok().is_some_and(|t| t.is_dir()))
        .map(|e| e.path())
}

#[cfg(not(test))]
fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Système ciblé par la recherche du binaire.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Os {
    Windows,
    Macos,
    Linux,
}

impl Os {
    #[cfg(not(test))]
    pub(crate) fn current() -> Self {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// Noms de l'exécutable à chercher dans le `PATH` (ZCode prioritaire, repli AutoClaw2).
pub(crate) fn binary_names(os: Os) -> &'static [&'static str] {
    match os {
        Os::Windows => &["ZCode.exe", "zcode.exe", "AutoClaw2.exe", "autoclaw2.exe"],
        Os::Macos | Os::Linux => &[
            "ZCode",
            "zcode",
            "AutoClaw2",
            "autoclaw2",
            "AutoClaw",
            "autoclaw",
        ],
    }
}

/// Emplacements d'installation usuels, par ordre de priorité (purs : testables sans disque).
/// ZCode prioritaire, avec repli sur les anciens emplacements AutoClaw2.
pub(crate) fn binary_candidates(
    os: Os,
    home: &Path,
    local: Option<&Path>,
    program_files: &[PathBuf],
) -> Vec<PathBuf> {
    match os {
        Os::Windows => {
            let mut v: Vec<PathBuf> = Vec::new();
            let local = local
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.join("AppData").join("Local"));
            v.push(local.join("Programs").join("ZCode").join("ZCode.exe"));
            v.extend(
                program_files
                    .iter()
                    .map(|p| p.join("ZCode").join("ZCode.exe")),
            );
            v.push(
                local
                    .join("Programs")
                    .join("AutoClaw2")
                    .join("AutoClaw2.exe"),
            );
            v.extend(
                program_files
                    .iter()
                    .map(|p| p.join("AutoClaw2").join("AutoClaw2.exe")),
            );
            v
        }
        Os::Macos => {
            let mut v = Vec::new();
            for (app, exe) in [("ZCode.app", "ZCode"), ("AutoClaw2.app", "AutoClaw2")] {
                for base in ["/Applications", "~"] {
                    let root = if base == "~" {
                        home.join("Applications")
                    } else {
                        PathBuf::from(base)
                    };
                    v.push(root.join(app).join("Contents").join("MacOS").join(exe));
                }
            }
            v
        }
        Os::Linux => {
            let mut v: Vec<PathBuf> = Vec::new();
            for dir in [
                "ZCode",
                "zcode",
                "AutoClaw2",
                "AutoClaw",
                "autoclaw2",
                "autoclaw",
            ] {
                for exe in [
                    "ZCode",
                    "zcode",
                    "AutoClaw2",
                    "autoclaw2",
                    "AutoClaw",
                    "autoclaw",
                ] {
                    v.push(PathBuf::from("/opt").join(dir).join(exe));
                }
            }
            for base in [
                home.join(".local").join("share"),
                home.join("Applications"),
                home.to_path_buf(),
            ] {
                for dir in [
                    "ZCode",
                    "zcode",
                    "AutoClaw2",
                    "AutoClaw",
                    "autoclaw2",
                    "autoclaw",
                ] {
                    for exe in ["ZCode", "zcode", "AutoClaw2", "autoclaw2"] {
                        v.push(base.join(dir).join(exe));
                    }
                    // AppImage extraite (`--appimage-extract`).
                    v.push(base.join(dir).join("squashfs-root").join("ZCode"));
                    v.push(base.join(dir).join("squashfs-root").join("AutoClaw2"));
                }
            }
            for dir in ["/usr/local/bin", "/usr/bin"] {
                for exe in ["zcode", "ZCode", "AutoClaw2", "autoclaw2"] {
                    v.push(PathBuf::from(dir).join(exe));
                }
            }
            v
        }
    }
}

/// Moteur `zcode.cjs` embarqué : `resources/glm/zcode.cjs` (ZCode) ou
/// `resources/vendor/zcode/zcode.cjs` (AutoClaw2), et variantes macOS/AppImage.
pub(crate) fn engine_candidates(os: Os, binary: &Path) -> Vec<PathBuf> {
    let glm = |resources: PathBuf| resources.join("glm").join("zcode.cjs");
    let vendor = |resources: PathBuf| resources.join("vendor").join("zcode").join("zcode.cjs");
    let mut v = Vec::new();
    if os == Os::Macos {
        if let Some(contents) = binary.ancestors().nth(2) {
            v.push(glm(contents.join("Resources")));
            v.push(glm(contents.join("Resources").join("app")));
            v.push(vendor(contents.join("Resources").join("app")));
            v.push(vendor(contents.join("Resources")));
        }
    }
    if let Some(dir) = binary.parent() {
        v.push(glm(dir.join("resources")));
        v.push(glm(dir.join("resources").join("app")));
        v.push(vendor(dir.join("resources")));
        // AppImage extraite / paquets qui rangent l'application sous `resources/app`.
        v.push(vendor(dir.join("resources").join("app")));
    }
    v
}

#[cfg(not(test))]
fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|c| c.is_file())
}

#[cfg(not(test))]
fn find_binary() -> Option<PathBuf> {
    if let Some(p) = env_path("ZCODE_BIN").or_else(|| env_path("AUTOCLAW_BIN")) {
        return Some(p);
    }
    let os = Os::current();
    let home = env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .unwrap_or_default();
    let local = env_path("LOCALAPPDATA");
    let pf: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|k| env_path(k))
        .collect();
    binary_candidates(os, &home, local.as_deref(), &pf)
        .into_iter()
        .find(|c| c.is_file())
        .or_else(|| find_on_path(binary_names(os)))
}

#[cfg(not(test))]
fn engine_path(binary: &Path) -> PathBuf {
    if let Some(p) = env_path("ZCODE_ENGINE").or_else(|| env_path("AUTOCLAW_ENGINE")) {
        return p;
    }
    let candidates = engine_candidates(Os::current(), binary);
    candidates
        .iter()
        .find(|c| c.is_file())
        .or_else(|| candidates.first())
        .cloned()
        .unwrap_or_default()
}

#[cfg(not(test))]
fn profiles_root() -> PathBuf {
    if let Some(p) = env_path("ZCODE_PROFILES_ROOT").or_else(|| env_path("AUTOCLAW_PROFILES_ROOT"))
    {
        return p;
    }
    let home = env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .unwrap_or_default();
    let zcode_root = home.join("ZCode-profils");
    if zcode_root.is_dir() {
        return zcode_root;
    }
    home.join("AutoClaw-profils")
}

/// Dossiers de données des fenêtres Zcode / AutoClaw ouvertes : relevé du gestionnaire de
/// tâches (JSON `Get-CimInstance` sous Windows, `ps -axo` ailleurs), dédupliqué.
#[cfg(not(test))]
fn scan_running_dirs() -> Vec<String> {
    let text = if cfg!(windows) {
        let script = "Get-CimInstance Win32_Process -Filter \"Name='ZCode.exe' OR Name='AutoClaw2.exe'\" | \
                      Select-Object ProcessId,ParentProcessId,CommandLine | ConvertTo-Json -Compress";
        crate::probe::system_command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    } else {
        std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid=,command="])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let mut out: Vec<String> = Vec::new();
    let push_cmd = |cmd_line: &str, out: &mut Vec<String>| {
        let cmd = cmd_line
            .rfind("--user-data-dir=")
            .map(|at| &cmd_line[at..])
            .unwrap_or("");
        if let Some(dir) = user_data_dir(cmd) {
            if !out.iter().any(|d| same_path(d, Path::new(&dir))) {
                out.push(dir);
            }
        }
    };
    if cfg!(windows) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                match v {
                    Value::Array(arr) => {
                        for item in arr {
                            if let Some(cmd) = item.get("CommandLine").and_then(Value::as_str) {
                                push_cmd(cmd, &mut out);
                            }
                        }
                    }
                    Value::Object(obj) => {
                        if let Some(cmd) = obj.get("CommandLine").and_then(Value::as_str) {
                            push_cmd(cmd, &mut out);
                        }
                    }
                    _ => {}
                }
            }
        }
    } else {
        for line in text.lines() {
            push_cmd(line, &mut out);
        }
    }
    out
}

#[cfg(not(test))]
fn user_data_dir(rest: &str) -> Option<String> {
    let value = rest.strip_prefix("--user-data-dir=")?;
    if let Some(quoted) = value.strip_prefix('"') {
        return Some(quoted.split('"').next()?.to_string());
    }
    Some(value.split_whitespace().next()?.to_string())
}

#[cfg(not(test))]
fn same_path(a: &str, b: &Path) -> bool {
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(&b.to_string_lossy())
}

#[cfg(test)]
mod linux_tests {
    use super::*;

    #[test]
    fn linux_cherche_opt_home_appimage_puis_usr() {
        let home = Path::new("/home/demon");
        let c = binary_candidates(Os::Linux, home, None, &[]);
        assert_eq!(c[0], Path::new("/opt/ZCode/ZCode"));
        assert!(c.contains(&PathBuf::from("/opt/AutoClaw2/AutoClaw2")));
        assert!(c.contains(&home.join(".local/share/ZCode/ZCode")));
        assert!(c.contains(&home.join("Applications/ZCode/squashfs-root/ZCode")));
        assert!(c.contains(&PathBuf::from("/usr/local/bin/zcode")));
        assert!(c.contains(&PathBuf::from("/usr/local/bin/autoclaw2")));
        assert!(c.iter().all(|p| !p.to_string_lossy().contains(".exe")));
    }

    #[test]
    fn windows_et_macos_gardent_leurs_emplacements() {
        let home = Path::new("C:/Users/u");
        let w = binary_candidates(Os::Windows, home, None, &[PathBuf::from("C:/PF")]);
        assert!(w[0].ends_with("AppData/Local/Programs/ZCode/ZCode.exe"));
        assert!(w[1].ends_with("ZCode/ZCode.exe"));
        assert!(w
            .iter()
            .any(|p| p.ends_with("AppData/Local/Programs/AutoClaw2/AutoClaw2.exe")));
        let m = binary_candidates(Os::Macos, Path::new("/Users/u"), None, &[]);
        assert_eq!(
            m[0],
            Path::new("/Applications/ZCode.app/Contents/MacOS/ZCode")
        );
        assert!(m.contains(&PathBuf::from(
            "/Applications/AutoClaw2.app/Contents/MacOS/AutoClaw2"
        )));
    }

    #[test]
    fn moteur_a_cote_du_binaire_et_dans_le_app_macos() {
        let l = engine_candidates(Os::Linux, Path::new("/opt/ZCode/ZCode"));
        assert_eq!(l[0], Path::new("/opt/ZCode/resources/glm/zcode.cjs"));
        assert!(l.contains(&PathBuf::from(
            "/opt/ZCode/resources/vendor/zcode/zcode.cjs"
        )));
        let m = engine_candidates(
            Os::Macos,
            Path::new("/Applications/ZCode.app/Contents/MacOS/ZCode"),
        );
        assert_eq!(
            m[0],
            Path::new("/Applications/ZCode.app/Contents/Resources/glm/zcode.cjs")
        );
        assert!(m.contains(&PathBuf::from(
            "/Applications/ZCode.app/Contents/Resources/app/vendor/zcode/zcode.cjs"
        )));
    }

    #[test]
    fn le_conseil_d_installation_depend_du_systeme() {
        assert!(install_hint(Os::Linux).contains("/opt/ZCode"));
        assert!(install_hint(Os::Windows).contains("LOCALAPPDATA"));
    }

    #[test]
    fn noms_path_par_systeme() {
        assert!(binary_names(Os::Windows)
            .iter()
            .all(|n| n.ends_with(".exe")));
        assert_eq!(binary_names(Os::Windows)[0], "ZCode.exe");
        assert!(binary_names(Os::Linux).contains(&"zcode"));
        assert!(binary_names(Os::Linux).contains(&"autoclaw2"));
    }
}
