//! Réutilisation des connexions du pont : contre le vrai serveur HTTP/TLS du
//! moteur, puis contre de faux moteurs qui coupent au pire moment.

use super::*;
use crate::types::AppState;
use litemcp::auth::sign::SigningKey;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::sync::{Barrier, MutexGuard};
use std::time::{Duration, Instant};

const KEYID: &str = "mcc-pont-0000000000000001";

/// Les places `keep-alive` du serveur sont globales au process de test.
fn places_exclusives() -> MutexGuard<'static, ()> {
    static VERROU: Mutex<()> = Mutex::new(());
    let garde = lockv(&VERROU);
    attendre("places keep-alive rendues", || {
        lockv(crate::keep_alive_slots()).is_empty()
    });
    garde
}

fn attendre(quoi: &str, mut vrai: impl FnMut() -> bool) {
    let limite = Instant::now() + Duration::from_secs(10);
    while !vrai() {
        assert!(Instant::now() < limite, "délai dépassé : {quoi}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pont(port: u16, chemin: &str, tls_fp: &str, cle: SigningKey) -> Arc<Pont> {
    let identite = Identite {
        keyid: KEYID.to_string(),
        signer: Signer::new(cle).with_keyid(KEYID),
    };
    Arc::new(Pont {
        is_https: !tls_fp.is_empty(),
        host: "127.0.0.1".to_string(),
        port,
        authority: format!("127.0.0.1:{port}"),
        target_path: chemin.to_string(),
        pair_url: String::new(),
        acces: Mutex::new(Arc::new((identite, tls_fp.to_string()))),
        reserve: Reserve::default(),
    })
}

fn appel(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "t", "arguments": {} }
    })
}

fn relayer_json(pont: &Pont, v: &Value) -> Value {
    serde_json::from_str(&pont.traiter(v).expect("réponse attendue")).unwrap()
}

// ---------- vrai serveur ----------

struct Moteur {
    port: u16,
    ouvertes: Arc<AtomicUsize>,
    tls_fp: String,
    cle: Option<SigningKey>,
    dir: PathBuf,
}

