//! Pool de sessions SSH persistantes en Rust pur (`russh`).
//!
//! Remplace le spawn d'un `ssh.exe` + 3 threads OS par appel par une connexion
//! TCP/SSH persistante par `(host, port, user, identity_file)` sur laquelle
//! chaque commande ouvre un canal multiplexé (`channel_open_session` + `exec`)
//! en quelques millisecondes.
//!
//! Repli transparent (`PoolOutcome::Fallback`) vers `ssh.exe` si :
//! - la feature Cargo `ssh-pool` est désactivée ;
//! - aucune clé privée non chiffrée n'est lisible directement (clé avec
//!   passphrase gérée par `ssh-agent`, ProxyJump dans `~/.ssh/config`, etc.).

#[cfg(any(feature = "ssh-pool", test))]
use std::path::PathBuf;

/// Résultat d'une tentative d'exécution via le pool `russh`.
pub enum PoolOutcome {
    /// Commande exécutée avec succès (code de sortie 0), stdout capturé.
    Ok(String),
    /// Erreur SSH ou code de sortie non nul (inutile de retenter via `ssh.exe`).
    Err(String),
    /// Le pool ne peut pas gérer cette cible (ex. clé chiffrée / agent-only) :
    /// l'appelant doit basculer sur le client `ssh.exe` système.
    Fallback,
}

/// Clé canonique d'une session dans le pool.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SshPoolKey {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub identity_file: Option<String>,
}

impl SshPoolKey {
    pub fn new(host: &str, port: Option<u16>, user: &str, identity_file: Option<&str>) -> Self {
        let id = identity_file
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        Self {
            host: host.trim().to_string(),
            port: port.filter(|&p| p != 0).unwrap_or(22),
            user: user.trim().to_string(),
            identity_file: id,
        }
    }
}

/// Résout le répertoire personnel de l'utilisateur (`USERPROFILE` / `HOME`).
#[cfg(any(feature = "ssh-pool", test))]
fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Développe `~/...` en chemin absolu sous le répertoire personnel.
#[cfg(any(feature = "ssh-pool", test))]
pub(crate) fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = user_home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Liste ordonnée des fichiers de clé privée à tenter pour cette cible.
#[cfg(any(feature = "ssh-pool", test))]
pub(crate) fn resolve_key_candidates(identity_file: Option<&str>) -> Vec<PathBuf> {
    if let Some(raw) = identity_file.map(str::trim).filter(|s| !s.is_empty()) {
        return vec![expand_tilde_path(raw)];
    }
    let Some(home) = user_home_dir() else {
        return Vec::new();
    };
    let ssh_dir = home.join(".ssh");
    ["id_ed25519", "id_ecdsa", "id_rsa"]
        .into_iter()
        .map(|name| ssh_dir.join(name))
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(feature = "ssh-pool")]
mod imp {
    use super::{resolve_key_candidates, PoolOutcome, SshPoolKey};
    use russh::client;
    use russh::keys::{self, PrivateKeyWithHashAlg};
    use russh::ChannelMsg;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;
    use tokio::sync::Mutex;

    const MAX_SSH_PIPE: usize = 4 * 1024 * 1024;

    struct PoolHandler {
        host: String,
        port: u16,
    }

    impl client::Handler for PoolHandler {
        type Error = russh::Error;

        async fn check_server_key(
            &mut self,
            server_public_key: &keys::PublicKeyOrCertificate,
        ) -> Result<bool, Self::Error> {
            let pub_key: keys::PublicKey = match server_public_key {
                keys::PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
                keys::PublicKeyOrCertificate::Certificate(cert) => cert.public_key().clone().into(),
            };
            Ok(known_hosts_path()
                .is_some_and(|p| verify_host_key(&p, &self.host, self.port, &pub_key)))
        }
    }

    fn known_hosts_path() -> Option<PathBuf> {
        std::env::home_dir().map(|h| h.join(".ssh").join("known_hosts"))
    }

