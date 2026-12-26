//! Sorties TLS **sans empreinte d'appairage** : confiance au premier contact.
//!
//! Hors loopback, un certificat n'est accepté que s'il est validé par les
//! racines du système (WebPKI), ou s'il est identique à celui mémorisé au
//! premier contact avec `hôte:port` (`<config_dir>/tls-pins.json`). La décision
//! tombe AVANT l'envoi de la requête : un certificat substitué ne reçoit aucun
//! en-tête.
//!
//! La mémoire vaut `"webpki"` (certificat public : il peut être renouvelé, mais
//! un auto-signé est ensuite refusé) ou `"sha256:<64 hex>"` (auto-signé).

#[cfg(feature = "tls")]
use std::path::Path;
use std::time::Duration;

#[cfg(feature = "tls")]
pub const PINS_FILE: &str = "tls-pins.json";

#[cfg(feature = "tls")]
const WEBPKI: &str = "webpki";

#[cfg(feature = "tls")]
mod imp {
    use super::*;
    use crate::types::lockv;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use serde_json::{Map, Value};
    use std::sync::{Arc, Mutex, OnceLock};

    #[derive(Debug)]
    struct TofuVerifier {
        /// Mémoire pour cet `hôte:port` avant la connexion.
        known: Option<String>,
        /// Ce qu'il faudra mémoriser une fois la poignée de main réussie.
        seen: Arc<Mutex<Option<String>>>,
        observed: Arc<Mutex<Option<String>>>,
    }

    fn system_roots() -> Option<Arc<rustls::client::WebPkiServerVerifier>> {
        static ROOTS: OnceLock<Option<Arc<rustls::client::WebPkiServerVerifier>>> = OnceLock::new();
        ROOTS
            .get_or_init(|| {
                let mut store = rustls::RootCertStore::empty();
                store.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
                rustls::client::WebPkiServerVerifier::builder_with_provider(
                    Arc::new(store),
                    Arc::new(rustls::crypto::ring::default_provider()),
                )
                .build()
                .ok()
            })
            .clone()
    }

    impl ServerCertVerifier for TofuVerifier {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            intermediates: &[CertificateDer<'_>],
            server_name: &ServerName<'_>,
            ocsp_response: &[u8],
            now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            let fp = litemcp::tls::CertificateFingerprint::of_der(end_entity.as_ref()).to_hex();
            *lockv(&self.observed) = Some(fp.clone());
            let public = system_roots().is_some_and(|v| {
                v.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
                    .is_ok()
            });
            let remember = if public {
                WEBPKI.to_string()
            } else {
                match self.known.as_deref() {
                    None => fp,
                    Some(pin) if pin == fp => fp,
                    Some(_) => {
                        return Err(rustls::Error::General(format!(
                            "certificat différent de celui mémorisé (si le changement est voulu, \
                             retirer cet hôte de {PINS_FILE})"
                        )))
                    }
                }
            };
            *lockv(&self.seen) = Some(remember);
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            Err(rustls::Error::PeerIncompatible(
                rustls::PeerIncompatible::Tls12NotOfferedOrEnabled,
            ))
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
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

    /// Sérialise les lectures/écritures du fichier entre threads de sonde.
    fn store_lock() -> &'static Mutex<()> {
        static LOCK: Mutex<()> = Mutex::new(());
        &LOCK
    }

    /// Fichier absent = mémoire vide ; illisible ou corrompu = erreur (fermé).
    fn read_pins(dir: &Path) -> Result<Map<String, Value>, String> {
        let path = dir.join(PINS_FILE);
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("{} illisible : {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
            Err(e) => Err(format!("{} illisible : {e}", path.display())),
        }
    }

    fn remember(dir: &Path, key: &str, before: Option<&str>, value: &str) -> Result<(), String> {
        let _guard = lockv(store_lock());
        let mut pins = read_pins(dir)?;
        let current = pins.get(key).and_then(Value::as_str);
        if current == Some(value) {
            return Ok(());
        }
        if current != before {
            return Err(format!(
                "{key} : certificat mémorisé entre-temps, requête abandonnée"
            ));
        }
        pins.insert(key.to_string(), Value::String(value.to_string()));
        let path = dir.join(PINS_FILE);
        let tmp = dir.join(format!("{PINS_FILE}.tmp"));
        let text = serde_json::to_string_pretty(&pins).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("{} non écrit : {e}", path.display()))
    }