impl Drop for Moteur {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn dossier_temporaire(nom: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mcc-pont-{nom}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `handle_conn` du moteur derrière un port éphémère, avec un client appairé et
/// un serveur stdio `srv` (le pont hybride répond à `ping` sans processus).
fn moteur(tls: bool) -> Moteur {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecoute.local_addr().unwrap().port();
    let cle = SigningKey::generate();
    let mut settings = crate::types::Settings {
        ui_port: port,
        ..Default::default()
    };
    settings
        .auth
        .insert(crate::auth::registry::ClientRecord::new(
            KEYID.to_string(),
            "pont".to_string(),
            crate::crypto::hex(&cle.verifying_key().to_bytes()),
            vec!["lecture".to_string()],
            "127.0.0.1".to_string(),
        ))
        .unwrap();
    let srv = crate::types::Server {
        id: "srv".to_string(),
        label: "srv".to_string(),
        transport: crate::types::Transport::Stdio {
            program: "x".to_string(),
            args: vec![],
            workdir: None,
            env: vec![],
        },
        origin: crate::types::Origin::Manual,
        enabled: true,
        auto_restart: false,
        favorite: false,
        state: crate::types::SState::Up,
        pid: None,
        bound_host: None,
        server_name: None,
        version: None,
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
    };
    let dir = dossier_temporaire("moteur");
    let state = Arc::new(AppState {
        servers: Mutex::new(vec![srv]),
        log: Mutex::new(VecDeque::new()),
        settings: Mutex::new(settings),
        children: Mutex::new(HashMap::new()),
        peers: Mutex::new(HashMap::new()),
        allowed_origins: Mutex::new(Vec::new()),
        allowed_hosts: Mutex::new(vec!["127.0.0.1".to_string()]),
        spawn_fails: Mutex::new(HashMap::new()),
        runtime: Mutex::new(crate::runtime::RuntimeLog::new()),
        spawning: Mutex::new(HashSet::new()),
        update_latest: Mutex::new(None),
        lan_ok: Mutex::new(None),
        // Le journal d'audit s'écrit à côté de la config : jamais dans le dépôt.
        config_path: dir.join("config.json").to_string_lossy().into_owned(),
    });
    #[cfg(feature = "tls")]
    let (tls_fp, tls_cfg) = if tls {
        let (fp, cfg) = certificat("moteur");
        (fp, Some(cfg))
    } else {
        (String::new(), None)
    };
    #[cfg(not(feature = "tls"))]
    let tls_fp = {
        assert!(!tls);
        String::new()
    };
    let ouvertes = Arc::new(AtomicUsize::new(0));
    let compteur = Arc::clone(&ouvertes);
    std::thread::spawn(move || {
        for s in ecoute.incoming().flatten() {
            compteur.fetch_add(1, Ordering::SeqCst);
            let garde = crate::admit_conn(s.peer_addr().ok().map(|a| a.ip())).unwrap();
            let state = Arc::clone(&state);
            #[cfg(feature = "tls")]
            let cfg = tls_cfg.clone();
            std::thread::spawn(move || {
                #[cfg(feature = "tls")]
                crate::handle_conn(s, state, garde, cfg);
                #[cfg(not(feature = "tls"))]
                crate::handle_conn(s, state, garde);
            });
        }
    });
    Moteur {
        port,
        ouvertes,
        tls_fp,
        cle: Some(cle),
        dir,
    }
}

#[cfg(feature = "tls")]
fn certificat(nom: &str) -> (String, Arc<rustls::ServerConfig>) {
    let dir = dossier_temporaire(nom);
    let tls = crate::auth::net::load_or_create_server_tls(&dir, None, &["127.0.0.1".to_string()])
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (tls.fingerprint.clone(), tls.server_config)
}

fn reutilise(tls: bool) {
    let _places = places_exclusives();
    let mut m = moteur(tls);
    let pont = pont(m.port, "/mcp/s/srv", &m.tls_fp, m.cle.take().unwrap());
    for id in 0..5u64 {
        let r = relayer_json(&pont, &json!({"jsonrpc":"2.0","id":id,"method":"ping"}));
        assert_eq!(r, json!({"jsonrpc":"2.0","id":id,"result":{}}));
    }
    // Notification : 202 sans corps, sur la même connexion.
    let notif = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    assert_eq!(pont.traiter(&notif), None);
    assert_eq!(m.ouvertes.load(Ordering::SeqCst), 1);
    assert_eq!(pont.reserve.au_repos(), 1);

    // Trop vieille : remplacée, sans erreur visible.
    pont.reserve.vieillir();
    let r = relayer_json(&pont, &json!({"jsonrpc":"2.0","id":9,"method":"ping"}));
    assert_eq!(r["id"], 9);
    assert_eq!(m.ouvertes.load(Ordering::SeqCst), 2);
}

#[test]
fn une_connexion_en_clair_sert_tous_les_messages() {
    reutilise(false);
}

#[cfg(feature = "tls")]
#[test]
fn une_connexion_tls_sert_tous_les_messages() {
    reutilise(true);
}

#[cfg(feature = "tls")]
#[test]
fn un_certificat_non_epingle_est_refuse_avant_tout_envoi() {
    let _places = places_exclusives();
    let mut m = moteur(true);
    let pont = pont(m.port, "/mcp/s/srv", &m.tls_fp, m.cle.take().unwrap());
    let ping = json!({"jsonrpc":"2.0","id":1,"method":"ping"});
    assert_eq!(relayer_json(&pont, &ping)["id"], 1);
    assert_eq!(pont.reserve.au_repos(), 1);

    // L'épinglage change : la connexion ouverte sous l'ancien ne sert plus, et
    // la nouvelle est refusée pendant la poignée de main.
    let autre = format!("sha256:{}", "ab".repeat(32));
    let identite = Identite {
        keyid: KEYID.to_string(),
        signer: Signer::new(SigningKey::generate()).with_keyid(KEYID),
    };
    *lockv(&pont.acces) = Arc::new((identite, autre));
    let r = relayer_json(&pont, &appel(2));
    assert_eq!(r["error"]["code"], -32603);
    assert!(r.to_string().contains("PinnedServer"), "{r}");
    assert_eq!(pont.reserve.au_repos(), 0);
}

fn brut(port: u16, requete: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // Bien au-dessous du délai d'inactivité du moteur (60 s), mais assez large pour
    // une machine chargée.
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(requete.as_bytes()).unwrap();
    let mut lu = String::new();
    s.read_to_string(&mut lu).expect("le moteur doit fermer");
    lu
}

#[test]
fn le_moteur_ne_garde_ouverte_qu_une_connexion_authentifiee() {
    let _places = places_exclusives();
    let mut m = moteur(false);
    let hote = format!("Host: 127.0.0.1:{}\r\nConnection: keep-alive\r\n", m.port);
    // Sans signature, fausse signature, et interface : fermées comme avant.
    for requete in [
        format!("POST /mcp/s/srv HTTP/1.1\r\n{hote}Content-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"),
        format!("POST /mcp/s/srv HTTP/1.1\r\n{hote}Content-Type: application/json\r\nSignature: x\r\nSignature-Input: x\r\nContent-Length: 2\r\n\r\n{{}}"),
        format!("GET /api/hello HTTP/1.1\r\n{hote}\r\n"),
    ] {
        let r = brut(m.port, &requete);
        assert!(r.contains("Connection: close\r\n"), "{r}");
    }
    // Signée mais sans le demander, ou suivie d'octets en trop : fermée aussi.
    let ident = Identite {
        keyid: KEYID.to_string(),
        signer: Signer::new(m.cle.take().unwrap()).with_keyid(KEYID),
    };
    let autorite = format!("127.0.0.1:{}", m.port);
    let ping = json!({"jsonrpc":"2.0","id":1,"method":"ping"});
    let signee = || construire_requete(&ident, &autorite, "/mcp/s/srv", &ping, "ping").unwrap();
    let sans = signee().replace("Connection: keep-alive\r\n", "");
    for requete in [sans, format!("{}GET /", signee())] {
        let r = brut(m.port, &requete);
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.contains("Connection: close\r\n"), "{r}");
    }
}

#[test]
fn les_connexions_gardees_sont_plafonnees() {
    use crate::{KeepAliveSlot, KEEP_ALIVE_MAX, KEEP_ALIVE_MAX_PER_ADDR, MAX_CONNS_PER_ADDR};
    let _places = places_exclusives();
    let ip = |n: u8| std::net::IpAddr::from([192, 0, 2, n]);
    let prendre =
        |n: u8| -> Vec<_> { std::iter::from_fn(|| KeepAliveSlot::acquire(ip(n))).collect() };
    let a = prendre(1);
    assert_eq!(a.len(), KEEP_ALIVE_MAX_PER_ADDR);
    assert!(a.len() < MAX_CONNS_PER_ADDR, "il reste des places à ouvrir");
    let b = prendre(2);
    assert_eq!(a.len() + b.len(), KEEP_ALIVE_MAX);
    assert!(KeepAliveSlot::acquire(ip(3)).is_none());
    drop(a);
    assert!(KeepAliveSlot::acquire(ip(3)).is_some());
}

#[test]
fn le_moteur_ferme_une_connexion_muette() {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(ecoute.local_addr().unwrap()).unwrap();
    let mut serveur = crate::ConnStream::Plain(ecoute.accept().unwrap().0);
    assert!(!serveur.wait_next_request(Duration::from_millis(50)));
    client.write_all(b"P").unwrap();
    assert!(serveur.wait_next_request(Duration::from_secs(5)));
}

// ---------- faux moteurs ----------

trait Fil: Read + Write + Send {}
impl<T: Read + Write + Send> Fil for T {}

#[derive(Clone, Copy, PartialEq)]
enum Suite {
    Garder,
    Fermer,
}

/// Faux moteur : `agir` reçoit chaque message lu **en entier** et répond
/// lui-même. Le compteur dit combien ont été « exécutés ».
struct Faux {
    port: u16,
    tls_fp: String,
    recus: Arc<AtomicUsize>,
    ouvertes: Arc<AtomicUsize>,
    fermees: Arc<AtomicUsize>,
}

fn lire_message(fil: &mut dyn Fil) -> Option<Value> {
    let mut data = Vec::new();
    let mut octet = [0u8; 1];
    while !data.ends_with(b"\r\n\r\n") {
        if fil.read(&mut octet).ok()? == 0 {
            return None;
        }
        data.push(octet[0]);
    }
    let tete = String::from_utf8(data).unwrap();
    assert!(tete.contains("Signature-Input: "), "{tete}");
    let n = tete
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))?
        .parse()
        .unwrap();
    let mut corps = vec![0u8; n];
    fil.read_exact(&mut corps).ok()?;
    serde_json::from_slice(&corps).ok()
}

