//! TLS 1.3 réseau, épinglage sortant et appairage des serveurs LiteMCP verrouillés.
//!
//! Spécifié par `docs/auth.md` §3.4, §7, §8.1–§8.3, §9 et §10.
//!
//! - **Écoute hors loopback (DA5 = a)** : TLS 1.3 uniquement (`rustls` 0.23.46 sans
//!   `tls12`, les trois suites TLS 1.3 de `ring`, ALPN `http/1.1`), certificat
//!   auto-signé généré au premier lancement (`rcgen` 0.14.7) et persisté dans
//!   `<config_dir>/tls/server.crt`, clé privée au trousseau (`server-tls`) ou
//!   repli `<config_dir>/tls/server.key` à permissions restreintes (0600 / ACL
//!   utilisateur seul sous Windows), journalisé. Sans la feature `tls`, toute
//!   écoute hors loopback est refusée et le moteur reste en `127.0.0.1`.
//! - **Épinglage client (contrat C9)** : `PinnedServer` vérifie en temps constant
//!   l'empreinte `sha256:<64 hex>` du certificat feuille observé pendant la
//!   poignée de main TLS 1.3 ; toute différence ou tout repli HTTP est refusé.
//! - **Sondes et proxy signés** : vers un pair MCP Control (droit `lecture`) ou
//!   un serveur LiteMCP verrouillé (`401` + `WWW-Authenticate` de la lib), les
//!   requêtes sortantes sont signées avec `Signer` et vérifiées avec `PinnedServer`.
//! - **Action locale `server_pair` (droit `admin`)** : génère et range une clé
//!   cliente Ed25519 (trousseau `client-<hôte>:<port>` ou repli fichier
//!   `auth/clients/<keyid>.key`) et épingle le serveur dans
//!   `auth/clients/<keyid>.pin.json`.

use litemcp::auth::sign::{RequestToSign, Signer, SigningKey};
use litemcp::auth::PinnedServer;
use serde_json::{json, Value};
#[cfg(feature = "tls")]
use std::io::{Read, Write};
#[cfg(feature = "tls")]
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
#[cfg(feature = "tls")]
use std::time::Instant;

use crate::auth::secret::{self, SecretStore};
use crate::types::{iso_utc, lockv, now_ts, AppState, Server, Transport};

/// Compte du trousseau pour la clé privée TLS du serveur (`docs/auth.md` §9).
pub const ACCOUNT_TLS: &str = "server-tls";

/// En-tête `WWW-Authenticate` exact d'un serveur LiteMCP verrouillé (`litemcp/docs/auth.md` §2.7).
pub const LITEMCP_WWW_AUTH: &str = "Signature realm=\"litemcp\", tag=\"litemcp-auth-v1\"";

/// Motif affiché quand un serveur LiteMCP répond 401 Signature sans être appairé (lot M4 pt 4).
pub const LOCKED_SERVER_MSG: &str =
    "serveur LiteMCP verrouillé (401 Signature) — appairer avec l'action locale server_pair";

/// Motif affiché quand un serveur MCP répond 401 Bearer (ex. LiteMCP avec vérificateur Bearer).
pub const BEARER_LOCKED_MSG: &str =
    "serveur MCP protégé par jeton Bearer (401) — configurer l'en-tête Authorization dans les réglages du serveur";

/// Message affiché dans le journal et l'interface quand `ui_bind` hors loopback
/// est refusé faute de feature Cargo `tls` (DA5 = a, lot M4 pt 1).
pub const TLS_MISSING_BIND_MSG: &str =
    "Écoute réseau hors loopback refusée : binaire compilé sans la feature `tls` (DA5). Le moteur reste en 127.0.0.1.";

/// La feature Cargo `tls` est-elle compilée dans ce binaire ?
#[must_use]
pub const fn tls_compiled() -> bool {
    cfg!(feature = "tls")
}

/// Reconnaît le défi `WWW-Authenticate` d'un serveur LiteMCP verrouillé
/// (`Signature realm="litemcp", tag="litemcp-auth-v1"`).
#[must_use]
pub fn is_litemcp_auth_challenge(www_auth: &str) -> bool {
    let t = www_auth.trim();
    let Some(rest) = t.get(..9) else {
        return false;
    };
    rest.eq_ignore_ascii_case("signature")
        && t.contains("realm=\"litemcp\"")
        && t.contains("tag=\"litemcp-auth-v1\"")
}

/// Reconnaît un défi `WWW-Authenticate: Bearer` (ex. `Bearer` ou `Bearer realm="..."`).
#[must_use]
pub fn is_bearer_auth_challenge(www_auth: &str) -> bool {
    let t = www_auth.trim();
    let Some(prefix) = t.get(..6) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case("bearer") {
        return false;
    }
    t.len() == 6 || t.as_bytes()[6].is_ascii_whitespace()
}

/// Vérifie la forme canonique d'une empreinte de certificat TLS :
/// `sha256:` + 64 caractères hexadécimaux minuscules (`docs/auth.md` §3.4 et §7).
#[must_use]
pub fn valid_tls_fp(fp: &str) -> bool {
    let Some(hex) = fp.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// ---------- Dossier de configuration actif pour les sondes sortantes ----------

fn config_dir_slot() -> &'static Mutex<Option<PathBuf>> {
    static SLOT: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Enregistre le chemin du `config.json` actif pour que les sondes sortantes
/// (`probe_http`, `probe_peer`, `rpc_call_host`) trouvent `auth/clients/`.
pub fn set_config_path(config_path: &str) {
    let trimmed = config_path.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(parent) = Path::new(trimmed).parent() {
        if !parent.as_os_str().is_empty() {
            *lockv(config_dir_slot()) = Some(parent.to_path_buf());
        }
    }
}

/// Dossier de configuration courant (`MCC_CONFIG` prioritaire s'il est posé,
/// sinon le dernier chemin enregistré par le moteur).
#[must_use]
pub fn current_config_dir() -> PathBuf {
    if let Ok(env_cfg) = std::env::var("MCC_CONFIG") {
        let t = env_cfg.trim();
        if !t.is_empty() {
            if let Some(p) = Path::new(t).parent() {
                if !p.as_os_str().is_empty() {
                    return p.to_path_buf();
                }
            }
        }
    }
    if let Some(dir) = lockv(config_dir_slot()).clone() {
        return dir;
    }
    let resolved = crate::manage::resolve_config_path(
        env!("CARGO_MANIFEST_DIR"),
        std::env::var("MCC_CONFIG").ok(),
    );
    Path::new(&resolved)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Chemin du certificat TLS auto-signé persisté : `<config_dir>/tls/server.crt`.
#[must_use]
pub fn tls_cert_path(config_dir: &Path) -> PathBuf {
    config_dir.join("tls").join("server.crt")
}

/// Chemin du repli fichier de la clé privée TLS : `<config_dir>/tls/server.key`.
#[must_use]
pub fn tls_key_path(config_dir: &Path) -> PathBuf {
    config_dir.join("tls").join("server.key")
}

/// Dossier des identités clientes sortantes : `<config_dir>/auth/clients`.
#[must_use]
pub fn clients_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("auth").join("clients")
}

#[cfg(feature = "tls")]
fn decode_der_hex(hex: &str) -> Result<Vec<u8>, String> {
    let hex = hex.trim();
    if hex.len() < 64
        || !hex.len().is_multiple_of(2)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("matériel TLS illisible (hexadécimal minuscule attendu)".to_string());
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in 0..(hex.len() / 2) {
        let pair = hex.get(i * 2..i * 2 + 2).ok_or("matériel TLS tronqué")?;
        let b = u8::from_str_radix(pair, 16).map_err(|_| "octet TLS invalide")?;
        out.push(b);
    }
    Ok(out)
}

#[cfg(feature = "tls")]
fn read_optional_file(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("lecture {} impossible : {}", path.display(), e)),
    }
}

// ---------- Serveur TLS 1.3 (feature `tls`) ----------

#[cfg(feature = "tls")]
pub struct LoadedServerTls {
    pub server_config: Arc<rustls::ServerConfig>,
    pub cert_der: Vec<u8>,
    pub fingerprint: String,
    pub store: SecretStore,
    pub created: bool,
}

