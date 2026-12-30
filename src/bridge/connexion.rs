//! Connexions du pont vers le moteur, gardées ouvertes entre deux messages.
//!
//! Une connexion ne porte **qu'un échange à la fois** : elle sort de la réserve
//! pour un message et n'y revient qu'après une réponse complète et cadrée. Deux
//! messages simultanés utilisent donc deux connexions, et une réponse ne peut
//! pas être rendue au mauvais message.
//!
//! Un message n'est renvoyé que si l'écriture a échoué avant son dernier octet :
//! le moteur refuse un corps incomplet, il n'a donc rien pu exécuter. Dès que le
//! message est parti en entier, tout échec est rendu comme une erreur, sans
//! nouvel essai (`tools/call` n'est pas idempotent).

use crate::types::lockv;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Repos maximal d'une connexion gardée. Plus court que celui du moteur
/// (`KEEP_ALIVE_IDLE`, 60 s) : c'est toujours le pont qui renonce le premier.
const REPOS_MAX: Duration = Duration::from_secs(45);
/// Connexions au repos gardées ; les suivantes sont fermées après usage.
const LIBRES_MAX: usize = 4;
const LECTURE_MAX: usize = 64 * 1024 * 1024;
const DELAI_REPONSE: Duration = Duration::from_secs(60);
const DELAI_CLAIR: Duration = Duration::from_secs(5);

pub(super) struct Cible<'a> {
    pub(super) is_https: bool,
    /// Empreinte TLS épinglée (jamais vide quand `is_https`).
    pub(super) tls_fp: &'a str,
    pub(super) host: &'a str,
    pub(super) port: u16,
}

enum Flux {
    Clair(TcpStream),
    #[cfg(feature = "tls")]
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

struct Libre {
    flux: Flux,
    tls_fp: String,
    depuis: Instant,
    /// L'horloge monotone peut s'arrêter pendant une veille : la murale non.
    depuis_horloge: SystemTime,
}

enum Echec {
    /// Le message n'est pas parti en entier : il ne peut pas avoir été exécuté.
    NonEnvoye(String),
    Definitif(String),
}

impl Echec {
    fn message(self) -> String {
        match self {
            Echec::NonEnvoye(m) | Echec::Definitif(m) => m,
        }
    }
}

#[derive(Default)]
pub(super) struct Reserve {
    libres: Mutex<Vec<Libre>>,
}

impl Reserve {
    /// Envoie `requete` et rend les octets de la réponse HTTP (en-tête compris).
    pub(super) fn echanger(&self, cible: &Cible, requete: &[u8]) -> Result<Vec<u8>, String> {
        if let Some(flux) = self.prendre(cible) {
            let echeance = Instant::now() + DELAI_REPONSE;
            match self.executer(cible, flux, requete, echeance) {
                Err(Echec::NonEnvoye(_)) => {}
                fini => return fini.map_err(Echec::message),
            }
        }
        let (flux, echeance) = ouvrir(cible)?;
        self.executer(cible, flux, requete, echeance)
            .map_err(Echec::message)
    }

    fn executer(
        &self,
        cible: &Cible,
        mut flux: Flux,
        requete: &[u8],
        echeance: Instant,
    ) -> Result<Vec<u8>, Echec> {
        ecrire(&mut flux, requete)?;
        let (data, reutilisable) =
            lire_reponse(&mut flux, cible, echeance).map_err(Echec::Definitif)?;
        if reutilisable {
            let mut libres = lockv(&self.libres);
            if libres.len() < LIBRES_MAX {
                libres.push(Libre {
                    flux,
                    tls_fp: cible.tls_fp.to_string(),
                    depuis: Instant::now(),
                    depuis_horloge: SystemTime::now(),
                });
            }
        }
        Ok(data)
    }

