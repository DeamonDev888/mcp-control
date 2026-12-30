//! Rotation de clé demandée par le client (`docs/auth.md` §3.5).
//!
//! `POST /auth/rotate` remplace la clé d'un client appairé sans repasser par une
//! approbation : la requête est signée comme sur `/mcp`, donc la clé actuelle
//! prouve qui demande. Deux passages, même route et même corps :
//!
//! 1. signé par la clé **actuelle** : la nouvelle clé publique est notée en
//!    attente sur la ligne du client. Les deux clés répondent, avec les mêmes
//!    droits : ceux de cette ligne, lus à chaque requête ;
//! 2. première requête valide signée par la **nouvelle** clé (ici ou sur `/mcp`) :
//!    elle devient la clé du client, l'ancienne est révoquée.
//!
//! L'ancienne clé n'est donc coupée qu'une fois prouvé que le client détient et
//! utilise la nouvelle : une coupure entre deux étapes laisse toujours une clé
//! utilisable. Le corps ne porte aucun droit et un champ inconnu est refusé.

use serde_json::{json, Value};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::auth::registry::{decode_public_key, parse_iso_utc, valid_keyid, RegistryError};
use crate::auth::{net, secret, throttle};
use crate::types::{iso_utc, lockv, now_ts, AppState};
use crate::Reply;
use litemcp::auth::sign::{RequestToSign, Signer, SigningKey};
use litemcp::auth::AuthVerdict;

pub const ROUTE: &str = "/auth/rotate";
/// Valeur de `method` dans le corps et de l'en-tête `Mcp-Method` signé.
pub const METHOD: &str = "auth/rotate";
/// Une demande tient en quelques centaines d'octets.
const MAX_BODY: usize = 4096;
/// Une clé sans épinglage plus jeune que ce délai peut appartenir à un
/// appairage en cours : elle n'est pas effacée.
const ORPHAN_KEY_MIN_AGE: Duration = Duration::from_secs(600);

// ---------- côté serveur ----------

fn erreur(status: u16, motif: &str) -> Reply {
    Reply::json(status, json!({ "ok": false, "error": motif }))
}

/// `(new_keyid, public_key)` d'un corps strictement conforme : exactement les
/// champs attendus, sans quoi un client pourrait croire avoir obtenu des droits.
fn lire_demande(body: &[u8]) -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let racine = v.as_object()?;
    if racine.len() != 2 || racine.get("method")?.as_str()? != METHOD {
        return None;
    }
    let params = racine.get("params")?.as_object()?;
    if params.len() != 2 {
        return None;
    }
    let keyid = params.get("new_keyid")?.as_str()?;
    let public_key = params.get("public_key")?.as_str()?;
    if !valid_keyid(keyid) || decode_public_key(public_key).is_none() {
        return None;
    }
    Some((keyid.to_string(), public_key.to_string()))
}

/// Traite `/auth/rotate`. Même protection que `/mcp` : freinage des échecs,
/// signature obligatoire, journal d'audit. Aucun accès hérité ni session locale
/// n'ouvre cette route.
pub fn serve(
    state: &Arc<AppState>,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
    peer: Option<IpAddr>,
) -> Reply {
    if method != "POST" {
        return erreur(405, "method not allowed");
    }
    if body.len() > MAX_BODY {
        return erreur(413, "demande trop volumineuse");
    }
    let revendique = crate::audit::claimed_keyid(headers);
    match throttle::check(peer, revendique.as_deref()) {
        throttle::Verdict::Block(secondes) => {
            return erreur(
                429,
                "trop d'échecs d'authentification — réessayez plus tard",
            )
            .with_header("Retry-After", secondes.to_string());
        }
        throttle::Verdict::Delay(delai) => std::thread::sleep(delai),
        throttle::Verdict::Allow => {}
    }
    crate::audit::begin_mcp_request();
    let reply = traiter(state, method, path, headers, body);
    crate::audit::note_http(
        state,
        headers,
        method,
        reply.status,
        peer,
        revendique.as_deref(),
    );
    throttle::record(peer, revendique.as_deref(), reply.status == 401);
    reply
}