/// Construit une configuration `rustls::ServerConfig` **TLS 1.3 uniquement**,
/// trois suites de `ring`, ALPN `http/1.1`, sans authentification de client TLS.
#[cfg(feature = "tls")]
pub fn build_rustls_server_config(
    cert_der: &[u8],
    key_der: &[u8],
) -> Result<Arc<rustls::ServerConfig>, String> {
    // Valide d'abord par `litemcp::tls::TlsConfig` (contrat C10).
    let _ = litemcp::tls::TlsConfig::from_der(cert_der.to_vec(), key_der.to_vec())
        .map_err(|e| format!("configuration TLS refusée : {}", e.reason()))?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| "version TLS 1.3 impossible".to_string())?
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(cert_der.to_vec())],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key_der.to_vec().into()),
        )
        .map_err(|_| "certificat ou clé privée TLS incompatible".to_string())?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config.session_storage = rustls::server::ServerSessionMemoryCache::new(256);
    Ok(Arc::new(config))
}

/// Charge ou génère le certificat auto-signé TLS 1.3 et sa clé privée
/// (`docs/auth.md` §7 et §9).
///
/// - Clé privée : trousseau du système (compte `server-tls`), repli fichier
///   `<config_dir>/tls/server.key` à permissions restreintes (0600 / ACL).
/// - Certificat : `<config_dir>/tls/server.crt`.
/// - Échec fermé : un fichier corrompu ou désaccordé avec le certificat n'est
///   **jamais** écrasé silencieusement (il faut supprimer les deux fichiers
///   pour révoquer et régénérer, §7).
#[cfg(feature = "tls")]
pub fn load_or_create_server_tls(
    dir: &Path,
    service: Option<&str>,
    extra_sans: &[String],
) -> Result<LoadedServerTls, String> {
    let cert_file = tls_cert_path(dir);
    let key_file = tls_key_path(dir);
    let cert_opt = read_optional_file(&cert_file)?;
    let key_file_opt = read_optional_file(&key_file)?;
    let key_ring_opt = match service {
        Some(svc) => secret::load_client_key(Some(svc), ACCOUNT_TLS)
            .ok()
            .flatten(),
        None => None,
    };

    if let Some(cert_hex) = cert_opt {
        let cert_der = decode_der_hex(&cert_hex)?;
        let (key_hex, store) = if let Some(k) = key_ring_opt {
            (k, SecretStore::Keyring)
        } else if let Some(k) = key_file_opt {
            (k, SecretStore::File)
        } else {
            return Err(
                "certificat tls/server.crt présent mais clé privée introuvable (trousseau et tls/server.key)"
                    .to_string(),
            );
        };
        let key_der = decode_der_hex(&key_hex)?;
        let server_config = build_rustls_server_config(&cert_der, &key_der)?;
        let fingerprint = litemcp::tls::CertificateFingerprint::of_der(&cert_der).to_hex();
        return Ok(LoadedServerTls {
            server_config,
            cert_der,
            fingerprint,
            store,
            created: false,
        });
    }

    // Si `tls/server.key` existe seul sur disque sans `tls/server.crt`, on refuse
    // de l'écraser silencieusement (§7 : supprimer les deux fichiers pour régénérer).
    if key_file_opt.is_some() {
        return Err(
            "tls/server.key présent sans tls/server.crt — supprimer les deux fichiers pour régénérer"
                .to_string(),
        );
    }

    let mut sans: Vec<String> = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
    ];
    for ip in extra_sans {
        let t = ip.trim();
        if !t.is_empty() && !sans.iter().any(|s| s == t) {
            sans.push(t.to_string());
        }
    }
    let keypair =
        rcgen::KeyPair::generate().map_err(|_| "génération clé TLS impossible".to_string())?;
    let mut params = rcgen::CertificateParams::new(sans)
        .map_err(|_| "paramètres SAN du certificat TLS invalides".to_string())?;
    // AU-C09 : borner la validité à 365 jours (≤ 398 j exigés par Chrome/Edge/Safari).
    let now_sys = std::time::SystemTime::now();
    if let Some(nb) = now_sys.checked_sub(Duration::from_secs(86_400)) {
        params.not_before = nb.into();
    }
    params.not_after = (now_sys + Duration::from_secs(365 * 86_400)).into();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "mcp-control");
    let cert = params
        .self_signed(&keypair)
        .map_err(|_| "signature du certificat TLS auto-signé impossible".to_string())?;
    let cert_der = cert.der().to_vec();
    let key_der = keypair.serialize_der();
    let server_config = build_rustls_server_config(&cert_der, &key_der)?;
    let fingerprint = litemcp::tls::CertificateFingerprint::of_der(&cert_der).to_hex();

    let cert_hex = crate::crypto::hex(&cert_der);
    let key_hex = crate::crypto::hex(&key_der);

    let mut store = SecretStore::File;
    if let Some(svc) = service {
        if secret::store_client_key(svc, ACCOUNT_TLS, &key_hex).is_ok() {
            store = SecretStore::Keyring;
        }
    }
    if store == SecretStore::File {
        secret::write_secret_file(&key_file, &key_hex)?;
    }
    secret::write_secret_file(&cert_file, &cert_hex)?;

    Ok(LoadedServerTls {
        server_config,
        cert_der,
        fingerprint,
        store,
        created: true,
    })
}

/// Termine la poignée de main TLS 1.3 côté serveur avant la lecture HTTP.
/// Tout client TLS ≤ 1.2, HTTP en clair ou ALPN incompatible échoue ici.
#[cfg(feature = "tls")]
pub fn accept_tls_stream(
    mut stream: TcpStream,
    config: &Arc<rustls::ServerConfig>,
    deadline: Instant,
) -> Result<rustls::StreamOwned<rustls::ServerConnection, TcpStream>, String> {
    let mut conn = rustls::ServerConnection::new(Arc::clone(config))
        .map_err(|e| format!(" session TLS : {e}"))?;
    while conn.is_handshaking() {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            return Err("échéance dépassée pendant la poignée de main TLS".to_string());
        }
        let _ = stream.set_read_timeout(Some(remain));
        let _ = stream.set_write_timeout(Some(remain));
        if let Err(e) = conn.complete_io(&mut stream) {
            // Tenter d'écrire l'alerte TLS déjà préparée par rustls avant de fermer.
            let _ = conn.write_tls(&mut stream);
            let _ = stream.flush();
            return Err(format!("poignée de main TLS 1.3 refusée : {e}"));
        }
    }
    Ok(rustls::StreamOwned::new(conn, stream))
}

// ---------- Client TLS 1.3 et épinglage `PinnedServer` (feature `tls`) ----------

#[cfg(feature = "tls")]
#[derive(Debug)]
struct PinnedCertVerifier {
    expected: Option<PinnedServer>,
    observed: Arc<Mutex<Option<String>>>,
}

#[cfg(feature = "tls")]
impl rustls::client::danger::ServerCertVerifier for PinnedCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let fp = litemcp::tls::CertificateFingerprint::of_der(end_entity.as_ref()).to_hex();
        *lockv(&self.observed) = Some(fp.clone());
        if let Some(pinned) = &self.expected {
            if pinned.verify(&fp).is_err() {
                return Err(rustls::Error::General(
                    "empreinte du certificat TLS différente de l'épinglage (PinnedServer)".into(),
                ));
            }
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        // TLS 1.2 est strictement interdit (docs/auth.md §7).
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls12NotOfferedOrEnabled,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(feature = "tls")]
fn server_name_for(host: &str) -> Result<rustls::pki_types::ServerName<'static>, String> {
    let clean = host.trim().trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean.parse::<std::net::IpAddr>() {
        return Ok(rustls::pki_types::ServerName::IpAddress(ip.into()));
    }
    rustls::pki_types::ServerName::try_from(clean.to_string())
        .map_err(|_| format!("nom d'hôte TLS invalide : {host}"))
}

/// Exécute une requête HTTP/1.1 sur une connexion **TLS 1.3** (`ALPN http/1.1`).
///
/// - Si `expected_tls_fp` est `Some(fp)`, le certificat présenté par le serveur
///   est vérifié en temps constant par [`PinnedServer::verify`] pendant la
///   poignée de main : aucun octet HTTP n'est émis si l'empreinte diffère.
/// - Renvoie `(octets_reponse_http, empreinte_tls_observee)`.
#[cfg(feature = "tls")]
pub fn https_exchange_raw(
    host: &str,
    port: u16,
    raw_request: &[u8],
    timeout: Duration,
    expected_tls_fp: Option<&str>,
    max_read: usize,
) -> Result<(Vec<u8>, String), String> {
    let expected = match expected_tls_fp.map(str::trim).filter(|s| !s.is_empty()) {
        Some(fp) => {
            let p = PinnedServer::new(fp)
                .map_err(|_| format!("empreinte TLS épinglée mal formée : {fp}"))?;
            Some(p)
        }
        None => None,
    };
    let observed = Arc::new(Mutex::new(None));
    let verifier = Arc::new(PinnedCertVerifier {
        expected,
        observed: Arc::clone(&observed),
    });
    https_exchange_with(
        host,
        port,
        raw_request,
        timeout,
        verifier,
        &observed,
        expected_tls_fp,
        max_read,
        &|| Ok(()),
    )
}