fn faux(
    tls: bool,
    agir: impl Fn(&mut dyn Fil, usize, &Value) -> Suite + Send + Sync + 'static,
) -> Faux {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecoute.local_addr().unwrap().port();
    #[cfg(feature = "tls")]
    let cert = tls.then(|| certificat("faux"));
    #[cfg(not(feature = "tls"))]
    let cert: Option<(String, ())> = {
        assert!(!tls);
        None
    };
    let f = Faux {
        port,
        tls_fp: cert.as_ref().map(|c| c.0.clone()).unwrap_or_default(),
        recus: Arc::default(),
        ouvertes: Arc::default(),
        fermees: Arc::default(),
    };
    let (recus, ouvertes, fermees) = (
        Arc::clone(&f.recus),
        Arc::clone(&f.ouvertes),
        Arc::clone(&f.fermees),
    );
    let agir = Arc::new(agir);
    std::thread::spawn(move || {
        for s in ecoute.incoming().flatten() {
            ouvertes.fetch_add(1, Ordering::SeqCst);
            let (recus, fermees, agir) =
                (Arc::clone(&recus), Arc::clone(&fermees), Arc::clone(&agir));
            #[cfg(feature = "tls")]
            let cfg = cert.as_ref().map(|c| Arc::clone(&c.1));
            std::thread::spawn(move || {
                #[cfg(feature = "tls")]
                let mut fil: Box<dyn Fil> = match cfg {
                    Some(cfg) => Box::new(
                        crate::auth::net::accept_tls_stream(
                            s,
                            &cfg,
                            Instant::now() + Duration::from_secs(5),
                        )
                        .unwrap(),
                    ),
                    None => Box::new(s),
                };
                #[cfg(not(feature = "tls"))]
                let mut fil: Box<dyn Fil> = Box::new(s);
                while let Some(v) = lire_message(&mut *fil) {
                    let n = recus.fetch_add(1, Ordering::SeqCst);
                    if agir(&mut *fil, n, &v) == Suite::Fermer {
                        break;
                    }
                }
                drop(fil);
                fermees.fetch_add(1, Ordering::SeqCst);
            });
        }
    });
    f
}