    /// Clés enregistrées pour cet hôte. `Err` si le fichier existe mais ne peut
    /// pas être lu ou analysé : on ne sait alors rien de l'hôte.
    fn recorded_keys(path: &Path, host: &str, port: u16) -> Result<Vec<keys::PublicKey>, ()> {
        match std::fs::File::open(path) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(()),
        }
        keys::known_hosts::known_host_keys_path(host, port, path)
            .map(|found| found.into_iter().map(|(_, k)| k).collect())
            .map_err(|_| ())
    }

    /// Parité `StrictHostKeyChecking=accept-new`, fermée par défaut :
    /// - hôte sans aucune clé enregistrée -> appris et accepté ;
    /// - hôte connu -> accepté seulement si la clé présentée est l'une des
    ///   siennes (une clé d'un autre algorithme est refusée) ;
    /// - `known_hosts` illisible -> refusé.
    pub(super) fn verify_host_key(
        path: &Path,
        host: &str,
        port: u16,
        presented: &keys::PublicKey,
    ) -> bool {
        match recorded_keys(path, host, port) {
            Ok(known) if known.is_empty() => {
                if let Err(e) =
                    keys::known_hosts::learn_known_hosts_path(host, port, presented, path)
                {
                    eprintln!("[ssh-pool] clé de {host}:{port} non enregistrée : {e}");
                }
                true
            }
            Ok(known) => known.iter().any(|k| k.key_data() == presented.key_data()),
            Err(()) => false,
        }
    }

    /// Place en tête les algorithmes des clés déjà enregistrées, comme le fait
    /// OpenSSH : sans cela, un hôte connu par sa seule clé ECDSA ou RSA
    /// présenterait son ed25519 et serait refusé à tort.
    pub(super) fn prefer_known_algorithms(
        preferred: &[keys::Algorithm],
        known: &[keys::PublicKey],
    ) -> Vec<keys::Algorithm> {
        let mut ordered = preferred.to_vec();
        // `discriminant` : les variantes RSA (SHA-256/512) visent la même clé.
        ordered.sort_by_key(|a| {
            !known
                .iter()
                .any(|k| std::mem::discriminant(&k.algorithm()) == std::mem::discriminant(a))
        });
        ordered
    }

    struct PoolState {
        sessions: Mutex<HashMap<SshPoolKey, Arc<client::Handle<PoolHandler>>>>,
    }

    fn runtime() -> &'static tokio::runtime::Runtime {
        static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
        RT.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("mcc-ssh-pool")
                .enable_all()
                .build()
                .expect("tokio runtime for ssh-pool")
        })
    }

    fn pool() -> &'static PoolState {
        static POOL: OnceLock<PoolState> = OnceLock::new();
        POOL.get_or_init(|| PoolState {
            sessions: Mutex::new(HashMap::new()),
        })
    }

    fn load_usable_keys(identity_file: Option<&str>) -> Vec<Arc<keys::PrivateKey>> {
        resolve_key_candidates(identity_file)
            .into_iter()
            .filter_map(|p| keys::load_secret_key(&p, None).ok().map(Arc::new))
            .collect()
    }

    async fn connect_and_auth(
        key: &SshPoolKey,
        connect_timeout: Duration,
    ) -> Result<Arc<client::Handle<PoolHandler>>, PoolOutcome> {
        let priv_keys = load_usable_keys(key.identity_file.as_deref());
        if priv_keys.is_empty() {
            return Err(PoolOutcome::Fallback);
        }

        let mut config = client::Config {
            inactivity_timeout: Some(Duration::from_secs(300)),
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        };
        let known = known_hosts_path()
            .and_then(|p| recorded_keys(&p, &key.host, key.port).ok())
            .unwrap_or_default();
        config.preferred.key = prefer_known_algorithms(&config.preferred.key, &known).into();
        let config = Arc::new(config);
        let handler = PoolHandler {
            host: key.host.clone(),
            port: key.port,
        };
        let addr = (key.host.as_str(), key.port);
        let mut handle = match tokio::time::timeout(
            connect_timeout,
            client::connect(config, addr, handler),
        )
        .await
        {
            Ok(Ok(h)) => h,
            Ok(Err(russh::Error::UnknownKey)) => {
                return Err(PoolOutcome::Err(format!(
                        "ssh {}@{} : clé d'hôte refusée (différente de celle de ~/.ssh/known_hosts, ou fichier illisible)",
                        key.user, key.host
                    )));
            }
            Ok(Err(e)) => {
                return Err(PoolOutcome::Err(format!(
                    "ssh {}@{} : {e}",
                    key.user, key.host
                )));
            }
            Err(_) => {
                return Err(PoolOutcome::Err(format!(
                    "ssh {}@{} : délai de connexion dépassé ({} s)",
                    key.user,
                    key.host,
                    connect_timeout.as_secs()
                )));
            }
        };

        let rsa_hash = handle
            .best_supported_rsa_hash()
            .await
            .ok()
            .flatten()
            .flatten();

        let mut authed = false;
        for priv_key in priv_keys {
            let alg = if priv_key.algorithm().is_rsa() {
                rsa_hash
            } else {
                None
            };
            let with_alg = PrivateKeyWithHashAlg::new(priv_key, alg);
            if let Ok(res) = handle.authenticate_publickey(&key.user, with_alg).await {
                if res.success() {
                    authed = true;
                    break;
                }
            }
        }
        if !authed {
            // La clé acceptée par le serveur est peut-être dans ssh-agent ou chiffrée :
            // on laisse `ssh.exe` tenter l'authentification.
            return Err(PoolOutcome::Fallback);
        }

        Ok(Arc::new(handle))
    }

    async fn open_channel_with_retry(
        key: &SshPoolKey,
        connect_timeout: Duration,
    ) -> Result<russh::Channel<client::Msg>, PoolOutcome> {
        let existing = {
            let g = pool().sessions.lock().await;
            g.get(key).cloned()
        };
        if let Some(handle) = existing {
            if let Ok(ch) = handle.channel_open_session().await {
                return Ok(ch);
            }
            // Session obsolète (veille, coupure réseau, redémarrage sshd) : on évince.
            let mut g = pool().sessions.lock().await;
            if g.get(key).is_some_and(|cur| Arc::ptr_eq(cur, &handle)) {
                g.remove(key);
            }
        }

        let handle = connect_and_auth(key, connect_timeout).await?;
        let ch = handle
            .channel_open_session()
            .await
            .map_err(|e| PoolOutcome::Err(format!("ssh {}@{} : {e}", key.user, key.host)))?;
        pool().sessions.lock().await.insert(key.clone(), handle);
        Ok(ch)
    }

    async fn exec_on_channel(
        mut channel: russh::Channel<client::Msg>,
        remote_cmd: &str,
        stdin_bytes: &[u8],
    ) -> Result<(Vec<u8>, Vec<u8>, Option<u32>), String> {
        channel
            .exec(true, remote_cmd)
            .await
            .map_err(|e| format!("exec ssh : {e}"))?;
        if !stdin_bytes.is_empty() {
            channel
                .data(stdin_bytes)
                .await
                .map_err(|e| format!("stdin ssh : {e}"))?;
        }
        let _ = channel.eof().await;

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut exit_code: Option<u32> = None;

        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => {
                    if stdout.len() < MAX_SSH_PIPE {
                        let take = data.len().min(MAX_SSH_PIPE - stdout.len());
                        stdout.extend_from_slice(&data[..take]);
                    }
                }
                ChannelMsg::ExtendedData { data, ext: 1 } => {
                    if stderr.len() < MAX_SSH_PIPE {
                        let take = data.len().min(MAX_SSH_PIPE - stderr.len());
                        stderr.extend_from_slice(&data[..take]);
                    }
                }
                ChannelMsg::ExitStatus { exit_status } => {
                    exit_code = Some(exit_status);
                }
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }
        Ok((stdout, stderr, exit_code))
    }

    pub fn try_exec(
        key: SshPoolKey,
        remote_cmd: &str,
        stdin_bytes: &[u8],
        connect_timeout_secs: u64,
        io_timeout_secs: u64,
    ) -> PoolOutcome {
        let cmd = remote_cmd.to_string();
        let stdin = stdin_bytes.to_vec();
        let conn_to = Duration::from_secs(connect_timeout_secs.clamp(2, 15));
        let io_to = Duration::from_secs(io_timeout_secs.clamp(2, 60));

        runtime().block_on(async move {
            let channel = match open_channel_with_retry(&key, conn_to).await {
                Ok(ch) => ch,
                Err(outcome) => return outcome,
            };
            match tokio::time::timeout(io_to, exec_on_channel(channel, &cmd, &stdin)).await {
                Ok(Ok((out, err, code))) => {
                    let stdout = String::from_utf8_lossy(&out).to_string();
                    let stderr = String::from_utf8_lossy(&err).to_string();
                    if code.unwrap_or(0) == 0
                        || (!stdout.trim().is_empty() && stderr.trim().is_empty())
                    {
                        PoolOutcome::Ok(stdout)
                    } else {
                        let msg = stderr.trim();
                        PoolOutcome::Err(format!(
                            "ssh {}@{} : {}",
                            key.user,
                            key.host,
                            if msg.is_empty() {
                                format!("code de sortie {}", code.unwrap_or(1))
                            } else {
                                msg.to_string()
                            }
                        ))
                    }
                }
                Ok(Err(e)) => {
                    pool().sessions.lock().await.remove(&key);
                    PoolOutcome::Err(format!("ssh {}@{} : {e}", key.user, key.host))
                }
                Err(_) => {
                    pool().sessions.lock().await.remove(&key);
                    PoolOutcome::Err(format!(
                        "ssh {}@{} : délai d'exécution dépassé ({} s)",
                        key.user,
                        key.host,
                        io_to.as_secs()
                    ))
                }
            }
        })
    }

    pub fn invalidate_host(host: &str) {
        let h = host.trim().to_string();
        if h.is_empty() {
            return;
        }
        runtime().block_on(async move {
            pool().sessions.lock().await.retain(|k, _| k.host != h);
        });
    }
}