    /// Connexion au repos encore utilisable. Les autres sont fermées : trop
    /// vieilles, ouvertes avec un autre épinglage, ou coupées par le moteur.
    fn prendre(&self, cible: &Cible) -> Option<Flux> {
        loop {
            let mut libre = lockv(&self.libres).pop()?;
            let repos = libre
                .depuis_horloge
                .elapsed()
                .map_or(REPOS_MAX, |mural| mural.max(libre.depuis.elapsed()));
            if repos < REPOS_MAX && libre.tls_fp == cible.tls_fp && libre.flux.vivant() {
                return Some(libre.flux);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn au_repos(&self) -> usize {
        lockv(&self.libres).len()
    }

    #[cfg(test)]
    pub(super) fn vieillir(&self) {
        for l in lockv(&self.libres).iter_mut() {
            l.depuis_horloge -= REPOS_MAX;
        }
    }
}

impl Flux {
    fn tcp(&self) -> &TcpStream {
        match self {
            Flux::Clair(s) => s,
            #[cfg(feature = "tls")]
            Flux::Tls(s) => &s.sock,
        }
    }

    /// Le moteur n'a ni fermé la connexion ni envoyé d'octet non demandé.
    fn vivant(&mut self) -> bool {
        if self.tcp().set_nonblocking(true).is_err() {
            return false;
        }
        let intact = match self {
            Flux::Clair(s) => {
                matches!(s.peek(&mut [0u8; 1]), Err(e) if e.kind() == ErrorKind::WouldBlock)
            }
            #[cfg(feature = "tls")]
            Flux::Tls(s) => loop {
                // Des enregistrements TLS sans données (tickets de session)
                // peuvent attendre : ils sont absorbés, pas pris pour une coupure.
                match s.conn.read_tls(&mut s.sock) {
                    Ok(0) => break false,
                    Ok(_) => match s.conn.process_new_packets() {
                        Ok(io) if io.plaintext_bytes_to_read() == 0 && !io.peer_has_closed() => {}
                        _ => break false,
                    },
                    Err(e) => break e.kind() == ErrorKind::WouldBlock,
                }
            },
        };
        intact && self.tcp().set_nonblocking(false).is_ok()
    }

    fn read(&mut self, tampon: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Flux::Clair(s) => s.read(tampon),
            #[cfg(feature = "tls")]
            Flux::Tls(s) => s.read(tampon),
        }
    }
}

/// Une erreur rendue ici signifie qu'au moins un octet du message n'a pas été
/// remis au système. Seul un délai dépassé reste ambigu (Windows ne dit pas ce
/// qui est parti) : il n'autorise pas de nouvel essai.
fn ecrire(flux: &mut Flux, requete: &[u8]) -> Result<(), Echec> {
    let resultat = match flux {
        Flux::Clair(s) => s.write_all(requete),
        #[cfg(feature = "tls")]
        Flux::Tls(s) => ecrire_tls(s, requete),
    };
    resultat.map_err(|e| {
        let message = format!("envoi impossible : {e}");
        match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Echec::Definitif(message),
            _ => Echec::NonEnvoye(message),
        }
    })
}

/// `StreamOwned::write` masque les erreurs du socket une fois les octets
/// chiffrés : on pousse donc les enregistrements soi-même, jusqu'au dernier.
#[cfg(feature = "tls")]
fn ecrire_tls(
    s: &mut rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    requete: &[u8],
) -> std::io::Result<()> {
    let mut reste = requete;
    while !reste.is_empty() {
        let n = s.conn.writer().write(reste)?;
        reste = &reste[n..];
        while s.conn.wants_write() {
            if s.conn.write_tls(&mut s.sock)? == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
        }
    }
    Ok(())
}

fn resoudre(cible: &Cible) -> Result<SocketAddr, String> {
    let (host, port) = (cible.host, cible.port);
    let nu = host.trim().trim_start_matches('[').trim_end_matches(']');
    (nu, port)
        .to_socket_addrs()
        .map_err(|e| format!("résolution {host}:{port} impossible : {e}"))?
        .next()
        .ok_or_else(|| format!("aucune adresse pour {host}:{port}"))
}

/// Ouvre une connexion ; rend aussi l'échéance de la réponse, poignée de main
/// TLS comprise.
fn ouvrir(cible: &Cible) -> Result<(Flux, Instant), String> {
    let addr = resoudre(cible)?;
    let delai = if cible.is_https {
        DELAI_REPONSE
    } else {
        DELAI_CLAIR
    };
    let tcp = TcpStream::connect_timeout(&addr, delai)
        .map_err(|e| format!("connexion {}:{} impossible : {e}", cible.host, cible.port))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_write_timeout(Some(delai));
    let echeance = Instant::now() + DELAI_REPONSE;
    if !cible.is_https {
        return Ok((Flux::Clair(tcp), echeance));
    }
    #[cfg(feature = "tls")]
    {
        let s = tls::poignee_de_main(cible, tcp, echeance)?;
        let _ = s.sock.set_write_timeout(Some(delai));
        Ok((Flux::Tls(Box::new(s)), echeance))
    }
    #[cfg(not(feature = "tls"))]
    Err("connexion TLS impossible : binaire compilé sans la feature `tls`".to_string())
}

struct Cadre {
    debut_corps: usize,
    longueur: Option<usize>,
    chunked: bool,
    persistante: bool,
}

fn cadre(data: &[u8]) -> Option<Cadre> {
    let fin = crate::find_sub(data, b"\r\n\r\n")?;
    let tete = String::from_utf8_lossy(&data[..fin]).to_ascii_lowercase();
    let valeurs = |nom: &str| -> Vec<String> {
        tete.lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .filter(|(n, _)| *n == nom)
            .map(|(_, v)| v.trim().to_string())
            .collect()
    };
    let longueurs = valeurs("content-length");
    let longueur = longueurs.first().and_then(|v| v.parse().ok());
    let chunked = valeurs("transfer-encoding")
        .iter()
        .any(|v| v.contains("chunked"));
    Some(Cadre {
        debut_corps: fin + 4,
        longueur: longueur.filter(|_| !chunked),
        chunked,
        // Seul un accord explicite compte : les moteurs plus anciens répondent
        // `Connection: close`.
        persistante: longueurs.len() == 1 && valeurs("connection") == ["keep-alive"],
    })
}

/// Lit une réponse. Le booléen dit si la connexion peut resservir : réponse
/// complète, longueur annoncée, accord du moteur, aucun octet en trop.
fn lire_reponse(
    flux: &mut Flux,
    cible: &Cible,
    echeance: Instant,
) -> Result<(Vec<u8>, bool), String> {
    let (host, port) = (cible.host, cible.port);
    let mut data = Vec::new();
    let mut tmp = [0u8; 16384];
    let mut vu: Option<Cadre> = None;
    loop {
        if vu.is_none() {
            vu = cadre(&data);
        }
        if let Some(c) = &vu {
            let corps = &data[c.debut_corps..];
            if let Some(attendu) = c.longueur {
                if corps.len() >= attendu {
                    let reutilisable = c.persistante && corps.len() == attendu;
                    data.truncate(c.debut_corps + attendu);
                    return Ok((data, reutilisable));
                }
            } else if c.chunked
                && (corps.starts_with(b"0\r\n") || crate::find_sub(corps, b"\r\n0\r\n").is_some())
            {
                return Ok((data, false));
            }
        }
        if data.len() > LECTURE_MAX {
            return Err(format!("{host}:{port} : réponse trop volumineuse"));
        }
        let reste = echeance.saturating_duration_since(Instant::now());
        if reste.is_zero() {
            return Err(format!("{host}:{port} : délai de réponse dépassé"));
        }
        let _ = flux.tcp().set_read_timeout(Some(reste));
        match flux.read(&mut tmp) {
            Ok(n) if n > 0 => data.extend_from_slice(&tmp[..n]),
            fin => {
                // Sans longueur annoncée, c'est la fermeture qui termine le corps
                // (`UnexpectedEof` : fermeture sans `close_notify` TLS).
                let ferme = match &fin {
                    Ok(_) => true,
                    Err(e) => e.kind() == ErrorKind::UnexpectedEof,
                };
                if ferme && vu.as_ref().is_some_and(|c| c.longueur.is_none()) {
                    return Ok((data, false));
                }
                return Err(match fin {
                    _ if !data.is_empty() => {
                        format!(
                            "{host}:{port} : réponse interrompue après {} octets",
                            data.len()
                        )
                    }
                    Err(e) => format!("lecture impossible : {e}"),
                    Ok(_) => format!("{host}:{port} a fermé sans répondre"),
                });
            }
        }
    }
}

#[cfg(feature = "tls")]
mod tls {
    use super::*;
    use litemcp::auth::PinnedServer;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use std::sync::Arc;