fn repondre(fil: &mut dyn Fil, v: &Value, connexion: &str) {
    let corps = json!({"jsonrpc":"2.0","id":v["id"],"result":{"echo":v["id"]}}).to_string();
    let rep = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: {connexion}\r\n\r\n{corps}",
        corps.len()
    );
    fil.write_all(rep.as_bytes()).unwrap();
    fil.flush().unwrap();
}

const MODES: &[bool] = if cfg!(feature = "tls") {
    &[false, true]
} else {
    &[false]
};

#[test]
fn connexion_fermee_au_repos_est_rouverte() {
    for &tls in MODES {
        let f = faux(tls, |fil, _, v| {
            repondre(fil, v, "keep-alive");
            Suite::Fermer
        });
        let pont = pont(f.port, "/mcp", &f.tls_fp, SigningKey::generate());
        for id in 1..=3usize {
            let r = relayer_json(&pont, &appel(id as u64));
            assert_eq!(r["result"]["echo"], id, "tls={tls} : {r}");
            assert_eq!(pont.reserve.au_repos(), 1);
            attendre("fermeture", || f.fermees.load(Ordering::SeqCst) == id);
        }
        assert_eq!(f.recus.load(Ordering::SeqCst), 3);
        assert_eq!(f.ouvertes.load(Ordering::SeqCst), 3);
    }
}

#[test]
fn coupure_pendant_la_reponse_n_execute_pas_deux_fois() {
    // Octets de réponse envoyés avant la coupure : aucun, une partie de
    // l'en-tête, puis une partie du corps.
    for debut in [
        "",
        "HTTP/1.1 200 OK\r\nConte",
        "HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: keep-alive\r\n\r\n{\"jsonrpc\"",
    ] {
        for &tls in MODES {
            let f = faux(tls, move |fil, n, v| {
                if n == 1 {
                    fil.write_all(debut.as_bytes()).unwrap();
                    fil.flush().unwrap();
                    return Suite::Fermer;
                }
                repondre(fil, v, "keep-alive");
                Suite::Garder
            });
            let pont = pont(f.port, "/mcp", &f.tls_fp, SigningKey::generate());
            assert_eq!(relayer_json(&pont, &appel(1))["result"]["echo"], 1);
            // Deuxième appel : même connexion, reçu en entier, puis coupure.
            let r = relayer_json(&pont, &appel(2));
            assert_eq!(r["id"], 2);
            assert_eq!(r["error"]["code"], -32603, "tls={tls} {debut:?} : {r}");
            assert_eq!(f.recus.load(Ordering::SeqCst), 2, "aucun nouvel envoi");
            assert_eq!(f.ouvertes.load(Ordering::SeqCst), 1);
            assert_eq!(pont.reserve.au_repos(), 0);
            // Le suivant repart sur une connexion neuve.
            assert_eq!(relayer_json(&pont, &appel(3))["result"]["echo"], 3);
            assert_eq!(f.recus.load(Ordering::SeqCst), 3);
        }
    }
}

