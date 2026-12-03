//! Découverte native d'Obsidian et gestion du plugin `obsidian-local-rest-api`
//! (« Local REST API with MCP », https://github.com/coddingtonbear/obsidian-local-rest-api).
//!
//! Le plugin officiel embarque directement le serveur Streamable HTTP MCP sur
//! `https://127.0.0.1:27124/mcp/` (ou HTTP port `27123` si `enableInsecureServer` est actif).
//! La clé `apiKey` lue dans `data.json` reste STRICTEMENT interne au moteur et n'est
//! jamais retournée à l'UI, ni dans `/api/state`, ni dans `/api/detail`, ni dans les logs.
use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(crate) const OBSIDIAN_PLUGIN_ID: &str = "obsidian-local-rest-api";
pub(crate) const OBSIDIAN_PLUGIN_REPO: &str = "coddingtonbear/obsidian-local-rest-api";
pub(crate) const OBSIDIAN_DEFAULT_PORT: u16 = 27124;
pub(crate) const OBSIDIAN_DEFAULT_INSECURE_PORT: u16 = 27123;
pub(crate) const OBSIDIAN_MCP_PATH: &str = "/mcp/";

static OBSIDIAN_NATIVE_DISMISSED: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_native_obsidian_dismissed(dismissed: bool) {
    OBSIDIAN_NATIVE_DISMISSED.store(dismissed, Ordering::Relaxed);
}

#[derive(Clone, Debug)]
pub(crate) struct ObsidianVaultInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub open: bool,
    pub plugin_installed: bool,
    pub plugin_enabled: bool,
    pub plugin_version: Option<String>,
    pub has_api_key: bool,
    pub key_hint: Option<String>,
    pub port: u16,
    pub insecure_port: u16,
    pub enable_insecure: bool,
    pub port_listening: bool,
    api_key: Option<String>,
}

impl ObsidianVaultInfo {
    pub fn effective_endpoint(&self) -> (u16, bool) {
        if self.enable_insecure && self.insecure_port > 0 {
            (self.insecure_port, false)
        } else {
            (self.port, true)
        }
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct InstalledObsidianPlugin {
    pub vault_path: String,
    pub version: String,
    pub port: u16,
    pub tls: bool,
    pub api_key: String,
    pub key_hint: String,
    pub port_listening: bool,
    pub freshly_seeded_key: bool,
}

fn mask_key_hint(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 12 {
        format!("{}…{}", &t[..4], &t[t.len() - 4..])
    } else if !t.is_empty() {
        "••••".to_string()
    } else {
        String::new()
    }
}

fn obsidian_json_candidates() -> Vec<PathBuf> {
    if let Ok(custom) = std::env::var("MCC_OBSIDIAN_JSON") {
        let p = custom.trim();
        if p.is_empty() {
            return Vec::new();
        }
        return vec![PathBuf::from(p)];
    }
    if super::scans::local_discovery_disabled() {
        return Vec::new();
    }
    #[cfg(test)]
    {
        // En tests unitaires, sans MCC_OBSIDIAN_JSON explicite, on ne lit jamais
        // la configuration réelle du poste hôte.
        Vec::new()
    }
    #[cfg(not(test))]
    {
        let mut out = Vec::new();
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                out.push(
                    PathBuf::from(appdata)
                        .join("obsidian")
                        .join("obsidian.json"),
                );
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                out.push(
                    PathBuf::from(home)
                        .join("Library")
                        .join("Application Support")
                        .join("obsidian")
                        .join("obsidian.json"),
                );
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
                if !xdg.trim().is_empty() {
                    out.push(PathBuf::from(xdg).join("obsidian").join("obsidian.json"));
                }
            }
            if let Ok(home) = std::env::var("HOME") {
                let h = PathBuf::from(home);
                out.push(h.join(".config").join("obsidian").join("obsidian.json"));
                out.push(h.join(".var/app/md.obsidian.Obsidian/config/obsidian/obsidian.json"));
            }
        }
        out
    }
}