/// Échange TLS 1.3 avec un vérificateur donné. `before_send` est appelé après la
/// poignée de main et avant le premier octet HTTP : son erreur abandonne l'appel.
#[cfg(feature = "tls")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn https_exchange_with(
    host: &str,
    port: u16,
    raw_request: &[u8],
    timeout: Duration,
    verifier: Arc<dyn rustls::client::danger::ServerCertVerifier>,
    observed: &Mutex<Option<String>>,
    expected_tls_fp: Option<&str>,
    max_read: usize,
    before_send: &dyn Fn() -> Result<(), String>,
) -> Result<(Vec<u8>, String), String> {
    let clean_host = host.trim().trim_start_matches('[').trim_end_matches(']');
    let addr: SocketAddr = (clean_host, port)
        .to_socket_addrs()
        .map_err(|e| format!("résolution {host}:{port} impossible : {e}"))?
        .next()
        .ok_or_else(|| format!("aucune adresse pour {host}:{port}"))?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut client_cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| "configuration client TLS 1.3 impossible".to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    client_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];

    let sname = server_name_for(host)?;
    let mut conn = rustls::ClientConnection::new(Arc::new(client_cfg), sname)
        .map_err(|e| format!("session client TLS : {e}"))?;

    let mut tcp = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("connexion {host}:{port} impossible : {e}"))?;
    let _ = tcp.set_read_timeout(Some(timeout));
    let _ = tcp.set_write_timeout(Some(timeout));

    // Si le serveur a déjà rejeté la connexion en clair avant la poignée de
    // main (503 d'admission TCP), lire ce refus sans émettre ClientHello
    // (sinon l'envoi sur socket fermée provoque un RST / 10053 sous Windows).
    let _ = tcp.set_nonblocking(true);
    let mut pre = [0u8; 4096];
    let pre_n = tcp.peek(&mut pre).unwrap_or(0);
    let _ = tcp.set_nonblocking(false);
    if pre_n >= 9 && pre[..pre_n].starts_with(b"HTTP/1.1 ") {
        let mut raw = Vec::new();
        let _ = tcp.set_read_timeout(Some(Duration::from_millis(200)));
        let mut chunk = [0u8; 4096];
        while raw.len() < 4096 {
            match tcp.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => raw.extend_from_slice(&chunk[..n]),
            }
        }
        return Err(format!(
            "{host}:{port} : refus pré-TLS : {}",
            String::from_utf8_lossy(&raw)
        ));
    }

    struct HandshakeTap<'a> {
        tcp: &'a mut TcpStream,
        captured: Vec<u8>,
    }
    impl Read for HandshakeTap<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.tcp.read(buf)?;
            if n > 0 && self.captured.len() < 4096 {
                let take = n.min(4096 - self.captured.len());
                self.captured.extend_from_slice(&buf[..take]);
            }
            Ok(n)
        }
    }
    impl Write for HandshakeTap<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.tcp.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.tcp.flush()
        }
    }

    let deadline = Instant::now() + timeout;
    let mut captured_head = Vec::new();
    while conn.is_handshaking() {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            return Err(format!(
                "{host}:{port} : échéance poignée de main TLS dépassée"
            ));
        }
        let _ = tcp.set_read_timeout(Some(remain));
        let _ = tcp.set_write_timeout(Some(remain));
        let mut tap = HandshakeTap {
            tcp: &mut tcp,
            captured: std::mem::take(&mut captured_head),
        };
        let io_res = conn.complete_io(&mut tap);
        captured_head = tap.captured;
        if let Err(e) = io_res {
            if captured_head.starts_with(b"HTTP/1.1 ") {
                return Err(format!(
                    "{host}:{port} : refus pré-TLS : {}",
                    String::from_utf8_lossy(&captured_head)
                ));
            }
            return Err(format!("{host}:{port} : refus TLS 1.3 : {e}"));
        }
    }

    let observed_fp = lockv(observed).clone().ok_or_else(|| {
        "aucun certificat serveur reçu pendant la poignée de main TLS".to_string()
    })?;
    if let Some(fp) = expected_tls_fp.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PinnedServer::new(fp)
            .map_err(|_| format!("empreinte TLS épinglée mal formée : {fp}"))?;
        p.verify(&observed_fp)
            .map_err(|_| format!("certificat TLS de {host}:{port} substitué ou modifié (attendu {fp}, observé {observed_fp})"))?;
    }

    before_send()?;

    let mut tls_stream = rustls::StreamOwned::new(conn, tcp);
    tls_stream
        .write_all(raw_request)
        .map_err(|e| format!("{host}:{port} write TLS : {e}"))?;
    let _ = tls_stream.flush();

    let mut data = Vec::new();
    let mut tmp = [0u8; 16384];
    let mut header_len: Option<usize> = None;
    loop {
        let remain = deadline.saturating_duration_since(Instant::now());
        if remain.is_zero() {
            break;
        }
        if header_len.is_none() {
            if let Some(p) = crate::find_sub(&data, b"\r\n\r\n") {
                header_len = Some(p + 4);
            }
        }
        if let Some(hl) = header_len {
            let head = String::from_utf8_lossy(&data[..hl]).to_lowercase();
            let body_bytes = &data[hl..];
            let complete = if head.contains("transfer-encoding: chunked") {
                body_bytes.starts_with(b"0\r\n")
                    || crate::find_sub(body_bytes, b"\r\n0\r\n").is_some()
            } else if let Some(cl) = head.lines().find_map(|l| {
                l.strip_prefix("content-length:")
                    .map(|v| v.trim().to_string())
            }) {
                body_bytes.len() >= cl.parse::<usize>().unwrap_or(usize::MAX)
            } else {
                false
            };
            if complete {
                break;
            }
        }
        let _ = tls_stream.sock.set_read_timeout(Some(remain));
        match tls_stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&tmp[..n]);
                if data.len() > max_read {
                    break;
                }
            }
            Err(e) => {
                if data.is_empty() {
                    return Err(format!("{host}:{port} read TLS : {e}"));
                }
                break;
            }
        }
    }
    if let Some(hl) = header_len {
        let head = String::from_utf8_lossy(&data[..hl]).to_lowercase();
        let body_bytes = &data[hl..];
        if let Some(cl) = head.lines().find_map(|l| {
            l.strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        }) {
            if body_bytes.len() < cl {
                return Err(format!(
                    "{host}:{port} réponse HTTPS tronquée ({}/{} octets)",
                    body_bytes.len(),
                    cl
                ));
            }
        }
    }
    Ok((data, observed_fp))
}

#[cfg(not(feature = "tls"))]
pub fn https_exchange_raw(
    host: &str,
    port: u16,
    _raw_request: &[u8],
    _timeout: Duration,
    _expected_tls_fp: Option<&str>,
    _max_read: usize,
) -> Result<(Vec<u8>, String), String> {
    Err(format!(
        "connexion TLS vers {host}:{port} impossible : binaire compilé sans la feature `tls`"
    ))
}

// ---------- Identités clientes sortantes (pairs et serveurs LiteMCP verrouillés) ----------

/// Identité cliente épinglée pour un serveur distant (pair MCP Control ou
/// serveur LiteMCP verrouillé).
pub struct OutboundIdentity {
    pub keyid: String,
    pub signer: Signer,
    pub server_pub: String,
    pub tls_fp: String,
    pub pinned: Option<PinnedServer>,
    /// Le trousseau a une clé pour ce serveur, même périmée (rotation interrompue) :
    /// ce poste y range ses clés, pas dans des fichiers.
    pub uses_keyring: bool,
}