    /// Même règle que `auth::net` : l'empreinte épinglée décide seule, pendant
    /// la poignée de main, donc avant le premier octet HTTP.
    #[derive(Debug)]
    struct Epinglage(PinnedServer);

    impl ServerCertVerifier for Epinglage {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &ServerName<'_>,
            _ocsp_response: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            let fp = litemcp::tls::CertificateFingerprint::of_der(end_entity.as_ref()).to_hex();
            self.0.verify(&fp).map_err(|_| {
                rustls::Error::General(
                    "empreinte du certificat TLS différente de l'épinglage (PinnedServer)".into(),
                )
            })?;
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

    /// Garde le début de ce que le serveur envoie : un refus d'admission (503)
    /// arrive en HTTP clair, avant TLS, et doit rester lisible dans l'erreur.
    struct Ecoute<'a> {
        tcp: &'a mut TcpStream,
        recu: &'a mut Vec<u8>,
    }

    impl Read for Ecoute<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.tcp.read(buf)?;
            let place = 4096usize.saturating_sub(self.recu.len());
            self.recu.extend_from_slice(&buf[..n.min(place)]);
            Ok(n)
        }
    }

    impl Write for Ecoute<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.tcp.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.tcp.flush()
        }
    }

    fn refus_en_clair(cible: &Cible, recu: &[u8]) -> Option<String> {
        recu.starts_with(b"HTTP/1.1 ").then(|| {
            format!(
                "{}:{} : refus pré-TLS : {}",
                cible.host,
                cible.port,
                String::from_utf8_lossy(recu)
            )
        })
    }

    pub(super) fn poignee_de_main(
        cible: &Cible,
        mut tcp: TcpStream,
        echeance: Instant,
    ) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
        let (host, port) = (cible.host, cible.port);
        let fp = cible.tls_fp.trim();
        let epingle = PinnedServer::new(fp)
            .map_err(|_| format!("empreinte TLS épinglée mal formée : {fp}"))?;
        let mut cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| "configuration client TLS 1.3 impossible".to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Epinglage(epingle)))
        .with_no_client_auth();
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        // Une reprise de session sauterait la vérification du certificat.
        cfg.resumption = rustls::client::Resumption::disabled();
        let nu = host.trim().trim_start_matches('[').trim_end_matches(']');
        let nom = ServerName::try_from(nu.to_string())
            .map_err(|_| format!("nom d'hôte TLS invalide : {host}"))?;
        let mut conn = rustls::ClientConnection::new(Arc::new(cfg), nom)
            .map_err(|e| format!("session client TLS : {e}"))?;

        let mut recu = Vec::new();
        // Refus déjà arrivé : le lire avant d'émettre, sinon l'envoi sur une
        // connexion fermée provoque un RST sous Windows et l'efface.
        let _ = tcp.set_nonblocking(true);
        let mut tete = [0u8; 9];
        let deja = tcp.peek(&mut tete).unwrap_or(0);
        let _ = tcp.set_nonblocking(false);
        if tete[..deja].starts_with(b"HTTP/1.1 ") {
            let _ = tcp.set_read_timeout(Some(Duration::from_millis(200)));
            let _ = (&tcp).take(4096).read_to_end(&mut recu);
            return Err(refus_en_clair(cible, &recu).unwrap_or_default());
        }
        while conn.is_handshaking() {
            let reste = echeance.saturating_duration_since(Instant::now());
            if reste.is_zero() {
                return Err(format!(
                    "{host}:{port} : échéance poignée de main TLS dépassée"
                ));
            }
            let _ = tcp.set_read_timeout(Some(reste));
            let _ = tcp.set_write_timeout(Some(reste));
            if let Err(e) = conn.complete_io(&mut Ecoute {
                tcp: &mut tcp,
                recu: &mut recu,
            }) {
                return Err(refus_en_clair(cible, &recu)
                    .unwrap_or_else(|| format!("{host}:{port} : refus TLS 1.3 : {e}")));
            }
        }
        Ok(rustls::StreamOwned::new(conn, tcp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Seul cas de nouvel essai : l'écriture échoue sur la connexion gardée.
    #[test]
    fn ecriture_impossible_sur_connexion_gardee_repart_sur_une_neuve() {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        let usee = TcpStream::connect(("127.0.0.1", port)).unwrap();
        // Tenue ouverte côté moteur : le contrôle au repos ne voit rien.
        let (mut tenue, _) = ecoute.accept().unwrap();
        usee.shutdown(std::net::Shutdown::Write).unwrap();
        let reserve = Reserve::default();
        lockv(&reserve.libres).push(Libre {
            flux: Flux::Clair(usee),
            tls_fp: String::new(),
            depuis: Instant::now(),
            depuis_horloge: SystemTime::now(),
        });
        let moteur = std::thread::spawn(move || {
            let (mut s, _) = ecoute.accept().unwrap();
            let mut lu = [0u8; 4];
            s.read_exact(&mut lu).unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .unwrap();
            lu
        });
        let cible = Cible {
            is_https: false,
            tls_fp: "",
            host: "127.0.0.1",
            port,
        };
        let r = reserve.echanger(&cible, b"PING").unwrap();
        assert!(r.ends_with(b"\r\n\r\nok"));
        assert_eq!(&moteur.join().unwrap(), b"PING");
        assert_eq!(tenue.read(&mut [0u8; 4]).unwrap(), 0, "rien sur l'ancienne");
    }

    #[test]
    fn cadre_exige_longueur_unique_et_accord_explicite() {
        let c = |t: &str| cadre(format!("HTTP/1.1 200 OK\r\n{t}\r\n\r\n").as_bytes()).unwrap();
        assert!(c("Content-Length: 2\r\nConnection: Keep-Alive").persistante);
        assert!(!c("Content-Length: 2").persistante);
        assert!(!c("Content-Length: 2\r\nConnection: close").persistante);
        assert!(!c("Connection: keep-alive").persistante);
        assert!(!c("Content-Length: 2\r\nContent-Length: 3\r\nConnection: keep-alive").persistante);
        let ch = c("Transfer-Encoding: chunked\r\nContent-Length: 2");
        assert!(ch.chunked && ch.longueur.is_none());
        assert!(cadre(b"HTTP/1.1 200 OK\r\nContent-Le").is_none());
    }
}