fn traiter(
    state: &Arc<AppState>,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Reply {
    let client = match crate::gateway::verify_signed(state, method, path, headers, body) {
        Ok(ctx) => ctx.client().to_string(),
        Err(motif) => {
            crate::auth::confirm::note_hybrid_decision(
                state,
                AuthVerdict::Unauthenticated,
                Some(motif),
                None,
                METHOD,
                None,
            );
            return non_autorise();
        }
    };
    crate::auth::confirm::note_hybrid_decision(
        state,
        AuthVerdict::Allowed,
        None,
        Some(&client),
        METHOD,
        None,
    );
    let Some((new_keyid, public_key)) = lire_demande(body) else {
        return erreur(400, "demande invalide");
    };
    let mut settings = lockv(&state.settings);
    let server_pub = settings
        .auth
        .server
        .as_ref()
        .map(|s| s.public_key.clone())
        .unwrap_or_default();
    let reponse = |statut: &str, droits: &[String]| {
        Reply::json(
            200,
            json!({
                "ok": true,
                "status": statut,
                "keyid": new_keyid,
                "rights": droits,
                "server_pub": server_pub,
            }),
        )
    };
    // Signé par la nouvelle clé : le vérificateur vient de l'activer.
    if client == new_keyid {
        return match settings.auth.find(&client) {
            Some(c) if c.public_key == public_key => reponse("active", &c.rights),
            _ => erreur(409, "clé publique différente de celle qui signe"),
        };
    }
    let precedente = settings
        .auth
        .find(&client)
        .and_then(|c| c.pending_rotation.clone());
    let droits = match settings
        .auth
        .propose_rotation(&client, &new_keyid, &public_key)
    {
        Ok(droits) => droits,
        Err(RegistryError::Inconnu | RegistryError::DejaRevoque) => return non_autorise(),
        Err(e) => return erreur(409, e.motif()),
    };
    let ok = reponse("pending", &droits);
    drop(settings);
    if let Err(e) = crate::manage::save_config_checked(state) {
        // Le client ne doit pas adopter une clé qu'un redémarrage oublierait.
        if let Some(c) = lockv(&state.settings).auth.find_mut(&client) {
            c.pending_rotation = precedente;
        }
        crate::manage::add_log(
            state,
            "error",
            &format!("[auth] rotation de {client} non enregistrée : {e}"),
        );
        return erreur(503, "rotation non enregistrée");
    }
    crate::manage::add_log(
        state,
        "info",
        &format!("[auth] rotation demandée par {client} : {new_keyid} en attente de confirmation"),
    );
    ok
}

/// Refus de corps constant, comme sur `/mcp`.
fn non_autorise() -> Reply {
    erreur(401, "unauthorized").with_header(
        "WWW-Authenticate",
        litemcp::auth::WWW_AUTHENTICATE.to_string(),
    )
}

/// Appelé après chaque signature valide : si `keyid` est la nouvelle clé d'une
/// rotation en attente, elle remplace l'ancienne, révoquée sur-le-champ.
pub fn confirm_if_pending(state: &Arc<AppState>, keyid: &str) {
    let ancien = match lockv(&state.settings).auth.confirm_rotation(keyid) {
        Some(ancien) => ancien,
        None => return,
    };
    crate::auth::confirm::purge_client(&ancien);
    // Écriture ratée : sur disque la rotation reste en attente, et la nouvelle
    // clé la confirmera de nouveau après un redémarrage.
    if let Err(e) = crate::manage::save_config_checked(state) {
        crate::manage::add_log(
            state,
            "error",
            &format!("[auth] rotation {ancien} → {keyid} non enregistrée : {e}"),
        );
    }
    crate::manage::add_log(
        state,
        "info",
        &format!("[auth] rotation {ancien} → {keyid} confirmée, ancienne clé révoquée"),
    );
}

// ---------- côté client ----------

/// Corps et en-têtes signés d'une demande.
fn demande_signee(
    signer: &Signer,
    authority: &str,
    new_keyid: &str,
    public_key: &str,
) -> (Vec<(String, String)>, String) {
    let corps = json!({
        "method": METHOD,
        "params": { "new_keyid": new_keyid, "public_key": public_key },
    })
    .to_string();
    let base = [("Content-Type", "application/json"), ("Mcp-Method", METHOD)];
    let signes = signer.headers(&RequestToSign::new(
        "POST",
        ROUTE,
        authority,
        &base,
        corps.as_bytes(),
    ));
    let mut entetes = vec![("Mcp-Method".to_string(), METHOD.to_string())];
    entetes.extend(signes.iter().map(|(n, v)| (n.to_string(), v.to_string())));
    (entetes, corps)
}

/// Envoie une demande `(en-têtes, corps)` et rend `(statut HTTP, réponse JSON)`.
pub(super) type Envoi<'a> =
    dyn FnMut(&[(String, String)], &str) -> Result<(u16, Value), String> + 'a;

/// Ce que `auth rotate` a obtenu.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Bilan {
    pub keyid: String,
    pub ancien: String,
    pub droits: Vec<String>,
    /// `false` : la nouvelle clé est en place, le serveur ne l'a pas encore vue
    /// servir ; sa première requête terminera la rotation.
    pub confirmee: bool,
    pub epinglages_retires: usize,
}