impl OutboundIdentity {
    /// Signe une requête `POST` selon le profil RFC 9421 + RFC 9530 de `litemcp`.
    #[must_use]
    pub fn sign_headers(
        &self,
        method: &str,
        path: &str,
        authority: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Vec<(String, String)> {
        let req = RequestToSign::new(method, path, authority, headers, body);
        let signed = self.signer.headers(&req);
        signed
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
}

fn normalize_host(h: &str) -> String {
    let clean = h.trim().trim_start_matches('[').trim_end_matches(']');
    if crate::is_loopback_bind(clean) || crate::is_loopback_bind(h.trim()) {
        "127.0.0.1".to_string()
    } else {
        clean.to_ascii_lowercase()
    }
}

fn pin_matches_host_port(v: &Value, host: &str, port: u16) -> bool {
    let target_norm = normalize_host(host);
    if let (Some(h), Some(p)) = (
        v.get("host").and_then(|x| x.as_str()),
        v.get("port").and_then(|x| x.as_u64()),
    ) {
        if p == u64::from(port) && normalize_host(h) == target_norm {
            return true;
        }
    }
    if let Some(url) = v.get("url").and_then(|x| x.as_str()) {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or("")
            .trim_end_matches('/');
        if let Some((h, p_str)) = rest.rsplit_once(':') {
            if let Ok(p) = p_str.parse::<u16>() {
                if p == port && normalize_host(h) == target_norm {
                    return true;
                }
            }
        }
    }
    false
}

/// Liste les cibles `(hôte, port)` déjà épinglées dans `auth/clients/*.pin.json`
/// (pour la découverte de pairs appairés même hors cache ARP ou sur port non standard).
#[must_use]
pub fn pinned_peer_targets(config_dir: &Path) -> Vec<(String, u16)> {
    let dir = clients_dir(config_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".pin.json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let url_str = v.get("url").and_then(|x| x.as_str()).unwrap_or("");
        let (url_https, url_rest) = if let Some(r) = url_str.strip_prefix("https://") {
            (true, Some(r.trim_end_matches('/')))
        } else if let Some(r) = url_str.strip_prefix("http://") {
            (false, Some(r.trim_end_matches('/')))
        } else {
            (false, None)
        };
        let url_parts = url_rest.and_then(|rest| {
            if let Some(bracketed) = rest.strip_prefix('[') {
                let (h, after) = bracketed.split_once(']')?;
                let p = after
                    .strip_prefix(':')
                    .and_then(|s| s.parse::<u16>().ok())
                    .filter(|&p| p > 0)
                    .unwrap_or(if url_https { 443 } else { 80 });
                Some((h.to_string(), p))
            } else if let Some((h, p_str)) = rest.rsplit_once(':') {
                let p = p_str.parse::<u16>().ok().filter(|&p| p > 0)?;
                Some((h.to_string(), p))
            } else if !rest.is_empty() {
                Some((rest.to_string(), if url_https { 443 } else { 80 }))
            } else {
                None
            }
        });
        let host = v
            .get("host")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| url_parts.as_ref().map(|(h, _)| h.clone()));
        let port = v
            .get("port")
            .and_then(|x| x.as_u64())
            .and_then(|p| u16::try_from(p).ok())
            .filter(|&p| p > 0)
            .or_else(|| url_parts.as_ref().map(|(_, p)| *p));
        if let (Some(h), Some(p)) = (host, port) {
            let entry = (h, p);
            if !targets.contains(&entry) {
                targets.push(entry);
            }
        }
    }
    targets
}

/// Liste les hôtes déjà épinglés dans `auth/clients/*.pin.json` (pour la
/// découverte de pairs appairés même hors cache ARP).
#[must_use]
pub fn pinned_peer_hosts(config_dir: &Path) -> Vec<String> {
    let mut hosts = Vec::new();
    for (h, _) in pinned_peer_targets(config_dir) {
        if !hosts.contains(&h) {
            hosts.push(h);
        }
    }
    hosts
}

/// Retrouve le fichier `<keyid>.pin.json` le plus récent pour `(host, port)`.
#[must_use]
pub fn find_existing_pin(config_dir: &Path, host: &str, port: u16) -> Option<Value> {
    let dir = clients_dir(config_dir);
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut best: Option<(String, std::time::SystemTime, Value)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".pin.json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if !pin_matches_host_port(&v, host, port) {
            continue;
        }
        let paired_at = v
            .get("paired_at")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let replace = match &best {
            None => true,
            Some((prev_ts, prev_mt, _)) => {
                paired_at > *prev_ts || (paired_at == *prev_ts && mtime > *prev_mt)
            }
        };
        if replace {
            best = Some((paired_at, mtime, v));
        }
    }
    best.map(|(_, _, v)| v)
}

/// Vérifie qu'un serveur déjà épinglé pour `(host, port)` n'a changé ni de
/// clé publique Ed25519 (`server_pub`), ni d'empreinte de certificat TLS
/// (`tls_fp`), et n'a pas subi de repli de TLS vers HTTP (`docs/auth.md` §3.4 et §7).
pub fn verify_no_identity_change(
    config_dir: &Path,
    host: &str,
    port: u16,
    new_server_pub: &str,
    new_tls_fp: &str,
) -> Result<(), String> {
    let Some(existing) = find_existing_pin(config_dir, host, port) else {
        return Ok(());
    };
    let old_pub = existing
        .get("server_pub")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let old_tls = existing
        .get("tls_fp")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    if !old_pub.is_empty()
        && !new_server_pub.is_empty()
        && !crate::crypto::ct_eq(old_pub.as_bytes(), new_server_pub.as_bytes())
    {
        return Err(format!(
            "l'identité Ed25519 du serveur {host}:{port} a CHANGÉ par rapport à l'épinglage existant — refus explicite (pas de contournement silencieux)"
        ));
    }
    if !old_tls.is_empty() {
        if new_tls_fp.trim().is_empty() {
            return Err(format!(
                "le serveur {host}:{port} avait une empreinte TLS épinglée ({old_tls}) et répond maintenant sans TLS — repli refusé"
            ));
        }
        let pinned = PinnedServer::new(old_tls).map_err(|_| {
            format!("empreinte TLS épinglée mal formée pour {host}:{port} : {old_tls}")
        })?;
        if pinned.verify(new_tls_fp.trim()).is_err() {
            return Err(format!(
                "le certificat TLS du serveur {host}:{port} a CHANGÉ par rapport à l'épinglage existant (attendu {old_tls}, reçu {new_tls_fp}) — refus explicite"
            ));
        }
    }
    Ok(())
}

/// Charge l'identité cliente sortante (`Signer` + `PinnedServer`) pour `(host, port)`
/// depuis `<config_dir>/auth/clients/`.
pub fn outbound_identity_for_dir(
    config_dir: &Path,
    host: &str,
    port: u16,
) -> Result<Option<OutboundIdentity>, String> {
    outbound_identity_with(config_dir, secret::service().as_deref(), host, port)
}

/// Comptes du trousseau où peut se trouver la clé cliente d'un serveur : l'hôte
/// demandé, sa forme normalisée, puis l'hôte écrit dans l'épinglage.
fn comptes_client(host: &str, port: u16, pin_host: &str) -> Vec<String> {
    let mut comptes = Vec::new();
    for h in [host, normalize_host(host).as_str(), pin_host] {
        let compte = format!("client-{h}:{port}");
        if !h.is_empty() && !comptes.contains(&compte) {
            comptes.push(compte);
        }
    }
    comptes
}

/// Fin d'une rotation : range la nouvelle clé au trousseau à la place de
/// l'ancienne, puis efface sa copie fichier. Au moindre doute le fichier reste :
/// [`outbound_identity_with`] y retrouve la clé.
pub(crate) fn ranger_cle_au_trousseau(
    svc: &str,
    pin_host: &str,
    host: &str,
    port: u16,
    bloc: &str,
    fichier: &Path,
) {
    let compte = format!("client-{pin_host}:{port}");
    if secret::store_client_key(svc, &compte, bloc).is_err()
        || secret::load_client_key(Some(svc), &compte)
            .ok()
            .flatten()
            .as_deref()
            != Some(bloc)
    {
        return;
    }
    let _ = std::fs::remove_file(fichier);
    for autre in comptes_client(host, port, pin_host) {
        if autre != compte {
            secret::delete_client_key(Some(svc), &autre);
        }
    }
}