#[test]
fn un_moteur_qui_ferme_apres_chaque_reponse_marche_comme_avant() {
    let f = faux(false, |fil, _, v| {
        repondre(fil, v, "close");
        Suite::Fermer
    });
    let pont = pont(f.port, "/mcp", "", SigningKey::generate());
    for id in 1..=3 {
        assert_eq!(relayer_json(&pont, &appel(id))["result"]["echo"], id);
        assert_eq!(pont.reserve.au_repos(), 0);
    }
    assert_eq!(f.ouvertes.load(Ordering::SeqCst), 3);
}

#[derive(Clone, Default)]
struct Tampon(Arc<Mutex<Vec<u8>>>);

impl Write for Tampon {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        lockv(&self.0).extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn les_appels_simultanes_ne_se_bloquent_ni_ne_se_melangent() {
    for &tls in MODES {
        // Personne ne reçoit de réponse tant que tous les appels de la vague ne
        // sont pas arrivés : un pont séquentiel resterait bloqué ici.
        let vague = Barrier::new(PARALLELES_MAX);
        let f = faux(tls, move |fil, _, v| {
            vague.wait();
            std::thread::sleep(Duration::from_millis(
                5 * (8 - v["id"].as_u64().unwrap() % 8),
            ));
            repondre(fil, v, "keep-alive");
            Suite::Garder
        });
        let pont = pont(f.port, "/mcp", &f.tls_fp, SigningKey::generate());
        let total = 3 * PARALLELES_MAX as u64;
        for debut in (0..total).step_by(PARALLELES_MAX) {
            let entree: String = (debut..debut + PARALLELES_MAX as u64)
                .map(|id| format!("{}\n", appel(id)))
                .collect();
            let sortie = Tampon::default();
            relayer(&pont, &mut Cursor::new(entree), sortie.clone());
            let texte = String::from_utf8(lockv(&sortie.0).clone()).unwrap();
            let mut ids: Vec<u64> = texte
                .lines()
                .map(|l| {
                    let v: Value = serde_json::from_str(l).expect("une réponse par ligne");
                    assert_eq!(v["id"], v["result"]["echo"], "réponse d'un autre appel");
                    v["id"].as_u64().unwrap()
                })
                .collect();
            ids.sort_unstable();
            assert_eq!(ids, (debut..debut + 8).collect::<Vec<_>>());
        }
        assert_eq!(f.recus.load(Ordering::SeqCst) as u64, total);
        assert!((f.ouvertes.load(Ordering::SeqCst) as u64) < total);
    }
}

#[test]
fn initialize_et_les_notifications_gardent_leur_ordre() {
    let ordre: Arc<Mutex<Vec<String>>> = Arc::default();
    let vu = Arc::clone(&ordre);
    let f = faux(false, move |fil, _, v| {
        let m = v["method"].as_str().unwrap().to_string();
        if m == "initialize" {
            std::thread::sleep(Duration::from_millis(80));
        }
        lockv(&vu).push(m);
        if v.get("id").is_none() {
            fil.write_all(
                b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: keep-alive\r\n\r\n",
            )
            .unwrap();
        } else {
            repondre(fil, v, "keep-alive");
        }
        Suite::Garder
    });
    let pont = pont(f.port, "/mcp", "", SigningKey::generate());
    let entree = [
        r#"{"jsonrpc":"2.0","id":0,"method":"initialize"}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        "pas du json",
    ]
    .join("\n");
    let sortie = Tampon::default();
    relayer(&pont, &mut Cursor::new(entree), sortie.clone());
    assert_eq!(
        *lockv(&ordre),
        ["initialize", "notifications/initialized", "tools/list"]
    );
    let texte = String::from_utf8(lockv(&sortie.0).clone()).unwrap();
    assert_eq!(texte.lines().count(), 3, "notification muette : {texte}");
    assert!(texte.contains("-32700"));
}