#[cfg(not(feature = "ssh-pool"))]
mod imp {
    use super::{PoolOutcome, SshPoolKey};

    pub fn try_exec(
        _key: SshPoolKey,
        _remote_cmd: &str,
        _stdin_bytes: &[u8],
        _connect_timeout_secs: u64,
        _io_timeout_secs: u64,
    ) -> PoolOutcome {
        PoolOutcome::Fallback
    }

    pub fn invalidate_host(_host: &str) {}
}

pub fn try_exec(
    key: SshPoolKey,
    remote_cmd: &str,
    stdin_bytes: &[u8],
    connect_timeout_secs: u64,
    io_timeout_secs: u64,
) -> PoolOutcome {
    imp::try_exec(
        key,
        remote_cmd,
        stdin_bytes,
        connect_timeout_secs,
        io_timeout_secs,
    )
}

pub fn invalidate_host(host: &str) {
    imp::invalidate_host(host);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "ssh-pool")]
    #[test]
    fn cle_hote_apprise_puis_exigee_a_l_identique() {
        use russh::keys::{parse_public_key_base64, Algorithm, EcdsaCurve};
        let ed_a = parse_public_key_base64(
            "AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ",
        )
        .unwrap();
        let ed_b = parse_public_key_base64(
            "AAAAC3NzaC1lZDI1NTE5AAAAILIG2T/B0l0gaqj3puu510tu9N1OkQ4znY3LYuEm5zCF",
        )
        .unwrap();
        let ecdsa = parse_public_key_base64(
            "AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=",
        )
        .unwrap();
        let dir = std::env::temp_dir().join(format!("mcc-known-hosts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("known_hosts");
        let check = |k| imp::verify_host_key(&path, "srv.lan", 22, k);

        assert!(check(&ed_a), "premier contact : appris");
        assert!(check(&ed_a), "même clé : accepté");
        assert!(!check(&ed_b), "clé changée : refusé");
        assert!(!check(&ecdsa), "autre algorithme : refusé");

        // Fichier présent mais illisible (ici : un dossier) : refusé.
        assert!(!imp::verify_host_key(&dir, "srv.lan", 22, &ed_a));

        let ecdsa_alg = Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        };
        let order = imp::prefer_known_algorithms(
            &[Algorithm::Ed25519, ecdsa_alg.clone()],
            std::slice::from_ref(&ecdsa),
        );
        assert_eq!(order, vec![ecdsa_alg, Algorithm::Ed25519]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pool_key_normalise_port_et_identity_file() {
        let k1 = SshPoolKey::new(" 192.168.40.9 ", None, " deamon ", Some("   "));
        let k2 = SshPoolKey::new("192.168.40.9", Some(0), "deamon", None);
        let k3 = SshPoolKey::new("192.168.40.9", Some(22), "deamon", None);
        assert_eq!(k1, k2);
        assert_eq!(k2, k3);
        assert_eq!(k1.port, 22);
        assert_eq!(k1.identity_file, None);

        let k_custom =
            SshPoolKey::new("192.168.40.9", Some(2222), "deamon", Some("~/.ssh/id_test"));
        assert_eq!(k_custom.port, 2222);
        assert_eq!(k_custom.identity_file.as_deref(), Some("~/.ssh/id_test"));
        assert_ne!(k1, k_custom);
    }

    #[test]
    fn expand_tilde_et_resolution_cles() {
        let explicit = resolve_key_candidates(Some("~/.ssh/ma_cle_test"));
        assert_eq!(explicit.len(), 1);
        assert!(explicit[0].ends_with("ma_cle_test"));

        let abs = expand_tilde_path("/tmp/id_ed25519");
        assert_eq!(abs, PathBuf::from("/tmp/id_ed25519"));
    }

    #[test]
    fn cle_inexistante_bascule_en_fallback() {
        let key = SshPoolKey::new(
            "127.0.0.1",
            Some(22),
            "nobody",
            Some("/chemin/inexistant/id_ed25519_mcc_test"),
        );
        let out = try_exec(key, "echo ok", b"", 2, 2);
        assert!(
            matches!(out, PoolOutcome::Fallback),
            "une clé introuvable doit basculer proprement sur ssh.exe (Fallback)"
        );
    }
}