/// Variante à service de trousseau explicite (`None` = fichiers seulement).
pub(crate) fn outbound_identity_with(
    config_dir: &Path,
    svc: Option<&str>,
    host: &str,
    port: u16,
) -> Result<Option<OutboundIdentity>, String> {
    let Some(pin) = find_existing_pin(config_dir, host, port) else {
        return Ok(None);
    };
    let keyid = pin
        .get("keyid")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if !crate::auth::registry::valid_keyid(&keyid) {
        return Err(format!(
            "épinglage illisible pour {host}:{port} (keyid invalide)"
        ));
    }
    let tls_fp = pin
        .get("tls_fp")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let pinned = if tls_fp.is_empty() {
        None
    } else {
        let p = PinnedServer::new(&tls_fp)
            .map_err(|_| format!("empreinte TLS épinglée invalide pour {host}:{port}"))?;
        Some(p)
    };
    let server_pub = pin
        .get("server_pub")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    // Le compte du trousseau est nommé par serveur, pas par clé : pendant une
    // rotation il porte encore l'ancienne. Seule compte celle de l'épinglage.
    let attendue = pin
        .get("public_key")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let pin_host = pin.get("host").and_then(|x| x.as_str()).unwrap_or("");
    let blocs: Vec<String> = comptes_client(host, port, pin_host)
        .iter()
        .filter_map(|acct| secret::load_client_key(svc, acct).ok().flatten())
        .collect();
    let uses_keyring = !blocs.is_empty();
    let block = blocs.into_iter().find(|b| {
        attendue.is_empty()
            || SigningKey::import(b)
                .is_ok_and(|k| crate::crypto::hex(&k.verifying_key().to_bytes()) == attendue)
    });
    let block = match block {
        Some(b) => b,
        None => {
            let key_path = clients_dir(config_dir).join(format!("{keyid}.key"));
            std::fs::read_to_string(&key_path).map_err(|_| {
                format!(
                    "clé privée cliente {keyid} introuvable pour {host}:{port} (trousseau et {})",
                    key_path.display()
                )
            })?
        }
    };
    let key = SigningKey::import(&block)
        .map_err(|_| format!("clé privée cliente {keyid} illisible pour {host}:{port}"))?;
    Ok(Some(OutboundIdentity {
        keyid: keyid.clone(),
        signer: Signer::new(key).with_keyid(keyid),
        server_pub,
        tls_fp,
        pinned,
        uses_keyring,
    }))
}

/// Charge l'identité cliente sortante pour `(host, port)` dans le dossier de
/// configuration actif.
pub fn outbound_identity_for(host: &str, port: u16) -> Result<Option<OutboundIdentity>, String> {
    outbound_identity_for_dir(&current_config_dir(), host, port)
}

/// État public d'authentification sortante d'un serveur MCP (aucune clé privée).
#[derive(Clone, Debug, Default)]
pub struct ServerAuthStatus {
    pub locked: bool,
    pub paired: bool,
    pub keyid: Option<String>,
    pub public_key: Option<String>,
    pub fingerprint: Option<String>,
}

/// Calcule l'état d'authentification sortante d'un serveur (401 observé et/ou
/// épinglage Ed25519 actif dans `auth/clients/*.pin.json`).
pub fn server_auth_status(s: &Server) -> ServerAuthStatus {
    let err_sig_locked = s
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("verrouillé (401 Signature)"));
    let err_bearer_locked = s
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("protégé par jeton Bearer (401)"));
    let err_locked = err_sig_locked || err_bearer_locked;
    if let Transport::Http { host, port, .. } = &s.transport {
        // Pour un serveur distant (ex. 192.168.40.9:23080), `host` prime sur
        // `bound_host` (souvent `127.0.0.1` côté machine distante) afin de ne
        // pas entrer en collision avec un épinglage local sur le même port.
        let h = host
            .as_deref()
            .or(s.bound_host.as_deref())
            .unwrap_or("127.0.0.1");
        if let Some(pin) = find_existing_pin(&current_config_dir(), h, *port) {
            let keyid = pin.get("keyid").and_then(|x| x.as_str()).map(String::from);
            let public_key = pin
                .get("public_key")
                .and_then(|x| x.as_str())
                .map(String::from);
            let fingerprint = public_key
                .as_deref()
                .and_then(crate::auth::registry::short_fingerprint_of);
            return ServerAuthStatus {
                locked: true,
                // Si la dernière sonde a encore reçu un 401, l'appairage est
                // périmé ou rejeté : laisser `paired = false` pour afficher le
                // bouton « Appairer ce serveur ».
                paired: !err_locked,
                keyid,
                public_key,
                fingerprint,
            };
        }
    }
    ServerAuthStatus {
        locked: err_locked,
        paired: false,
        keyid: None,
        public_key: None,
        fingerprint: None,
    }
}

/// Indique si le serveur est verrouillé par signature RFC 9421 (401 observé ou
/// déjà appairé localement).
pub fn is_server_locked(s: &Server) -> bool {
    server_auth_status(s).locked
}

/// Après un nouvel appairage, efface les épinglages et clés privées précédents de la
/// même cible : ils restaient sur le disque et pouvaient être choisis à la place.
pub fn retirer_anciens_epinglages(
    config_dir: &Path,
    host: &str,
    port: u16,
    keyid_garde: &str,
) -> usize {
    let dir = clients_dir(config_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut retires = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(keyid) = name.strip_suffix(".pin.json") else {
            continue;
        };
        if keyid == keyid_garde || !crate::auth::registry::valid_keyid(keyid) {
            continue;
        }
        let meme_cible = std::fs::read_to_string(entry.path())
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|v| pin_matches_host_port(&v, host, port));
        if meme_cible && std::fs::remove_file(entry.path()).is_ok() {
            let _ = std::fs::remove_file(dir.join(format!("{keyid}.key")));
            retires += 1;
        }
    }
    retires
}

/// Retire l'appairage Ed25519 (`.pin.json`, `.key` et trousseau) d'un sous-serveur
/// HTTP. Action locale uniquement (`ADMIN_ACTIONS`).
pub fn handle_server_unpair(state: &Arc<AppState>, body: &str) -> Value {
    set_config_path(&state.config_path);
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("JSON invalide : {e}")}),
    };
    let mut resolved_id: Option<String> = None;
    let (host, port) = if let Some(sid) = req.get("id").and_then(|x| x.as_str()) {
        let servers = lockv(&state.servers);
        let Some(s) = servers.iter().find(|s| s.id == sid) else {
            return json!({"ok": false, "error": format!("serveur inconnu : {sid}")});
        };
        resolved_id = Some(s.id.clone());
        match &s.transport {
            Transport::Http { host, port, .. } => {
                let h = s
                    .bound_host
                    .as_deref()
                    .or(host.as_deref())
                    .unwrap_or("127.0.0.1")
                    .to_string();
                (h, *port)
            }
            Transport::Stdio { .. } => {
                return json!({
                    "ok": false,
                    "error": "server_unpair ne s'applique qu'aux serveurs HTTP"
                });
            }
        }
    } else {
        let Some(h) = req
            .get("host")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return json!({"ok": false, "error": "id ou host+port requis"});
        };
        let Some(p) = req
            .get("port")
            .and_then(|x| x.as_u64())
            .and_then(|p| u16::try_from(p).ok())
        else {
            return json!({"ok": false, "error": "port valide requis"});
        };
        (h.to_string(), p)
    };

    let config_dir = if state.config_path.trim().is_empty() {
        current_config_dir()
    } else {
        Path::new(&state.config_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(current_config_dir)
    };
    let dir = clients_dir(&config_dir);
    let mut removed_keyids: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".pin.json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if !pin_matches_host_port(&v, &host, port) {
                continue;
            }
            let kid = v
                .get("keyid")
                .and_then(|x| x.as_str())
                .map(String::from)
                .unwrap_or_else(|| name.trim_end_matches(".pin.json").to_string());
            let _ = std::fs::remove_file(entry.path());
            // AU-C05 : valider la grammaire `keyid` avant suppression de `{kid}.key`.
            if crate::auth::registry::valid_keyid(&kid) {
                let _ = std::fs::remove_file(dir.join(format!("{kid}.key")));
            }
            removed_keyids.push(kid);
        }
    }
    let svc = secret::service();
    let norm = normalize_host(&host);
    secret::delete_client_key(svc.as_deref(), &format!("client-{host}:{port}"));
    if norm != host {
        secret::delete_client_key(svc.as_deref(), &format!("client-{norm}:{port}"));
    }
    if removed_keyids.is_empty() {
        return json!({"ok": false, "error": "aucun appairage actif pour ce serveur"});
    }
    if let Some(ref sid) = resolved_id {
        let mut servers = lockv(&state.servers);
        if let Some(s) = servers.iter_mut().find(|s| s.id == *sid) {
            s.last_error = None;
        }
    }
    crate::manage::add_log(
        state,
        "info",
        &format!(
            "[auth] server_unpair : épinglage retiré pour {host}:{port} ({})",
            removed_keyids.join(", ")
        ),
    );
    json!({
        "ok": true,
        "id": resolved_id,
        "host": host,
        "port": port,
        "removed": removed_keyids.len(),
        "keyids": removed_keyids,
    })
}