/// Déroule la rotation côté client. `envoyer(en-têtes, corps)` fait la requête.
///
/// Ordre voulu : la nouvelle clé n'est écrite qu'une fois acceptée en attente,
/// l'épinglage (une seule écriture atomique) bascule ensuite dessus, et rien de
/// l'ancienne clé n'est effacé avant la confirmation du serveur.
pub(super) fn tourner(
    dir: &Path,
    svc: Option<&str>,
    host: &str,
    port: u16,
    authority: &str,
    envoyer: &mut Envoi<'_>,
) -> Result<Bilan, String> {
    let identite = net::outbound_identity_with(dir, svc, host, port)?
        .ok_or_else(|| format!("ce poste n'est pas appairé avec {host}:{port}"))?;
    let mut pin = net::find_existing_pin(dir, host, port)
        .filter(|p| p["keyid"].as_str() == Some(identite.keyid.as_str()))
        .ok_or("épinglage modifié pendant la rotation — relance la commande")?;
    let ancien = identite.keyid.clone();
    let suffixe = crate::random_hex(1).ok_or("entropie OS indisponible")?;
    let prefixe = ancien.rsplit_once('-').map_or("mcc-cli", |(p, _)| p);
    let keyid = format!("{prefixe}-{suffixe}");
    let cle = SigningKey::generate();
    let publique = crate::crypto::hex(&cle.verifying_key().to_bytes());
    let bloc = cle.export();

    // 1. Demande signée par la clé actuelle : rien n'a encore changé ici.
    let (entetes, corps) = demande_signee(&identite.signer, authority, &keyid, &publique);
    let (statut, rep) = envoyer(&entetes, &corps)?;
    if statut != 200 || rep["status"].as_str() != Some("pending") {
        return Err(match statut {
            401 => "la clé actuelle est refusée par le serveur — ré-appaire ce poste (auth pair)"
                .to_string(),
            404 => "ce serveur ne propose pas la rotation de clé".to_string(),
            _ => format!(
                "{} (HTTP {statut})",
                rep["error"].as_str().unwrap_or("rotation refusée")
            ),
        });
    }
    if !identite.server_pub.is_empty()
        && rep["server_pub"].as_str() != Some(identite.server_pub.as_str())
    {
        return Err("l'identité du serveur a changé depuis l'appairage".to_string());
    }

    // 2. Nouvelle clé d'abord, épinglage ensuite : c'est lui qui la désigne.
    let clients = net::clients_dir(dir);
    let chemin_cle = clients.join(format!("{keyid}.key"));
    let chemin_pin = clients.join(format!("{keyid}.pin.json"));
    secret::write_secret_file(&chemin_cle, &bloc)?;
    let apres_ancien = pin["paired_at"]
        .as_str()
        .and_then(parse_iso_utc)
        .map_or(0, |t| t + 1);
    pin["keyid"] = json!(keyid);
    pin["public_key"] = json!(publique);
    // Le plus récent l'emporte : strictement après l'ancien, même si l'horloge recule.
    pin["paired_at"] = json!(iso_utc(now_ts().max(apres_ancien)));
    if let Err(e) = secret::write_secret_file(
        &chemin_pin,
        &serde_json::to_string_pretty(&pin).unwrap_or_default(),
    ) {
        let _ = std::fs::remove_file(&chemin_cle);
        return Err(e);
    }

    // 3. Première requête de la nouvelle clé : le serveur révoque l'ancienne.
    let signer = Signer::new(cle).with_keyid(keyid.clone());
    let mut droits = droits_de(&rep);
    let mut confirmee = false;
    let mut reponse_perdue = false;
    for essai in 0..3 {
        if essai > 0 {
            std::thread::sleep(Duration::from_millis(500));
        }
        let (entetes, corps) = demande_signee(&signer, authority, &keyid, &publique);
        match envoyer(&entetes, &corps) {
            Ok((200, rep)) if rep["status"].as_str() == Some("active") => {
                droits = droits_de(&rep);
                confirmee = true;
                break;
            }
            // Refus net alors qu'aucune réponse n'a été perdue : l'ancienne clé
            // est intacte, on y revient.
            Ok((401, _)) if !reponse_perdue => {
                let _ = std::fs::remove_file(&chemin_pin);
                let _ = std::fs::remove_file(&chemin_cle);
                return Err("nouvelle clé refusée par le serveur".to_string());
            }
            _ => reponse_perdue = true,
        }
    }
    let mut epinglages_retires = 0;
    if confirmee {
        if let Some(svc) = svc.filter(|_| identite.uses_keyring) {
            let hote = pin["host"].as_str().unwrap_or(host);
            net::ranger_cle_au_trousseau(svc, hote, host, port, &bloc, &chemin_cle);
        }
        epinglages_retires = net::retirer_anciens_epinglages(dir, host, port, &keyid);
        retirer_cles_orphelines(dir, ORPHAN_KEY_MIN_AGE);
    }
    Ok(Bilan {
        keyid,
        ancien,
        droits,
        confirmee,
        epinglages_retires,
    })
}

