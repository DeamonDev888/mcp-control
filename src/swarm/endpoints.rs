//! Découverte d'endpoints Swarm (`endpoints.json`) et diagnostic d'auth Hermes.
//!
//! - **Découverte d'endpoints** : sépare proprement les orchestrateurs `swarm-control-N`
//!   (ex. `:23081/mcp`) des agents résidents `swarm-<agent>` (ex. `:23082/mcp`), sans
//!   aucun secret, afin que les clients externes (routeurs Discord, conducteurs) ne
//!   confondent jamais les ports.
//! - **Diagnostic d'auth Hermes** : détecte en lecture seule (sans jamais lire ni
//!   exposer aucune valeur secrète) si un `.env` de profil contient une clé API qui
//!   masque silencieusement le `credential_pool` de `auth.json`.

use serde_json::{json, Value};
use std::path::Path;

use super::detect::{detect_server, SwarmKind};
use crate::types::{Server, Transport};

/// Construit le manifeste JSON de découverte `endpoints.json` à partir des serveurs
/// connus de MCP Control (zéro secret).
pub fn build_endpoints_manifest(servers: &[Server]) -> Value {
    let mut instances = Vec::new();
    let mut residents = Vec::new();

    for srv in servers {
        let Some(meta) = detect_server(srv) else {
            continue;
        };
        let url = match &srv.transport {
            Transport::Http {
                host,
                port,
                path,
                tls,
                ..
            } => {
                let scheme = if *tls { "https" } else { "http" };
                let h = host.as_deref().unwrap_or("127.0.0.1");
                Some(format!("{scheme}://{h}:{port}{path}"))
            }
            _ => None,
        };
        match meta.kind {
            SwarmKind::Instance => {
                instances.push(json!({
                    "id": srv.id,
                    "name": srv.label,
                    "url": url,
                    "workspace": meta.workspace,
                }));
            }
            SwarmKind::Resident => {
                residents.push(json!({
                    "id": srv.id,
                    "name": srv.label,
                    "agent": meta.agent,
                    "instance": meta.instance,
                    "url": url,
                    "bridgePort": meta.bridge_port,
                }));
            }
        }
    }

    json!({
        "schemaVersion": 1,
        "instances": instances,
        "residents": residents,
    })
}

/// Écrit `endpoints.json` de façon atomique (fichier temporaire + renommage).
pub fn write_endpoints_manifest(path: &Path, servers: &[Server]) -> Result<(), String> {
    let manifest = build_endpoints_manifest(servers);
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("impossible de créer '{}': {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)
        .map_err(|e| format!("impossible d'écrire '{}': {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("impossible de renommer vers '{}': {e}", path.display()))
}

/// Bilan de santé d'authentification d'un profil Hermes (aucun secret exposé).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HermesAuthDiag {
    pub has_auth_json: bool,
    pub active_provider: Option<String>,
    pub pool_entries: usize,
    /// Noms des variables API trouvées dans `.env` (jamais leurs valeurs).
    pub env_api_key_names: Vec<String>,
    /// Vrai si `.env` définit une clé API alors que `auth.json` porte déjà un pool actif
    /// (risque de masquage silencieux par une ancienne clé `.env`).
    pub env_overrides_pool: bool,
}

impl HermesAuthDiag {
    pub fn to_json(&self) -> Value {
        json!({
            "hasAuthJson": self.has_auth_json,
            "activeProvider": self.active_provider,
            "poolEntries": self.pool_entries,
            "envApiKeyNames": self.env_api_key_names,
            "envOverridesPool": self.env_overrides_pool,
        })
    }
}

/// Inspecte un dossier de profil Hermes (`auth.json` + `.env`) sans jamais exposer
/// de valeurs secrètes.
pub fn inspect_hermes_profile_auth(profile_dir: &Path) -> HermesAuthDiag {
    let auth_path = profile_dir.join("auth.json");
    let mut has_auth_json = false;
    let mut active_provider = None;
    let mut pool_entries = 0usize;

    if let Ok(raw) = std::fs::read_to_string(&auth_path) {
        has_auth_json = true;
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            active_provider = doc
                .get("active_provider")
                .and_then(Value::as_str)
                .map(String::from);
            if let Some(pool) = doc.get("credential_pool").and_then(Value::as_object) {
                for entries in pool.values() {
                    if let Some(arr) = entries.as_array() {
                        pool_entries += arr.len();
                    }
                }
            }
        }
    }

    let mut env_api_key_names = Vec::new();
    let env_path = profile_dir.join(".env");
    if let Ok(raw) = std::fs::read_to_string(&env_path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val_non_empty = !v.trim().is_empty();
                if val_non_empty && is_provider_api_key_name(key) {
                    env_api_key_names.push(key.to_string());
                }
            }
        }
    }

    let env_overrides_pool = has_auth_json && pool_entries > 0 && !env_api_key_names.is_empty();

    HermesAuthDiag {
        has_auth_json,
        active_provider,
        pool_entries,
        env_api_key_names,
        env_overrides_pool,
    }
}

fn is_provider_api_key_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.ends_with("_API_KEY") || upper.ends_with("_AUTH_TOKEN")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_env_override_over_hermes_auth_pool_without_leaking_values() {
        let dir = std::env::temp_dir().join(format!("mcp-ctrl-hermes-diag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(
            dir.join("auth.json"),
            r#"{"active_provider":"minimax-cn","credential_pool":{"minimax-cn":[{"label":"k1","status":"active"}]}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join(".env"),
            "# comment\nMINIMAX_CN_API_KEY=super-secret-value\nOTHER_VAR=hello\n",
        )
        .unwrap();

        let diag = inspect_hermes_profile_auth(&dir);
        assert!(diag.has_auth_json);
        assert_eq!(diag.active_provider.as_deref(), Some("minimax-cn"));
        assert_eq!(diag.pool_entries, 1);
        assert_eq!(diag.env_api_key_names, vec!["MINIMAX_CN_API_KEY"]);
        assert!(diag.env_overrides_pool);

        let rendered = diag.to_json().to_string();
        assert!(!rendered.contains("super-secret-value"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