// ---------- Action locale `server_pair` (droit `admin`, lot M4 point 5) ----------

/// Action locale `server_pair` (droit `admin`, exclue du gateway) : génère une
/// paire de clés Ed25519 cliente pour un serveur LiteMCP verrouillé, range la
/// clé privée au trousseau (`client-<hôte>:<port>`) ou en repli fichier 0600
/// (`auth/clients/<keyid>.key`), et écrit l'épinglage `auth/clients/<keyid>.pin.json`.
pub fn handle_server_pair(state: &Arc<AppState>, body: &str) -> Value {
    set_config_path(&state.config_path);
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("body invalide: {e}")}),
    };

    let id_param = req
        .get("id")
        .or_else(|| req.get("server"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let mut target_host: Option<String> = req
        .get("host")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let mut target_port: Option<u16> = req
        .get("port")
        .and_then(|x| x.as_u64())
        .filter(|p| (1..=65535).contains(p))
        .map(|p| p as u16);

    if let Some(url) = req.get("url").and_then(|x| x.as_str()) {
        match crate::auth::cli::parse_url_scheme(url) {
            Ok((_https, h, p)) => {
                target_host = Some(h);
                target_port = Some(p);
            }
            Err(e) => return json!({"ok": false, "error": e}),
        }
    }

    let mut resolved_id: Option<String> = None;
    if let Some(ref sid) = id_param {
        let servers = lockv(&state.servers);
        let Some(srv) = servers.iter().find(|s| s.id == *sid) else {
            return json!({"ok": false, "error": format!("serveur inconnu : {sid}")});
        };
        match &srv.transport {
            Transport::Http { host, port, .. } => {
                let h = srv
                    .bound_host
                    .clone()
                    .or_else(|| host.clone())
                    .unwrap_or_else(|| "127.0.0.1".to_string());
                target_host.get_or_insert(h);
                target_port.get_or_insert(*port);
                resolved_id = Some(srv.id.clone());
            }
            Transport::Stdio { .. } => {
                return json!({
                    "ok": false,
                    "error": "server_pair ne s'applique qu'aux serveurs HTTP"
                });
            }
        }
    }

    let (Some(host), Some(port)) = (target_host, target_port) else {
        return json!({
            "ok": false,
            "error": "cible manquante : fournir `id` (serveur HTTP connu) ou `host` + `port`"
        });
    };

    if resolved_id.is_none() {
        let norm = normalize_host(&host);
        let servers = lockv(&state.servers);
        resolved_id = servers.iter().find_map(|s| match &s.transport {
            Transport::Http {
                host: sh, port: sp, ..
            } if *sp == port => {
                let h = s
                    .bound_host
                    .as_deref()
                    .or(sh.as_deref())
                    .unwrap_or("127.0.0.1");
                if normalize_host(h) == norm {
                    Some(s.id.clone())
                } else {
                    None
                }
            }
            _ => None,
        });
    }

    let tls_fp = req
        .get("tls_fp")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if tls_fp.is_empty() && !crate::is_loopback_bind(&host) {
        return json!({
            "ok": false,
            "error": "DA5 : empreinte tls_fp requise hors loopback (HTTP clair interdit sur le réseau)"
        });
    }
    if !tls_fp.is_empty() && !valid_tls_fp(&tls_fp) {
        return json!({
            "ok": false,
            "error": "empreinte tls_fp invalide (attendu sha256:<64 hex minuscules>)"
        });
    }

    let server_pub = req
        .get("server_pub")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if !server_pub.is_empty() && crate::auth::registry::decode_public_key(&server_pub).is_none() {
        return json!({
            "ok": false,
            "error": "server_pub invalide (attendu 64 hex minuscules Ed25519)"
        });
    }

    let config_dir = if state.config_path.trim().is_empty() {
        current_config_dir()
    } else {
        Path::new(&state.config_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(current_config_dir)
    };

    if let Err(e) = verify_no_identity_change(&config_dir, &host, port, &server_pub, &tls_fp) {
        return json!({"ok": false, "error": e});
    }

    let keyid = match req
        .get("keyid")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(k) => {
            if !crate::auth::registry::valid_keyid(k) {
                return json!({
                    "ok": false,
                    "error": "keyid hors grammaire (attendu mcc-<préfixe>-<16 hex>)"
                });
            }
            k.to_string()
        }
        None => match crate::random_hex(1) {
            Some(hex) => format!("mcc-srv-{hex}"),
            None => {
                return json!({
                    "ok": false,
                    "error": "entropie OS indisponible"
                });
            }
        },
    };

    let cle = SigningKey::generate();
    let vk = cle.verifying_key();
    let public_key = crate::crypto::hex(&vk.to_bytes());
    let public_key_block = vk.export();
    let fingerprint = vk.fingerprint().full();
    let fingerprint_court = vk.fingerprint().short();

    let compte = format!("client-{host}:{port}");
    let bloc_prive = cle.export();
    let mut store = SecretStore::File;
    if let Some(svc) = secret::service() {
        if secret::store_client_key(&svc, &compte, &bloc_prive).is_ok() {
            store = SecretStore::Keyring;
        }
    }
    let dir_clients = clients_dir(&config_dir);
    if store == SecretStore::File {
        let key_path = dir_clients.join(format!("{keyid}.key"));
        if let Err(e) = secret::write_secret_file(&key_path, &bloc_prive) {
            return json!({
                "ok": false,
                "error": format!("enregistrement de la clé privée impossible : {e}")
            });
        }
    }

    let scheme = if tls_fp.is_empty() { "http" } else { "https" };
    let pin = json!({
        "url": format!("{scheme}://{host}:{port}"),
        "host": host,
        "port": port,
        "server_id": resolved_id,
        "server_keyid": req.get("server_keyid").and_then(|x| x.as_str()).unwrap_or("litemcp-server"),
        "server_pub": server_pub,
        "tls_fp": tls_fp,
        "keyid": keyid,
        "public_key": public_key,
        "paired_at": iso_utc(now_ts()),
    });
    let pin_path = dir_clients.join(format!("{keyid}.pin.json"));
    let pin_text = serde_json::to_string_pretty(&pin).unwrap_or_default();
    if let Err(e) = secret::write_secret_file(&pin_path, &pin_text) {
        return json!({
            "ok": false,
            "error": format!("écriture de l'épinglage impossible : {e}")
        });
    }
    // AU-C08 : purger les anciens `.pin.json` / `.key` du même `(host, port)`
    // pour éviter toute désynchronisation avec la nouvelle clé du trousseau.
    if let Ok(entries) = std::fs::read_dir(&dir_clients) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if !fname.ends_with(".pin.json") || entry.path() == pin_path {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if !pin_matches_host_port(&v, &host, port) {
                continue;
            }
            let _ = std::fs::remove_file(entry.path());
            if let Some(old_kid) = v.get("keyid").and_then(|x| x.as_str()) {
                if old_kid != keyid && crate::auth::registry::valid_keyid(old_kid) {
                    let _ = std::fs::remove_file(dir_clients.join(format!("{old_kid}.key")));
                }
            }
        }
    }

    crate::manage::add_log(
        state,
        "info",
        &format!(
            "[auth] server_pair : clé cliente {} ({}) créée pour {}:{} — stockage : {}",
            keyid,
            fingerprint_court,
            host,
            port,
            store.as_str()
        ),
    );

    json!({
        "ok": true,
        "id": resolved_id,
        "host": host,
        "port": port,
        "keyid": keyid,
        "public_key": public_key,
        "public_key_block": public_key_block,
        "fingerprint": fingerprint,
        "fingerprint_court": fingerprint_court,
        "tls_fp": tls_fp,
        "store": store.as_str(),
    })
}