fn vault_name_from_path(vault_path: &Path, fallback_id: &str) -> String {
    vault_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| fallback_id.to_string())
}

pub(crate) fn inspect_vault_dir(
    id: &str,
    vault_path: &Path,
    open: bool,
    check_port: bool,
) -> ObsidianVaultInfo {
    let obs_dir = vault_path.join(".obsidian");
    let plugin_dir = obs_dir.join("plugins").join(OBSIDIAN_PLUGIN_ID);
    let manifest_path = plugin_dir.join("manifest.json");
    let main_js_path = plugin_dir.join("main.js");
    let data_path = plugin_dir.join("data.json");
    let community_path = obs_dir.join("community-plugins.json");

    let manifest_json: Option<Value> = std::fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let plugin_installed = manifest_json.is_some() && main_js_path.is_file();
    let plugin_version = manifest_json
        .as_ref()
        .and_then(|v| v.get("version"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let plugin_enabled = std::fs::read_to_string(&community_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .map(|arr| arr.iter().any(|x| x.as_str() == Some(OBSIDIAN_PLUGIN_ID)))
        .unwrap_or(false);

    let data_json: Option<Value> = std::fs::read_to_string(&data_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let port = data_json
        .as_ref()
        .and_then(|v| v.get("port"))
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .unwrap_or(OBSIDIAN_DEFAULT_PORT);
    let insecure_port = data_json
        .as_ref()
        .and_then(|v| v.get("insecurePort"))
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .unwrap_or(OBSIDIAN_DEFAULT_INSECURE_PORT);
    let enable_insecure = data_json
        .as_ref()
        .and_then(|v| v.get("enableInsecureServer"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let api_key = data_json
        .as_ref()
        .and_then(|v| v.get("apiKey"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let has_api_key = api_key.is_some();
    let key_hint = api_key.as_deref().map(mask_key_hint);
    let eff_port = if enable_insecure { insecure_port } else { port };
    let port_listening = if check_port && plugin_installed {
        probe::port_open("127.0.0.1", eff_port, Duration::from_millis(250))
            || probe::port_open("::1", eff_port, Duration::from_millis(150))
    } else {
        false
    };

    ObsidianVaultInfo {
        id: id.to_string(),
        name: vault_name_from_path(vault_path, id),
        path: vault_path.to_string_lossy().to_string(),
        open,
        plugin_installed,
        plugin_enabled,
        plugin_version,
        has_api_key,
        key_hint,
        port,
        insecure_port,
        enable_insecure,
        port_listening,
        api_key,
    }
}

pub(crate) fn discover_vaults_from_json_file(
    cfg_path: &Path,
    check_ports: bool,
) -> (bool, Vec<ObsidianVaultInfo>) {
    let Ok(raw) = std::fs::read_to_string(cfg_path) else {
        return (false, Vec::new());
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return (true, Vec::new());
    };
    let Some(vaults_map) = v.get("vaults").and_then(Value::as_object) else {
        return (true, Vec::new());
    };
    let mut list: Vec<(i64, ObsidianVaultInfo)> = Vec::new();
    for (vid, entry) in vaults_map {
        let Some(pstr) = entry.get("path").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if pstr.is_empty() {
            continue;
        }
        let vpath = PathBuf::from(pstr);
        if !vpath.is_dir() {
            continue;
        }
        let open = entry.get("open").and_then(Value::as_bool).unwrap_or(false);
        let ts = entry.get("ts").and_then(Value::as_i64).unwrap_or(0);
        let info = inspect_vault_dir(vid, &vpath, open, check_ports);
        list.push((ts, info));
    }
    list.sort_by(|(ts_a, a), (ts_b, b)| {
        b.open
            .cmp(&a.open)
            .then_with(|| b.has_api_key.cmp(&a.has_api_key))
            .then_with(|| ts_b.cmp(ts_a))
            .then_with(|| a.name.cmp(&b.name))
    });
    (true, list.into_iter().map(|(_, v)| v).collect())
}

pub(crate) fn discover_local_vaults(check_ports: bool) -> (bool, Vec<ObsidianVaultInfo>) {
    for cand in obsidian_json_candidates() {
        if cand.is_file() {
            return discover_vaults_from_json_file(&cand, check_ports);
        }
    }
    (false, Vec::new())
}

/// L'application Obsidian (pas seulement le plugin) est-elle lancée ?
pub(crate) fn obsidian_app_running() -> bool {
    #[cfg(windows)]
    {
        crate::probe::process_running("Obsidian.exe")
    }
    #[cfg(target_os = "macos")]
    {
        crate::probe::process_running("Obsidian")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        crate::probe::process_running("obsidian")
    }
}

/// Message affiché (bandeau d'erreur + badge) quand le serveur MCP Obsidian ne répond
/// pas : distingue « application fermée » (cas le plus courant, le serveur vit DANS
/// Obsidian) de « application ouverte mais plugin muet ». Le préfixe
/// [`OBSIDIAN_CLOSED_MARK`] est repéré par l'UI pour afficher le badge.
pub(crate) const OBSIDIAN_CLOSED_MARK: &str = "Obsidian n'est pas ouvert";

pub(crate) fn obsidian_down_reason(app_running: bool) -> String {
    if app_running {
        "Obsidian est ouvert mais le serveur MCP ne répond pas : vérifiez que le plugin « Local REST API with MCP » est activé dans le coffre ouvert (Paramètres → Plugins communautaires) et que le port correspond.".to_string()
    } else {
        format!("{OBSIDIAN_CLOSED_MARK} : le serveur MCP est fourni par le plugin à l'intérieur d'Obsidian. Lancez l'application Obsidian avec le coffre configuré, il repassera UP tout seul.")
    }
}

pub(crate) fn pick_vault<'a>(
    vaults: &'a [ObsidianVaultInfo],
    requested_path: Option<&str>,
) -> Option<&'a ObsidianVaultInfo> {
    if let Some(req_p) = requested_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = vaults.iter().find(|v| {
            let p1 = Path::new(&v.path);
            let p2 = Path::new(req_p);
            p1 == p2 || v.path.eq_ignore_ascii_case(req_p)
        }) {
            return Some(found);
        }
    }
    vaults
        .iter()
        .find(|v| v.has_api_key && v.port_listening)
        .or_else(|| vaults.iter().find(|v| v.has_api_key && v.plugin_enabled))
        .or_else(|| vaults.iter().find(|v| v.open))
        .or_else(|| vaults.first())
}

/// Sérialise l'état des coffres Obsidian pour l'UI (JAMAIS la clé brute `apiKey`).
pub(crate) fn obsidian_status_json(config_found: bool, vaults: &[ObsidianVaultInfo]) -> Value {
    let items: Vec<Value> = vaults
        .iter()
        .map(|v| {
            let (eff_port, tls) = v.effective_endpoint();
            let scheme = if tls { "https" } else { "http" };
            json!({
                "id": v.id,
                "name": v.name,
                "path": v.path,
                "open": v.open,
                "plugin_installed": v.plugin_installed,
                "plugin_enabled": v.plugin_enabled,
                "plugin_version": v.plugin_version,
                "has_api_key": v.has_api_key,
                "key_hint": v.key_hint,
                "port": v.port,
                "insecure_port": v.insecure_port,
                "enable_insecure": v.enable_insecure,
                "port_listening": v.port_listening,
                "default_url": format!("{scheme}://127.0.0.1:{eff_port}{OBSIDIAN_MCP_PATH}"),
            })
        })
        .collect();
    json!({
        "ok": true,
        "host": "local",
        "obsidian_config_found": config_found,
        "vaults": items,
    })
}

fn write_atomic_bytes(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("impossible de créer {} : {e}", parent.display()))?;
    }
    let fname = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dest.with_file_name(format!(".{fname}.tmp.{}", std::process::id()));
    std::fs::write(&tmp, bytes)
        .map_err(|e| format!("écriture temporaire {} impossible : {e}", dest.display()))?;
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest)
        .or_else(|_| {
            std::fs::copy(&tmp, dest).map(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
        })
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("remplacement {} impossible : {e}", dest.display())
        })
}

/// Active `obsidian-local-rest-api` dans `.obsidian/community-plugins.json` et initialise ou
/// préserve `.obsidian/plugins/obsidian-local-rest-api/data.json` sans écraser les réglages ni
/// `crypto` existants.
pub(crate) fn finalize_obsidian_vault_config(
    vault_dir: &Path,
    api_key_override: Option<&str>,
    check_port: bool,
) -> Result<InstalledObsidianPlugin, String> {
    let obs_dir = vault_dir.join(".obsidian");
    let plugin_dir = obs_dir.join("plugins").join(OBSIDIAN_PLUGIN_ID);
    let manifest_raw = std::fs::read_to_string(plugin_dir.join("manifest.json"))
        .map_err(|e| format!("manifest.json introuvable après installation : {e}"))?;
    let manifest_val: Value =
        serde_json::from_str(&manifest_raw).map_err(|e| format!("manifest.json invalide : {e}"))?;
    if manifest_val.get("id").and_then(Value::as_str) != Some(OBSIDIAN_PLUGIN_ID) {
        return Err("manifest.json ne correspond pas à obsidian-local-rest-api".to_string());
    }
    let version = manifest_val
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("5.6.0")
        .to_string();

    // 1. Activer le plugin dans community-plugins.json (préserve les autres plugins)
    let community_path = obs_dir.join("community-plugins.json");
    let mut enabled_list: Vec<String> = std::fs::read_to_string(&community_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    if !enabled_list.iter().any(|x| x == OBSIDIAN_PLUGIN_ID) {
        enabled_list.push(OBSIDIAN_PLUGIN_ID.to_string());
        let formatted = serde_json::to_string_pretty(&enabled_list)
            .map_err(|e| format!("sérialisation community-plugins.json : {e}"))?;
        write_atomic_bytes(&community_path, formatted.as_bytes())?;
    }

    // 2. Préserver ou initialiser data.json (apiKey + port) sans jamais écraser `crypto` ni une clé existante
    let data_path = plugin_dir.join("data.json");
    let mut data_obj: Map<String, Value> = std::fs::read_to_string(&data_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let port = data_obj
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .unwrap_or_else(|| {
            data_obj.insert("port".into(), json!(OBSIDIAN_DEFAULT_PORT));
            OBSIDIAN_DEFAULT_PORT
        });
    let insecure_port = data_obj
        .get("insecurePort")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
        .unwrap_or_else(|| {
            data_obj.insert("insecurePort".into(), json!(OBSIDIAN_DEFAULT_INSECURE_PORT));
            OBSIDIAN_DEFAULT_INSECURE_PORT
        });
    let enable_insecure = data_obj
        .get("enableInsecureServer")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            data_obj.insert("enableInsecureServer".into(), json!(false));
            false
        });
    if !data_obj.contains_key("enableSignedUrls") {
        data_obj.insert("enableSignedUrls".into(), json!(true));
    }

    let existing_key = data_obj
        .get("apiKey")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let explicit_key = api_key_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
                .unwrap_or(s)
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty());

    let (api_key, freshly_seeded_key, need_write) = match (explicit_key, existing_key) {
        (Some(k), _) => {
            data_obj.insert("apiKey".into(), json!(k));
            (k, true, true)
        }
        (None, Some(k)) => (k, false, !data_path.is_file()),
        (None, None) => {
            let k = crate::random_hex(4).ok_or_else(|| {
                "entropie système indisponible pour générer apiKey Obsidian".to_string()
            })?;
            data_obj.insert("apiKey".into(), json!(k));
            (k, true, true)
        }
    };

    if need_write {
        let content = serde_json::to_string_pretty(&Value::Object(data_obj))
            .map_err(|e| format!("sérialisation data.json : {e}"))?;
        write_atomic_bytes(&data_path, content.as_bytes())?;
        // Meilleur effort, comme config.rs / cache.rs / log.rs : l'écriture a déjà réussi.
        let _ = super::config::restrict_permissions(&data_path.to_string_lossy());
    }

    let (eff_port, tls) = if enable_insecure && insecure_port > 0 {
        (insecure_port, false)
    } else {
        (port, true)
    };
    let port_listening = if check_port {
        probe::port_open("127.0.0.1", eff_port, Duration::from_millis(250))
            || probe::port_open("::1", eff_port, Duration::from_millis(150))
    } else {
        false
    };
    Ok(InstalledObsidianPlugin {
        vault_path: vault_dir.to_string_lossy().to_string(),
        version,
        port: eff_port,
        tls,
        key_hint: mask_key_hint(&api_key),
        api_key,
        port_listening,
        freshly_seeded_key,
    })
}