    pub(super) fn exchange_in(
        dir: &Path,
        host: &str,
        port: u16,
        raw_request: &[u8],
        timeout: Duration,
        max_read: usize,
    ) -> Result<(Vec<u8>, String), String> {
        let key = format!("{}:{port}", host.trim().to_ascii_lowercase());
        let known = {
            let _guard = lockv(store_lock());
            read_pins(dir)?
                .get(&key)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let seen = Arc::new(Mutex::new(None));
        let observed = Arc::new(Mutex::new(None));
        let verifier = Arc::new(TofuVerifier {
            known: known.clone(),
            seen: Arc::clone(&seen),
            observed: Arc::clone(&observed),
        });
        crate::auth::net::https_exchange_with(
            host,
            port,
            raw_request,
            timeout,
            verifier,
            &observed,
            None,
            max_read,
            &|| match lockv(&seen).as_deref() {
                Some(value) => remember(dir, &key, known.as_deref(), value),
                None => Err(format!("{key} : certificat non vérifié")),
            },
        )
    }
}

/// Requête HTTPS vers un serveur **sans empreinte d'appairage**.
#[cfg(feature = "tls")]
pub fn https_exchange_unpinned(
    host: &str,
    port: u16,
    raw_request: &[u8],
    timeout: Duration,
    max_read: usize,
) -> Result<(Vec<u8>, String), String> {
    // En loopback il n'y a pas d'intercepteur réseau, et les serveurs locaux
    // régénèrent souvent leur certificat : rien n'est mémorisé.
    if crate::is_loopback_bind(host) {
        return crate::auth::net::https_exchange_raw(
            host,
            port,
            raw_request,
            timeout,
            None,
            max_read,
        );
    }
    let dir = crate::auth::net::current_config_dir();
    imp::exchange_in(&dir, host, port, raw_request, timeout, max_read)
}

#[cfg(not(feature = "tls"))]
pub fn https_exchange_unpinned(
    host: &str,
    port: u16,
    raw_request: &[u8],
    timeout: Duration,
    max_read: usize,
) -> Result<(Vec<u8>, String), String> {
    crate::auth::net::https_exchange_raw(host, port, raw_request, timeout, None, max_read)
}

#[cfg(all(test, feature = "tls"))]
mod tests {
    use super::*;
    use crate::auth::net::{accept_tls_stream, load_or_create_server_tls};
    use std::io::{Read, Write};
    use std::sync::{mpsc, Arc};
    use std::time::Instant;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mcc-tofu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Sert une seule connexion ; renvoie ce que le serveur a réellement reçu.
    fn serve_once(listener: &std::net::TcpListener, name: &str) -> mpsc::Receiver<Vec<u8>> {
        let dir = tmp(name);
        let tls = load_or_create_server_tls(&dir, None, &["127.0.0.1".to_string()]).unwrap();
        let listener = listener.try_clone().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let cfg = Arc::clone(&tls.server_config);
            let mut got = vec![0u8; 512];
            let mut n = 0;
            if let Ok(mut t) = accept_tls_stream(s, &cfg, Instant::now() + Duration::from_secs(5)) {
                n = t.read(&mut got).unwrap_or(0);
                let _ = t.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
                t.conn.send_close_notify();
                let _ = t.conn.complete_io(&mut t.sock);
            }
            got.truncate(n);
            let _ = tx.send(got);
            let _ = std::fs::remove_dir_all(&dir);
        });
        rx
    }

    #[test]
    fn premier_certificat_memorise_puis_substitution_refusee_sans_rien_envoyer() {
        let pins = tmp("pins");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let req = b"GET / HTTP/1.1\r\nAuthorization: Bearer secret\r\n\r\n";
        let call =
            || imp::exchange_in(&pins, "127.0.0.1", port, req, Duration::from_secs(5), 65536);

        let got = serve_once(&listener, "a");
        let (_, fp) = call().expect("premier contact accepté");
        assert!(!got.recv().unwrap().is_empty());
        let saved = std::fs::read_to_string(pins.join(PINS_FILE)).unwrap();
        assert!(saved.contains(&fp), "{saved}");

        // Autre certificat sur le même hôte:port : refus, aucun octet HTTP reçu.
        let got = serve_once(&listener, "b");
        let err = call().unwrap_err();
        assert!(err.contains("mémorisé"), "{err}");
        assert!(got.recv().unwrap().is_empty());

        // Mémoire corrompue : fermé.
        std::fs::write(pins.join(PINS_FILE), "{").unwrap();
        assert!(call().unwrap_err().contains("illisible"));
        let _ = std::fs::remove_dir_all(&pins);
    }
}
