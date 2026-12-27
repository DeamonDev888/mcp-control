//! Lecture du `~/.ssh/config` local.

use super::*;

/// Entrée lue depuis `~/.ssh/config`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSshConfigHost {
    pub alias: String,
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
}

impl LocalSshConfigHost {
    /// Sérialise l'hôte SSH pour la réponse JSON de `ssh_config_hosts`.
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("alias".to_string(), Value::String(self.alias.clone()));
        m.insert("host".to_string(), Value::String(self.host.clone()));
        if let Some(ref u) = self.user {
            m.insert("user".to_string(), Value::String(u.clone()));
        }
        if let Some(p) = self.port {
            m.insert("port".to_string(), Value::from(p));
        }
        if let Some(ref k) = self.identity_file {
            m.insert("identity_file".to_string(), Value::String(k.clone()));
        }
        Value::Object(m)
    }
}

pub(super) fn strip_ssh_config_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return line[..idx].trim(),
            _ => {}
        }
    }
    line.trim()
}

pub(super) fn parse_ssh_config_kv(line: &str) -> Option<(String, &str)> {
    let cleaned = strip_ssh_config_comment(line);
    if cleaned.is_empty() {
        return None;
    }
    let sep = cleaned.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = cleaned[..sep].trim().to_ascii_lowercase();
    let mut val = cleaned[sep..].trim();
    if let Some(rest) = val.strip_prefix('=') {
        val = rest.trim();
    }
    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
        val = &val[1..val.len() - 1];
    }
    if key.is_empty() || val.is_empty() {
        None
    } else {
        Some((key, val))
    }
}

/// Parse le contenu d'un fichier OpenSSH (`~/.ssh/config`) et renvoie les hôtes concrets
/// (sans motifs wildcard `*` / `?` ni blocs `Match`).
pub fn parse_ssh_config_str(raw: &str) -> Vec<LocalSshConfigHost> {
    #[derive(Default)]
    struct Block {
        alias: Option<String>,
        hostname: Option<String>,
        user: Option<String>,
        port: Option<u16>,
        identity_file: Option<String>,
        skip: bool,
    }
    let flush = |b: Block, out: &mut Vec<LocalSshConfigHost>| {
        if b.skip {
            return;
        }
        let Some(alias) = b.alias else {
            return;
        };
        let host = b.hostname.unwrap_or_else(|| alias.clone());
        if host.is_empty() || host.starts_with('-') || host.chars().any(char::is_whitespace) {
            return;
        }
        if !out
            .iter()
            .any(|x| x.alias == alias && x.host == host && x.port == b.port)
        {
            out.push(LocalSshConfigHost {
                alias,
                host,
                user: b.user,
                port: b.port,
                identity_file: b.identity_file,
            });
        }
    };

    let mut out = Vec::new();
    let mut cur = Block::default();
    for line in raw.lines() {
        let Some((key, val)) = parse_ssh_config_kv(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                flush(std::mem::take(&mut cur), &mut out);
                let first_concrete = val
                    .split_whitespace()
                    .find(|p| !p.contains('*') && !p.contains('?') && !p.starts_with('!'));
                if let Some(a) = first_concrete {
                    cur.alias = Some(a.to_string());
                } else {
                    cur.skip = true;
                }
            }
            "match" => {
                flush(std::mem::take(&mut cur), &mut out);
                cur.skip = true;
            }
            _ if cur.skip || cur.alias.is_none() => {}
            "hostname" => cur.hostname = Some(val.to_string()),
            "user" => cur.user = Some(val.to_string()),
            "port" => cur.port = val.parse::<u16>().ok().filter(|&p| p > 0),
            "identityfile" if cur.identity_file.is_none() => {
                cur.identity_file = Some(val.to_string());
            }
            _ => {}
        }
    }
    flush(cur, &mut out);
    out
}

/// Lit les hôtes configurés dans `~/.ssh/config` (`HOME` puis `USERPROFILE`).
pub fn read_local_ssh_config_hosts() -> Vec<LocalSshConfigHost> {
    for var in ["HOME", "USERPROFILE"] {
        if let Some(dir) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let candidate = std::path::PathBuf::from(dir).join(".ssh").join("config");
            if let Ok(raw) = std::fs::read_to_string(&candidate) {
                return parse_ssh_config_str(&raw);
            }
        }
    }
    Vec::new()
}