/// Télécharge et installe la dernière release GitHub officielle du plugin
/// `coddingtonbear/obsidian-local-rest-api` dans `<vault_path>/.obsidian/plugins/obsidian-local-rest-api/`.
pub(crate) fn install_obsidian_plugin_in_vault(
    vault_path: &str,
    api_key_override: Option<&str>,
) -> Result<InstalledObsidianPlugin, String> {
    const MAX_PLUGIN_ASSET_BYTES: u64 = 32 * 1024 * 1024;
    let vp = vault_path.trim();
    if vp.is_empty() {
        return Err("chemin du coffre Obsidian manquant".to_string());
    }
    let vault_dir = Path::new(vp);
    if !vault_dir.is_dir() {
        return Err(format!("dossier de coffre introuvable : {vp}"));
    }
    let (tag, assets) = super::store::fetch_github_latest_release(OBSIDIAN_PLUGIN_REPO)?;
    let plugin_dir = vault_dir
        .join(".obsidian")
        .join("plugins")
        .join(OBSIDIAN_PLUGIN_ID);
    std::fs::create_dir_all(&plugin_dir)
        .map_err(|e| format!("création dossier plugin impossible : {e}"))?;

    for required in ["manifest.json", "main.js"] {
        let asset = assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(required))
            .ok_or_else(|| {
                format!("actif « {required} » absent de la release {tag} de {OBSIDIAN_PLUGIN_REPO}")
            })?;
        super::store::download_release_asset_verified(
            asset,
            OBSIDIAN_PLUGIN_REPO,
            &plugin_dir.join(required),
            MAX_PLUGIN_ASSET_BYTES,
            false,
        )?;
    }
    if let Some(styles_asset) = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("styles.css"))
    {
        super::store::download_release_asset_verified(
            styles_asset,
            OBSIDIAN_PLUGIN_REPO,
            &plugin_dir.join("styles.css"),
            MAX_PLUGIN_ASSET_BYTES,
            false,
        )?;
    }

    let ver_clean = tag.strip_prefix('v').unwrap_or(&tag).to_string();
    super::store::cache_store_version("obsidian", ver_clean);
    finalize_obsidian_vault_config(vault_dir, api_key_override, true)
}