/// Statut d'appairage du poste local vis-à-vis de la passerelle locale
/// (`127.0.0.1:<ui_port>`). Lecture seule sans accès au trousseau OS afin de
/// rester léger à chaque cycle `/api/state` : vérifie la présence d'un fichier
/// `.pin.json` local ET d'un client actif correspondant dans `auth.clients`.
pub fn local_client_status(state: &Arc<AppState>) -> Value {
    let config_dir = if state.config_path.trim().is_empty() {
        current_config_dir()
    } else {
        Path::new(&state.config_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(current_config_dir)
    };
    let (ui_port, tls_fp, server_pub) = {
        let st = lockv(&state.settings);
        let pubk = st
            .auth
            .server
            .as_ref()
            .map(|s| s.public_key.clone())
            .unwrap_or_default();
        (st.ui_port, st.auth.tls_fp.clone(), pubk)
    };
    let scheme = if tls_fp.is_empty() { "http" } else { "https" };
    let url = format!("{scheme}://127.0.0.1:{ui_port}");

    if let Some(pin) = find_existing_pin(&config_dir, "127.0.0.1", ui_port) {
        let pin_kid = pin.get("keyid").and_then(|x| x.as_str()).unwrap_or("");
        let pin_pub = pin.get("public_key").and_then(|x| x.as_str()).unwrap_or("");
        let pin_srv_pub = pin.get("server_pub").and_then(|x| x.as_str()).unwrap_or("");
        let srv_ok = server_pub.is_empty() || pin_srv_pub.is_empty() || pin_srv_pub == server_pub;
        if !pin_kid.is_empty() && srv_ok {
            let st = lockv(&state.settings);
            if let Some(rec) = st.auth.find(pin_kid) {
                let key_ok = pin_pub.is_empty() || rec.public_key == pin_pub;
                if rec.is_active() && key_ok {
                    return json!({
                        "paired": true,
                        "keyid": rec.keyid,
                        "label": rec.label,
                        "rights": rec.rights,
                        "fingerprint_court": crate::auth::registry::short_fingerprint_of(&rec.public_key).unwrap_or_default(),
                        "url": url,
                    });
                }
            }
        }
    }
    json!({
        "paired": false,
        "keyid": Value::Null,
        "label": Value::Null,
        "rights": [],
        "fingerprint_court": Value::Null,
        "url": url,
    })
}

/// Action locale `local_client_pair` (droit `admin`, exclue du gateway `/mcp`) :
/// appaire en 1 clic ce poste local avec la passerelle MCP Control (`127.0.0.1:<ui_port>`)
/// sans passer par le terminal.
///
/// Respecte intégralement `docs/auth.md` :
/// - génère une paire Ed25519 dédiée (`mcc-local-<16hex>`) ;
/// - range la clé privée dans le trousseau (`client-127.0.0.1:<ui_port>`) ou
///   en repli fichier 0600/ACL (`auth/clients/<keyid>.key`) ;
/// - écrit l'épinglage `auth/clients/<keyid>.pin.json` pour `mcp-control bridge` ;
/// - inscrit la clé publique seule dans `auth.clients[]` (jamais de clé privée
///   dans `config.json`) avec les droits choisis (jamais `admin`).
pub fn handle_local_client_pair(state: &Arc<AppState>, req: &Value) -> Value {
    set_config_path(&state.config_path);

    let rights: Vec<String> = match req.get("rights").and_then(|x| x.as_array()) {
        Some(arr) => {
            let parsed: Vec<String> = arr
                .iter()
                .filter_map(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if parsed
                .iter()
                .any(|r| !crate::auth::registry::is_grantable(r))
            {
                return json!({
                    "ok": false,
                    "error": crate::auth::registry::RegistryError::DroitRefuse.motif()
                });
            }
            if parsed.is_empty() {
                vec![crate::auth::registry::RIGHT_LECTURE.to_string()]
            } else {
                parsed
            }
        }
        None => vec![
            crate::auth::registry::RIGHT_LECTURE.to_string(),
            crate::auth::registry::RIGHT_PILOTAGE.to_string(),
            crate::auth::registry::RIGHT_EXECUTION.to_string(),
        ],
    };

    let raw_label = req
        .get("label")
        .and_then(|x| x.as_str())
        .unwrap_or("Poste local (UI)");
    let label: String = raw_label
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect::<String>()
        .trim()
        .to_string();
    let label = if label.is_empty() {
        "Poste local (UI)".to_string()
    } else {
        label
    };

    let (ui_port, server_keyid, server_pub, tls_fp) = {
        let st = lockv(&state.settings);
        let Some(srv) = st.auth.server.clone() else {
            return json!({
                "ok": false,
                "error": "identité du serveur indisponible"
            });
        };
        (
            st.ui_port,
            srv.keyid,
            srv.public_key,
            st.auth.tls_fp.clone(),
        )
    };

    let config_dir = if state.config_path.trim().is_empty() {
        current_config_dir()
    } else {
        Path::new(&state.config_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(current_config_dir)
    };

    let Some(hex) = crate::random_hex(1) else {
        return json!({
            "ok": false,
            "error": "entropie OS indisponible"
        });
    };
    let keyid = format!("mcc-local-{hex}");

    let cle = SigningKey::generate();
    let vk = cle.verifying_key();
    let public_key = crate::crypto::hex(&vk.to_bytes());
    let fingerprint = vk.fingerprint().full();
    let fingerprint_court = vk.fingerprint().short();

    let host = "127.0.0.1";
    let compte = format!("client-{host}:{ui_port}");
    let bloc_prive = cle.export();
    let mut store = SecretStore::File;
    if let Some(svc) = secret::service() {
        if secret::store_client_key(&svc, &compte, &bloc_prive).is_ok() {
            store = SecretStore::Keyring;
        }
    }
    let dir_clients = clients_dir(&config_dir);
    if store == SecretStore::File {
        let key_path = dir_clients.join(format!("{keyid}.key"));
        if let Err(e) = secret::write_secret_file(&key_path, &bloc_prive) {
            return json!({
                "ok": false,
                "error": format!("enregistrement de la clé privée impossible : {e}")
            });
        }
    }

    let scheme = if tls_fp.is_empty() { "http" } else { "https" };
    let url = format!("{scheme}://{host}:{ui_port}");
    let pin = json!({
        "url": url,
        "host": host,
        "port": ui_port,
        "server_keyid": server_keyid,
        "server_pub": server_pub,
        "tls_fp": tls_fp,
        "keyid": keyid,
        "public_key": public_key,
        "paired_at": iso_utc(now_ts()),
    });
    let pin_path = dir_clients.join(format!("{keyid}.pin.json"));
    let pin_text = serde_json::to_string_pretty(&pin).unwrap_or_default();
    if let Err(e) = secret::write_secret_file(&pin_path, &pin_text) {
        return json!({
            "ok": false,
            "error": format!("écriture de l'épinglage impossible : {e}")
        });
    }

    // Purger les anciens `.pin.json` / `.key` du même `(127.0.0.1, ui_port)`
    // et collecter leurs keyids pour les révoquer proprement dans le registre.
    let mut old_keyids: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir_clients) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if !fname.ends_with(".pin.json") || entry.path() == pin_path {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if !pin_matches_host_port(&v, host, ui_port) {
                continue;
            }
            let _ = std::fs::remove_file(entry.path());
            if let Some(old_kid) = v.get("keyid").and_then(|x| x.as_str()) {
                if old_kid != keyid && crate::auth::registry::valid_keyid(old_kid) {
                    old_keyids.push(old_kid.to_string());
                    let _ = std::fs::remove_file(dir_clients.join(format!("{old_kid}.key")));
                }
            }
        }
    }

    {
        let mut st = lockv(&state.settings);
        let rec = crate::auth::registry::ClientRecord::new(
            keyid.clone(),
            label.clone(),
            public_key.clone(),
            rights.clone(),
            host.to_string(),
        );
        if let Err(e) = st.auth.insert(rec) {
            return json!({ "ok": false, "error": e.motif() });
        }
        let now_s = iso_utc(now_ts());
        for old_kid in &old_keyids {
            if let Some(old) = st
                .auth
                .clients
                .iter_mut()
                .find(|c| c.keyid == *old_kid && c.is_active())
            {
                old.status = "revoked".to_string();
                old.revoked_at = Some(now_s.clone());
                old.rotated_to = Some(keyid.clone());
            }
        }
    }

    if let Err(e) = crate::manage::save_config_checked(state) {
        return json!({"ok": false, "error": format!("config non écrite : {e}")});
    }

    crate::manage::add_log(
        state,
        "info",
        &format!(
            "[auth] local_client_pair : poste local appairé ({keyid}, {fingerprint_court}) — droits {rights:?} — stockage : {}",
            store.as_str()
        ),
    );

    json!({
        "ok": true,
        "keyid": keyid,
        "label": label,
        "rights": rights,
        "fingerprint": fingerprint,
        "fingerprint_court": fingerprint_court,
        "url": url,
        "store": store.as_str(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "mcc-auth-net-{}-{}-{}",
            std::process::id(),
            now_ts(),
            tag
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reconnaissance_defi_www_authenticate_litemcp() {
        assert!(is_litemcp_auth_challenge(LITEMCP_WWW_AUTH));
        assert!(is_litemcp_auth_challenge(
            "signature realm=\"litemcp\", tag=\"litemcp-auth-v1\""
        ));
        assert!(!is_litemcp_auth_challenge("Bearer realm=\"litemcp\""));
        assert!(!is_litemcp_auth_challenge("Signature realm=\"autre\""));
        assert!(!is_litemcp_auth_challenge(""));
    }

    #[test]
    fn validation_empreinte_tls_sha256() {
        let ok = format!("sha256:{}", "a0".repeat(32));
        assert!(valid_tls_fp(&ok));
        assert!(!valid_tls_fp("sha256:1234"));
        assert!(!valid_tls_fp(&format!("sha256:{}", "A0".repeat(32))));
        assert!(!valid_tls_fp(&"a0".repeat(32)));
    }

    #[test]
    fn changement_identite_ou_certificat_refuse_sans_contournement() {
        let dir = tmp_dir("pin-change");
        let clients = clients_dir(&dir);
        std::fs::create_dir_all(&clients).unwrap();
        let pub1 = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let pub2 = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
        let fp1 = format!("sha256:{}", "11".repeat(32));
        let fp2 = format!("sha256:{}", "22".repeat(32));
        let pin = json!({
            "url": "https://192.0.2.50:5504",
            "host": "192.0.2.50",
            "port": 5504,
            "server_pub": pub1,
            "tls_fp": fp1,
            "keyid": "mcc-test-0000000000000001",
            "paired_at": "2026-11-20 12:00:00"
        });
        std::fs::write(
            clients.join("mcc-test-0000000000000001.pin.json"),
            serde_json::to_string(&pin).unwrap(),
        )
        .unwrap();

        // Même identité et même certificat : accepté.
        assert!(verify_no_identity_change(&dir, "192.0.2.50", 5504, pub1, &fp1).is_ok());
        // Clé publique Ed25519 changée : refus explicite.
        let err_pub = verify_no_identity_change(&dir, "192.0.2.50", 5504, pub2, &fp1).unwrap_err();
        assert!(err_pub.contains("CHANGÉ"), "{err_pub}");
        // Certificat TLS substitué : refus explicite.
        let err_tls = verify_no_identity_change(&dir, "192.0.2.50", 5504, pub1, &fp2).unwrap_err();
        assert!(err_tls.contains("CHANGÉ"), "{err_tls}");
        // Repli de TLS vers HTTP (tls_fp vide) : refus explicite.
        let err_downgrade =
            verify_no_identity_change(&dir, "192.0.2.50", 5504, pub1, "").unwrap_err();
        assert!(err_downgrade.contains("sans TLS"), "{err_downgrade}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "tls")]
    #[test]
    fn certificat_tls_persiste_recharge_et_refuse_tls12_ou_cert_substitue() {
        let dir = tmp_dir("tls-persist");
        let extra = vec!["127.0.0.1".to_string()];
        let first = load_or_create_server_tls(&dir, None, &extra).expect("création TLS");
        assert!(first.created);
        assert_eq!(first.store, SecretStore::File);
        assert!(valid_tls_fp(&first.fingerprint), "{}", first.fingerprint);
        assert!(tls_cert_path(&dir).exists());
        assert!(tls_key_path(&dir).exists());

        // Redémarrage : même certificat, même empreinte.
        let second = load_or_create_server_tls(&dir, None, &extra).expect("relecture TLS");
        assert!(!second.created);
        assert_eq!(first.fingerprint, second.fingerprint);
        assert_eq!(first.cert_der, second.cert_der);

        // Serveur TLS 1.3 éphémère sur socket locale : test poignée de main.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv_cfg = Arc::clone(&first.server_config);
        let th = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((s, _)) = listener.accept() {
                    let cfg = Arc::clone(&srv_cfg);
                    if let Ok(mut tls) =
                        accept_tls_stream(s, &cfg, Instant::now() + Duration::from_secs(5))
                    {
                        let mut buf = [0u8; 512];
                        let _ = tls.read(&mut buf);
                        let _ = tls.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                        );
                        let _ = tls.flush();
                        tls.conn.send_close_notify();
                        let _ = tls.conn.complete_io(&mut tls.sock);
                    }
                }
            }
        });

        // 1) Client TLS 1.3 avec la BONNE empreinte épinglée → 200 OK.
        let req = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
        let (bytes, obs_fp) = https_exchange_raw(
            "127.0.0.1",
            port,
            req,
            Duration::from_secs(5),
            Some(&first.fingerprint),
            65536,
        )
        .expect("TLS 1.3 épinglé doit réussir");
        assert_eq!(obs_fp, first.fingerprint);
        assert!(String::from_utf8_lossy(&bytes).starts_with("HTTP/1.1 200"));

        // 2) Client TLS 1.3 avec une AUTRE empreinte épinglée (certificat substitué) → refus.
        let faux_fp = format!("sha256:{}", "ff".repeat(32));
        let err_pin = https_exchange_raw(
            "127.0.0.1",
            port,
            req,
            Duration::from_secs(5),
            Some(&faux_fp),
            65536,
        )
        .unwrap_err();
        assert!(
            err_pin.contains("PinnedServer") || err_pin.contains("refus TLS"),
            "attendu refus PinnedServer, reçu : {err_pin}"
        );

        // 3) Client TLS 1.2 (ClientHello 0x0303 sans TLS 1.3 dans supported_versions) → refus.
        let mut tcp12 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        tcp12
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let hello_tls12: [u8; 52] = [
            0x16, 0x03, 0x01, 0x00, 0x2f, // Record Handshake (47 octets)
            0x01, 0x00, 0x00, 0x2b, // ClientHello (43 octets)
            0x03, 0x03, // Version TLS 1.2 (0x0303)
            // 32 octets de random
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
            0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c,
            0x1d, 0x1e, 0x1f, 0x20, 0x00, // Session ID len = 0
            0x00, 0x02, 0xc0, 0x2f, // Cipher Suites: TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256
            0x01, 0x00, // Compression methods: null
            0x00, 0x00, // Extensions len = 0 (donc TLS 1.2 max)
        ];
        tcp12.write_all(&hello_tls12).unwrap();
        let mut rep12 = Vec::new();
        let _ = tcp12.read_to_end(&mut rep12);
        // La réponse ne contient AUCUN HTTP (soit une alerte TLS 0x15, soit EOF).
        assert!(
            !String::from_utf8_lossy(&rep12).contains("HTTP/1.1"),
            "TLS 1.2 ne doit jamais négocier HTTP : {rep12:?}"
        );
        if !rep12.is_empty() {
            assert_eq!(
                rep12[0], 0x15,
                "alerte TLS (0x15) attendue sur ClientHello 1.2"
            );
        }

        let _ = th.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_nouvel_appairage_efface_les_anciens_de_la_meme_cible() {
        let base = std::env::temp_dir().join(format!("mcc-epinglages-{}", std::process::id()));
        let dir = clients_dir(&base);
        std::fs::create_dir_all(&dir).unwrap();
        let ecrire = |keyid: &str, port: u16| {
            assert!(crate::auth::registry::valid_keyid(keyid), "{keyid}");
            let pin = json!({"host": "127.0.0.1", "port": port, "keyid": keyid});
            std::fs::write(dir.join(format!("{keyid}.pin.json")), pin.to_string()).unwrap();
            std::fs::write(dir.join(format!("{keyid}.key")), "x").unwrap();
        };
        let (ancien, autre, neuf) = (
            "mcc-aaaa-1111111111111111",
            "mcc-bbbb-2222222222222222",
            "mcc-cccc-3333333333333333",
        );
        ecrire(ancien, 5001);
        ecrire(autre, 5002);
        ecrire(neuf, 5001);
        assert_eq!(
            retirer_anciens_epinglages(&base, "127.0.0.1", 5001, neuf),
            1
        );
        assert!(!dir.join(format!("{ancien}.pin.json")).exists());
        assert!(!dir.join(format!("{ancien}.key")).exists());
        for garde in [autre, neuf] {
            assert!(dir.join(format!("{garde}.pin.json")).exists());
            assert!(dir.join(format!("{garde}.key")).exists());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