fn droits_de(rep: &Value) -> Vec<String> {
    rep["rights"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// Efface les `<keyid>.key` que plus aucun épinglage ne désigne (rotation
/// interrompue entre les deux écritures).
fn retirer_cles_orphelines(dir: &Path, age_min: Duration) {
    let clients = net::clients_dir(dir);
    let Ok(entries) = std::fs::read_dir(&clients) else {
        return;
    };
    for entry in entries.flatten() {
        let nom = entry.file_name().to_string_lossy().to_string();
        let Some(keyid) = nom.strip_suffix(".key").filter(|k| valid_keyid(k)) else {
            continue;
        };
        let ancienne = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= age_min);
        if ancienne && !clients.join(format!("{keyid}.pin.json")).exists() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{ClientRecord, ServerIdentity, SERVER_KEYID};
    use std::path::PathBuf;

    const AUTORITE: &str = "127.0.0.1:5090";
    const COMPTE: &str = "client-127.0.0.1:5090";
    const ANCIEN: &str = "mcc-poste-00000000000000a1";

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mcc-rotate-{}-{nom}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Moteur dont `config.json` est réel, et poste client déjà appairé.
    struct Banc {
        state: Arc<AppState>,
        client: PathBuf,
        serveur: PathBuf,
        svc: Option<String>,
    }

    impl Banc {
        fn neuf(nom: &str, droits: &[&str]) -> Banc {
            Banc::avec(nom, droits, false)
        }

        /// `trousseau` : clé rangée au trousseau (en mémoire), sinon en fichier.
        fn avec(nom: &str, droits: &[&str], trousseau: bool) -> Banc {
            let nom = format!("{nom}-{trousseau}");
            let svc = trousseau.then(|| format!("mem:{nom}"));
            crate::gateway::init_boot_ts();
            let serveur = dossier(&format!("{nom}-srv"));
            let client = dossier(&format!("{nom}-cli"));
            let cle = SigningKey::generate();
            let publique = crate::crypto::hex(&cle.verifying_key().to_bytes());
            let srv_pub = crate::crypto::hex(&SigningKey::generate().verifying_key().to_bytes());
            let mut state = crate::auth::tests::test_state();
            Arc::get_mut(&mut state).unwrap().config_path =
                serveur.join("config.json").to_string_lossy().to_string();
            {
                let mut s = lockv(&state.settings);
                s.auth.server = Some(ServerIdentity {
                    keyid: SERVER_KEYID.into(),
                    public_key: srv_pub.clone(),
                    created_at: "2026-11-15 12:00:00".into(),
                });
                s.auth
                    .insert(ClientRecord::new(
                        ANCIEN.into(),
                        "poste".into(),
                        publique.clone(),
                        droits.iter().map(|d| d.to_string()).collect(),
                        "127.0.0.1".into(),
                    ))
                    .unwrap();
            }
            let clients = net::clients_dir(&client);
            std::fs::create_dir_all(&clients).unwrap();
            match &svc {
                Some(s) => secret::store_client_key(s, COMPTE, &cle.export()).unwrap(),
                None => {
                    std::fs::write(clients.join(format!("{ANCIEN}.key")), cle.export()).unwrap()
                }
            }
            crate::manage::save_config_checked(&state).unwrap();
            let pin = json!({
                "url": format!("http://{AUTORITE}"), "host": "127.0.0.1", "port": 5090,
                "server_pub": srv_pub, "tls_fp": "", "keyid": ANCIEN,
                "public_key": publique, "paired_at": iso_utc(now_ts()),
            });
            std::fs::write(clients.join(format!("{ANCIEN}.pin.json")), pin.to_string()).unwrap();
            Banc {
                state,
                client,
                serveur,
                svc,
            }
        }

        fn poster(&self, entetes: &[(String, String)], corps: &str) -> (u16, Value) {
            let mut h = vec![
                ("host".to_string(), AUTORITE.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ];
            h.extend(
                entetes
                    .iter()
                    .map(|(n, v)| (n.to_ascii_lowercase(), v.clone())),
            );
            let r = traiter(&self.state, "POST", ROUTE, &h, corps.as_bytes());
            (r.status, serde_json::from_slice(&r.body).unwrap())
        }

        fn tourner(&self, envoyer: &mut Envoi<'_>) -> Result<Bilan, String> {
            super::tourner(
                &self.client,
                self.svc.as_deref(),
                "127.0.0.1",
                5090,
                AUTORITE,
                envoyer,
            )
        }

        /// Identité que le pont chargerait maintenant.
        fn identite(&self) -> net::OutboundIdentity {
            net::outbound_identity_with(&self.client, self.svc.as_deref(), "127.0.0.1", 5090)
                .unwrap()
                .unwrap()
        }

        /// Statut d'une requête signée ordinaire, par le vérificateur de `/mcp`.
        fn accepte(&self, id: &net::OutboundIdentity) -> bool {
            let corps = r#"{"method":"ping"}"#;
            let base = [("Content-Type", "application/json"), ("Mcp-Method", "ping")];
            let mut h = vec![
                ("host".to_string(), AUTORITE.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
                ("mcp-method".to_string(), "ping".to_string()),
            ];
            h.extend(
                id.sign_headers("POST", "/mcp", AUTORITE, &base, corps.as_bytes())
                    .into_iter()
                    .map(|(n, v)| (n.to_ascii_lowercase(), v)),
            );
            crate::gateway::verify_signed(&self.state, "POST", "/mcp", &h, corps.as_bytes()).is_ok()
        }

        /// Relit le registre depuis le disque, comme après un redémarrage.
        fn redemarrer(&self) {
            let (_, relus) = crate::manage::load_config(&self.state.config_path);
            lockv(&self.state.settings).auth = relus.auth;
        }

        fn fichiers(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(net::clients_dir(&self.client))
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            v.sort();
            v
        }
    }

    impl Drop for Banc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.client);
            let _ = std::fs::remove_dir_all(&self.serveur);
        }
    }

    #[test]
    fn rotation_complete_garde_les_droits_et_coupe_l_ancienne_cle() {
        let b = Banc::neuf("complete", &["lecture", "pilotage"]);
        let expire = iso_utc(now_ts() + 3600);
        lockv(&b.state.settings).auth.clients[0].expires_at = Some(expire.clone());
        // Épinglage périmé de la même cible, laissé par un appairage antérieur.
        let vieux = net::clients_dir(&b.client).join("mcc-vieux-00000000000000b2.pin.json");
        std::fs::write(
            &vieux,
            json!({"host": "localhost", "port": 5090, "keyid": "mcc-vieux-00000000000000b2",
                   "paired_at": "2020-01-01 00:00:00"})
            .to_string(),
        )
        .unwrap();
        let ancienne = b.identite();

        let bilan = b.tourner(&mut |h, c| Ok(b.poster(h, c))).unwrap();
        assert!(bilan.confirmee);
        assert_eq!(bilan.ancien, ANCIEN);
        assert_eq!(bilan.droits, ["lecture", "pilotage"]);
        assert_eq!(bilan.epinglages_retires, 2);
        assert!(bilan.keyid.starts_with("mcc-poste-"));
        assert_eq!(
            b.fichiers(),
            [
                format!("{}.key", bilan.keyid),
                format!("{}.pin.json", bilan.keyid)
            ]
        );
        assert!(!b.accepte(&ancienne), "l'ancienne clé doit être refusée");
        assert!(b.accepte(&b.identite()));
        b.redemarrer();
        assert!(!b.accepte(&ancienne) && b.accepte(&b.identite()));
        let s = lockv(&b.state.settings);
        let neuf = s.auth.find(&bilan.keyid).unwrap();
        assert_eq!(neuf.rights, ["lecture", "pilotage"]);
        assert_eq!(neuf.expires_at.as_deref(), Some(expire.as_str()));
        assert_eq!(
            s.auth.find(ANCIEN).unwrap().rotated_to.as_deref(),
            Some(bilan.keyid.as_str())
        );
    }

    /// Coupure à chaque étape réseau : la demande ou la réponse se perd, puis le
    /// moteur redémarre. La clé que le poste chargerait reste acceptée.
    #[test]
    fn une_interruption_laisse_toujours_une_cle_utilisable() {
        for cas in 0..8 {
            let (etape, traitee, trousseau) = (cas & 1, cas & 2 != 0, cas & 4 != 0);
            let b = Banc::avec(
                &format!("coupure-{etape}-{traitee}"),
                &["lecture"],
                trousseau,
            );
            let mut n = 0;
            let res = b.tourner(&mut |h, c| {
                let coupe = n >= etape;
                n += 1;
                if !coupe || (traitee && n == etape + 1) {
                    let r = b.poster(h, c);
                    if !coupe {
                        return Ok(r);
                    }
                }
                Err("connexion coupée".to_string())
            });
            assert_eq!(res.is_ok(), etape == 1, "{etape} {traitee} : {res:?}");
            assert!(!res.is_ok_and(|r| r.confirmee));
            b.redemarrer();
            assert!(b.accepte(&b.identite()), "étape {etape}, traitée {traitee}");
            // Relancer la commande suffit à terminer et à faire le ménage.
            let fin = b.tourner(&mut |h, c| Ok(b.poster(h, c))).unwrap();
            assert!(fin.confirmee);
            let attendus = if trousseau { 1 } else { 2 };
            assert_eq!(b.fichiers().len(), attendus, "{:?}", b.fichiers());
            assert_eq!(b.identite().keyid, fin.keyid);
            assert!(b.accepte(&b.identite()));
        }
    }

    /// Clé au trousseau : elle y remplace l'ancienne, sans copie fichier.
    #[test]
    fn rotation_au_trousseau_ne_laisse_aucun_fichier_de_cle() {
        let b = Banc::avec("trousseau", &["lecture"], true);
        let ancienne = b.identite();
        assert!(ancienne.uses_keyring);
        let bilan = b.tourner(&mut |h, c| Ok(b.poster(h, c))).unwrap();
        assert_eq!(b.fichiers(), [format!("{}.pin.json", bilan.keyid)]);
        let neuve = b.identite();
        assert!(neuve.uses_keyring && neuve.keyid == bilan.keyid);
        assert!(b.accepte(&neuve) && !b.accepte(&ancienne));
    }

    #[test]
    fn nouvelle_cle_refusee_l_ancienne_revient() {
        let b = Banc::neuf("retour", &["lecture"]);
        let mut n = 0;
        let res = b.tourner(&mut |h, c| {
            n += 1;
            Ok(if n == 1 {
                b.poster(h, c)
            } else {
                (401, Value::Null)
            })
        });
        assert!(res.is_err());
        assert_eq!(b.identite().keyid, ANCIEN);
        assert!(b.accepte(&b.identite()));
        assert_eq!(b.fichiers().len(), 2);
    }

    #[test]
    fn serveur_d_une_autre_identite_refuse_avant_toute_ecriture() {
        let b = Banc::neuf("identite", &["lecture"]);
        let res = b.tourner(&mut |h, c| {
            let (s, mut v) = b.poster(h, c);
            v["server_pub"] = json!("00");
            Ok((s, v))
        });
        assert!(res.unwrap_err().contains("identité du serveur"));
        assert_eq!(b.identite().keyid, ANCIEN);
        assert!(b.accepte(&b.identite()));
    }

    /// Droits et révocation restent ceux de la ligne du client pendant l'attente.
    #[test]
    fn la_cle_en_attente_suit_les_droits_et_la_revocation_de_l_ancienne() {
        for revoque in [false, true] {
            let b = Banc::neuf(&format!("suivi-{revoque}"), &["lecture", "execution"]);
            let _ = b.tourner(&mut {
                let mut n = 0;
                let b = &b;
                move |h: &[(String, String)], c: &str| {
                    n += 1;
                    if n == 1 {
                        Ok(b.poster(h, c))
                    } else {
                        Err("coupé".into())
                    }
                }
            });
            let neuve = b.identite();
            assert_ne!(neuve.keyid, ANCIEN);
            if revoque {
                lockv(&b.state.settings).auth.revoke(ANCIEN).unwrap();
                assert!(!b.accepte(&neuve), "révoquer doit couper les deux clés");
            } else {
                lockv(&b.state.settings)
                    .auth
                    .set_rights(ANCIEN, vec!["lecture".into()])
                    .unwrap();
                assert!(b.accepte(&neuve));
                let s = lockv(&b.state.settings);
                assert_eq!(s.auth.find(&neuve.keyid).unwrap().rights, ["lecture"]);
            }
        }
    }

    #[test]
    fn demandes_refusees() {
        let b = Banc::neuf("refus", &["lecture"]);
        let actuelle = b.identite();
        let neuf = "mcc-poste-00000000000000c3";
        let publique = crate::crypto::hex(&SigningKey::generate().verifying_key().to_bytes());
        // Sans signature.
        let (_, corps) = demande_signee(&actuelle.signer, AUTORITE, neuf, &publique);
        assert_eq!(b.poster(&[], &corps).0, 401);
        // Signature d'une autre requête, corps substitué.
        let (h, _) = demande_signee(&actuelle.signer, AUTORITE, neuf, &publique);
        let autre = corps.replace("c3", "c4");
        assert_eq!(b.poster(&h, &autre).0, 401);
        // Signée par une clé inconnue qui revendique le client.
        let intrus = Signer::new(SigningKey::generate()).with_keyid(ANCIEN);
        let (h, c) = demande_signee(&intrus, AUTORITE, neuf, &publique);
        assert_eq!(b.poster(&h, &c).0, 401);
        // Droits glissés dans la demande : refus, pas d'oubli silencieux.
        let signer_corps = |v: Value| {
            let c = v.to_string();
            let base = [("Content-Type", "application/json"), ("Mcp-Method", METHOD)];
            let mut h = vec![("mcp-method".to_string(), METHOD.to_string())];
            h.extend(actuelle.sign_headers("POST", ROUTE, AUTORITE, &base, c.as_bytes()));
            b.poster(&h, &c).0
        };
        let params = json!({"new_keyid": neuf, "public_key": publique});
        let mut avec_droits = params.clone();
        avec_droits["rights"] = json!(["execution"]);
        assert_eq!(
            signer_corps(json!({"method": METHOD, "params": avec_droits})),
            400
        );
        assert_eq!(
            signer_corps(json!({"method": METHOD, "params": params, "rights": ["admin"]})),
            400
        );
        // Clé ou keyid déjà connus du registre.
        let connue = lockv(&b.state.settings).auth.clients[0].public_key.clone();
        assert_eq!(
            signer_corps(
                json!({"method": METHOD, "params": {"new_keyid": neuf, "public_key": connue}})
            ),
            409
        );
        assert!(lockv(&b.state.settings).auth.clients[0]
            .pending_rotation
            .is_none());
        assert!(b.accepte(&actuelle));
    }

    /// Un appairage concurrent ne peut pas s'approprier le keyid réservé.
    #[test]
    fn keyid_en_attente_reserve() {
        let b = Banc::neuf("reserve", &["lecture"]);
        let publique = |_| crate::crypto::hex(&SigningKey::generate().verifying_key().to_bytes());
        let mut s = lockv(&b.state.settings);
        let neuf = "mcc-poste-00000000000000d4";
        s.auth.propose_rotation(ANCIEN, neuf, &publique(0)).unwrap();
        let rec = |k: &str| {
            ClientRecord::new(
                k.into(),
                String::new(),
                publique(0),
                vec!["execution".into()],
                String::new(),
            )
        };
        assert_eq!(s.auth.insert(rec(neuf)), Err(RegistryError::Doublon));
        s.auth.insert(rec("mcc-autre-00000000000000e5")).unwrap();
        assert_eq!(
            s.auth
                .propose_rotation("mcc-autre-00000000000000e5", neuf, &publique(0)),
            Err(RegistryError::Doublon)
        );
    }

    #[test]
    fn cles_orphelines_seulement() {
        let b = Banc::neuf("orphelines", &["lecture"]);
        let clients = net::clients_dir(&b.client);
        let orpheline = clients.join("mcc-poste-00000000000000f6.key");
        std::fs::write(&orpheline, "x").unwrap();
        retirer_cles_orphelines(&b.client, ORPHAN_KEY_MIN_AGE);
        assert!(orpheline.exists(), "un appairage en cours est épargné");
        retirer_cles_orphelines(&b.client, Duration::ZERO);
        assert!(!orpheline.exists());
        assert!(clients.join(format!("{ANCIEN}.key")).exists());
    }
}