/// Détection native d'Obsidian pendant `scan_listening` :
/// si un coffre local possède `obsidian-local-rest-api` configuré avec une clé API et
/// que son port écoute localement, crée ou enrichit le serveur canonique `store-obsidian`
/// (même ID que la Boutique — zéro doublon `disc-27124`).
pub(crate) fn sync_native_obsidian(state: &Arc<AppState>) -> bool {
    if super::scans::local_discovery_disabled() {
        return false;
    }
    let (_, vaults) = discover_local_vaults(true);
    let Some(vault) = vaults
        .into_iter()
        .find(|v| v.has_api_key && v.port_listening)
    else {
        return false;
    };
    let Some(api_key) = vault.api_key().map(str::to_string) else {
        return false;
    };
    let (eff_port, tls) = vault.effective_endpoint();
    let expected_headers = vec![("Authorization".to_string(), format!("Bearer {api_key}"))];

    let (changed, needs_poll) = {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == "store-obsidian") {
            let mut updated = false;
            if let Transport::Http {
                ref mut port,
                ref mut path,
                tls: ref mut ref_tls,
                ref mut headers,
                ..
            } = s.transport
            {
                if headers.is_empty() {
                    *port = eff_port;
                    if path.is_empty() || path == "/mcp" {
                        *path = OBSIDIAN_MCP_PATH.to_string();
                    }
                    *ref_tls = tls;
                    *headers = expected_headers;
                    updated = true;
                }
            }
            // La version affichée est celle du plugin (manifest.json) : on la
            // resynchronise aussi quand elle diffère (ex. ancienne valeur 1.0.0
            // issue de `serverInfo`, ou plugin mis à jour dans Obsidian).
            if let Some(ref v) = vault.plugin_version {
                if s.version.as_deref() != Some(v.as_str()) {
                    s.version = Some(v.clone());
                    updated = true;
                }
            }
            (updated, updated && s.enabled)
        } else if let Some(pos) = servers.iter().position(|s| {
            matches!(
                &s.transport,
                Transport::Http { host, port, .. }
                if *port == eff_port
                    && host.as_deref().map(crate::is_loopback_bind).unwrap_or(true)
            )
        }) {
            // Un ancien `disc-27124` découvert sans clé est promu vers `store-obsidian`
            let srv = &mut servers[pos];
            let mut updated = false;
            if srv.origin == Origin::Discovered && srv.id.starts_with("disc-") {
                srv.id = "store-obsidian".to_string();
                srv.label = "Obsidian".to_string();
                if let Transport::Http {
                    ref mut path,
                    tls: ref mut ref_tls,
                    ref mut headers,
                    ..
                } = srv.transport
                {
                    *path = OBSIDIAN_MCP_PATH.to_string();
                    *ref_tls = tls;
                    if headers.is_empty() {
                        *headers = expected_headers;
                    }
                }
                if srv.version.is_none() {
                    srv.version = vault.plugin_version.clone();
                }
                updated = true;
            }
            (updated, updated && srv.enabled)
        } else {
            let dismissed = OBSIDIAN_NATIVE_DISMISSED.load(Ordering::Relaxed)
                || lockv(&state.settings)
                    .removed_seeds
                    .iter()
                    .any(|x| x == "store-obsidian");
            if dismissed {
                return false;
            }
            servers.push(Server {
                id: "store-obsidian".to_string(),
                label: "Obsidian".to_string(),
                transport: Transport::Http {
                    host: None,
                    port: eff_port,
                    path: OBSIDIAN_MCP_PATH.to_string(),
                    tls,
                    headers: expected_headers,
                },
                origin: Origin::Discovered,
                enabled: true,
                state: SState::Down,
                auto_restart: true,
                favorite: false,
                pid: None,
                bound_host: None,
                server_name: None,
                version: vault.plugin_version.clone(),
                protocol: None,
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container: false,
                container_name: None,
                via_ssh: false,
                tools: vec![],
                latency_ms: None,
                last_seen_ts: None,
                last_error: None,
                start_cmd: None,
                tools_disabled: vec![],
            });
            (true, true)
        }
    };

    if changed {
        add_log(
            state,
            "info",
            &format!(
                "[scan] Obsidian MCP natif détecté (coffre « {} », port {})",
                vault.name, eff_port
            ),
        );
        crate::gateway::notify_change();
        if needs_poll {
            let sid = "store-obsidian".to_string();
            #[cfg(not(test))]
            super::litemcp::cycle_via_pool(state, std::slice::from_ref(&sid));
            let _ = sid;
        }
    }
    changed
}

#[cfg(test)]
mod down_reason_tests {
    use super::*;

    #[test]
    fn raison_distingue_app_fermee_et_plugin_muet() {
        let closed = obsidian_down_reason(false);
        assert!(closed.starts_with(OBSIDIAN_CLOSED_MARK), "{closed}");
        let open = obsidian_down_reason(true);
        assert!(!open.contains(OBSIDIAN_CLOSED_MARK), "{open}");
        assert!(open.contains("plugin"), "{open}");
    }
}
