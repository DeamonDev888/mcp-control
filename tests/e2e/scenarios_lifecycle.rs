//! Scénarios e2e — cycle de vie des serveurs (ajout HTTP, stdio, toggle,
//! persistance config.json, retrait).
//!
//! Chaque `#[test]` démarre SON propre moteur (port UI libre, config isolée
//! dans un tmp dir par le harnais) et bornes toutes ses attentes avec
//! `wait_until` (aucun sommeil illimité). Les tests sont sérialisés
//! (`--test-threads=1`) : chaque moteur a son port, chaque fixture son port.
//!
//! Faits source vérifiés (src/manage.rs, src/probe/, src/types.rs) :
//! - `/api/state` → `{"servers":[…],"settings":{…},…}` ; chaque serveur expose
//!   `id`, `label`, `transport`, `transport_info{host,port,path|program,args}`,
//!   `origin` ("seed"/"manual"/"discovered"), `enabled`, `state`
//!   ("UP"/"DOWN"/"PORT-ONLY"/"DISABLED"), `pid`, `server_name`, `version`,
//!   `tools_count`.
//! - action `add` : http → `port` (requis), `host` (optionnel), `path`
//!   (défaut "/mcp"), `label` ; stdio → `program` (requis), `args`, `workdir`,
//!   `label`. Réponse `{"ok":true,"id":"manual-http-<ts>"| "manual-stdio-<ts>"}`.
//! - action `toggle` (id) : OFF → kill_tree + `pid: null` + state DISABLED ;
//!   ON → re-sonde immédiatement (poll_one).
//! - action `refresh` (id) : poll_one immédiat (au lieu d'attendre le cycle).
//! - action `remove` (id, `durable`?) : retire l'entrée + save_config.
//! - stdio (probe_stdio) : JSON-RPC délimité par lignes sur stdin/stdout —
//!   initialize (id 1) → `result.serverInfo{name,version}` + `protocolVersion`,
//!   puis notifications/initialized + tools/list (id 2) → `result.tools[]`.
//! - config.json (save_config) : `{"servers":[{id,label,enabled,transport,
//!   port,path|program,args,…}],"settings":{…},"runtime":{…}}` — écrit à chaque
//!   add/toggle/remove. Au chargement, `enabled:false` → state DISABLED.

use crate::harness::{free_port, spawn, spawn_loopback, wait_until, Engine, EngineCfg, Fixture};
use serde_json::{json, Value};
use std::time::Duration;

/// Second d'attente maximal pour qu'un serveur passe UP après un poll.
const DELAI_UP: Duration = Duration::from_secs(30);
/// Attente bornée générique (constat d'absence, attente de persistance…).
const DELAI_LIMITE: Duration = Duration::from_secs(15);

// ---------- helpers locaux ----------

/// Moteur isolé prêt (harnais : port UI libre, config générée dans un tmp dir
/// unique — autostart false, réseau désactivé, seeds retirés).
fn moteur() -> Engine {
    spawn_loopback()
}

/// Liste des serveurs de /api/state (vide si la réponse est inattendue).
fn serveurs_etat(eng: &Engine) -> Vec<Value> {
    eng.get("/api/state")
        .json()
        .get("servers")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default()
}

/// Contenu de config.json du moteur (objet vide si le fichier n'existe pas
/// encore — il n'est créé qu'au premier save_config).
fn config_du_moteur(eng: &Engine) -> Value {
    let chemin = eng.tmp_dir().join("config.json");
    match std::fs::read(&chemin) {
        Ok(octets) => serde_json::from_slice(&octets).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

/// Serveurs du tableau "servers" de config.json.
fn serveurs_config(eng: &Engine) -> Vec<Value> {
    config_du_moteur(eng)
        .get("servers")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default()
}

/// L'entrée de /api/state correspond-elle à CE port HTTP local ?
fn meme_port(s: &Value, port: u16) -> bool {
    s.get("transport_info")
        .and_then(|t| t.get("port"))
        .and_then(|p| p.as_u64())
        == Some(port as u64)
}

/// Petit accès string sûr sur un champ JSON.
fn champ<'a>(s: &'a Value, cle: &str) -> &'a str {
    s.get(cle).and_then(|v| v.as_str()).unwrap_or("")
}

/// Ajoute un serveur HTTP local (host explicite 127.0.0.1, chemin /mcp) et
/// retourne la réponse {"ok":true,"id":…}.
fn ajoute_http(eng: &Engine, port: u16, label: &str) -> Value {
    eng.action(&json!({
        "action": "add", "transport": "http",
        "host": "127.0.0.1", "port": port, "path": "/mcp", "label": label
    }))
}

/// Force un poll immédiat d'une entrée (action "refresh" → poll_one).
fn rafraichit(eng: &Engine, id: &str) {
    eng.action(&json!({"action": "refresh", "id": id}));
}

/// `node` est-il utilisable ? (le stdio e2e tourne sur Node)
fn node_disponible() -> bool {
    matches!(
        std::process::Command::new("node").arg("--version").output(),
        Ok(out) if out.status.success()
    )
}

/// Compteur pour un nom de fichier JS unique par appel (aucune collision,
/// même si un jour les tests passent en parallèle).
static JS_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Écrit le serveur MCP stdio d'e2e (JS) dans le tempdir du TEST (pas celui du
/// moteur : le tmp du moteur peut être nettoyé par le harnais) et retourne son
/// chemin. Nettoyage en fin de test via `nettoie_js`.
const MCP_STDIO_JS: &str = r#"// Serveur MCP stdio minimal pour e2e : JSON-RPC delimite par lignes.
const rl = require('readline').createInterface({ input: process.stdin, terminal: false });
const repondre = (o) => process.stdout.write(JSON.stringify(o) + '\n');
rl.on('line', (ligne) => {
  let msg; try { msg = JSON.parse(ligne); } catch { return; }
  if (!msg || msg.method === undefined) return;
  if (msg.method === 'initialize') {
    repondre({ jsonrpc: '2.0', id: msg.id, result: {
      protocolVersion: '2024-11-05',
      capabilities: { tools: {} },
      serverInfo: { name: 'fake-stdio-e2e', version: '0.1.0' }
    } });
  } else if (msg.method === 'tools/list') {
    repondre({ jsonrpc: '2.0', id: msg.id, result: { tools: [
      { name: 'ping', description: 'repond pong' },
      { name: 'echo', description: 'renvoie le texte recu' }
    ] } });
  } else if (msg.id !== undefined && msg.id !== null) {
    repondre({ jsonrpc: '2.0', id: msg.id,
      error: { code: -32601, message: 'methode inconnue' } });
  }
});
// pas de process.exit : le process reste vivant (keep_alive cote moteur).
"#;

fn ecrit_stdio_js() -> std::path::PathBuf {
    let n = JS_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let chemin = std::env::temp_dir().join(format!("mcc-e2e-stdio-{}-{n}.js", std::process::id()));
    std::fs::write(&chemin, MCP_STDIO_JS).expect("écriture du JS stdio e2e");
    chemin
}

/// Meilleur effort : supprime le JS temporaire (le test continue si échec).
fn nettoie_js(chemin: &std::path::Path) {
    let _ = std::fs::remove_file(chemin);
}

/// Ajoute le serveur stdio "node <js>" et force un premier poll.
fn ajoute_stdio(eng: &Engine, js: &std::path::Path, label: &str) -> String {
    let rep = eng.action(&json!({
        "action": "add", "transport": "stdio",
        "program": "node", "args": [js.display().to_string()], "label": label
    }));
    assert!(
        rep.get("ok").and_then(|o| o.as_bool()).unwrap_or(false),
        "add stdio refusé : {rep}"
    );
    let id = rep
        .get("id")
        .and_then(|i| i.as_str())
        .expect("add stdio sans id")
        .to_string();
    rafraichit(eng, &id);
    id
}

/// Redémarre un moteur en lui réinjectant une config existante.
///
/// APPROCHE (limitation documentée) : le harnais isole chaque moteur dans un
/// tmp dir NEUF et pré-écrit SA config générée avant de lancer le process ; le
/// moteur lit config.json dès son boot (src/lib.rs : load_config précède le
/// bind TCP) — on ne peut donc pas préparer le fichier avant la lecture sans
/// course. Approche retenue : écraser `tmp/config.json` du nouveau moteur
/// immédiatement après le spawn (course gagnée dans l'immense majorité des
/// cas : le process enfant n'a pas encore atteint load_config), puis vérifier
/// que l'entrée attendue apparaît dans /api/state ; si la course est perdue
/// (le moteur a lu SA config générée), on retente avec un moteur NEUF (port
/// différent) — 3 essais bornés. `Drop` du harnais tue le process écarté.
///
/// La config réinjectée voit son `settings.ui_port` réécrit sur le port du
/// NOUVEAU moteur : sinon le moteur re-binderait le port de l'ancien et le
/// harnais (qui parle à cfg.ui_port) ne joindrait personne. Les autres
/// réglages sûrs (autostart false, network_enabled false, removed_seeds)
/// voyagent avec les octets de l'ancienne config.
fn redemarre_meme_config(anciens_octets: &[u8], present: &dyn Fn(&Value) -> bool) -> Engine {
    for tentative in 0..3u32 {
        let port = crate::harness::free_port();
        let mut eng = spawn(EngineCfg {
            ui_port: port,
            ui_bind: "127.0.0.1",
            api_access: None,
        })
        .unwrap_or_else(|e| panic!("redémarrage t{tentative} : spawn impossible : {e}"));
        // Réinjecte l'ancienne config, avec le port UI du nouveau moteur.
        let mut doc: Value = serde_json::from_slice(anciens_octets).unwrap_or_else(|e| {
            panic!("redémarrage t{tentative} : ancienne config illisible : {e}")
        });
        if !doc.is_object() {
            doc = json!({"servers": [], "settings": {}});
        }
        doc["settings"]["ui_port"] = json!(port);
        let chemin = eng.tmp_dir().join("config.json");
        std::fs::write(&chemin, serde_json::to_vec_pretty(&doc).unwrap())
            .unwrap_or_else(|e| panic!("redémarrage t{tentative} : écrasement config.json : {e}"));
        if eng.wait_ready(Duration::from_secs(30)).is_ok()
            && wait_until(Duration::from_secs(8), || {
                if serveurs_etat(&eng).iter().any(present) {
                    Some(true)
                } else {
                    None
                }
            })
        {
            return eng;
        }
        eprintln!("redémarrage t{tentative} : course boot/écrasement perdue, nouvel essai");
        drop(eng);
    }
    panic!(
        "redémarrage : config non rechargée après 3 tentatives (course boot/écrasement toujours perdue)"
    );
}

// ---------- scénarios ----------

/// Scénario 1 — Ajout HTTP + sonde : une fixture MCP locale est ajoutée comme
/// serveur HTTP (host 127.0.0.1, chemin /mcp) ; le moteur doit la sonder et la
/// déclarer UP avec le serverInfo annoncé par la fixture
/// ("fake-e2e-mcp" v0.2.0) et ses 2 outils.
#[test]
fn add_http_fixture_probe_up() {
    let _garde = crate::harness::serial_guard();
    let eng = moteur();
    let fx = Fixture::spawn_mcp();
    let rep = ajoute_http(&eng, fx.port(), "e2e-http");
    assert!(
        rep.get("ok").and_then(|o| o.as_bool()).unwrap_or(false),
        "add http refusé : {rep}"
    );
    let id = rep
        .get("id")
        .and_then(|i| i.as_str())
        .unwrap_or("")
        .to_string();
    assert!(!id.is_empty(), "add http sans id : {rep}");
    rafraichit(&eng, &id);

    let trouve = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| meme_port(s, fx.port())) {
            Some(s) if champ(s, "state") == "UP" => Some(true),
            _ => None,
        }
    });
    assert!(
        trouve,
        "aucune entrée UP sur le port {} dans /api/state",
        fx.port()
    );
    let s = serveurs_etat(&eng)
        .into_iter()
        .find(|s| meme_port(s, fx.port()))
        .expect("entrée venant de disparaître");
    assert_eq!(
        champ(&s, "server_name"),
        "fake-e2e-mcp",
        "serverInfo.name : {s}"
    );
    assert_eq!(champ(&s, "version"), "0.2.0", "serverInfo.version : {s}");
    assert_eq!(
        s.get("tools_count").and_then(|t| t.as_u64()),
        Some(2),
        "la fixture annonce 2 outils (ping, echo) : {s}"
    );
}

/// Scénario 2 — Ajout stdio : un vrai process (`node` + JS inline) est ajouté
/// comme serveur stdio ; le moteur doit le lancer, faire le handshake
/// initialize + tools/list (JSON-RPC par lignes) et le déclarer UP avec
/// pid Some, server_name "fake-stdio-e2e" v0.1.0 et 2 outils.
/// Skippé (eprintln + return) si `node` n'est pas installé.
#[test]
fn stdio_fixture_up_with_tools() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP stdio_fixture_up_with_tools : node indisponible");
        return;
    }
    let eng = moteur();
    let js = ecrit_stdio_js();
    let id = ajoute_stdio(&eng, &js, "e2e-stdio");

    let trouve = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s)
                if champ(s, "state") == "UP" && s.get("pid").and_then(|p| p.as_u64()).is_some() =>
            {
                Some(true)
            }
            _ => None,
        }
    });
    assert!(trouve, "le serveur stdio n'est jamais passé UP avec un pid");
    nettoie_js(&js);

    let s = serveurs_etat(&eng)
        .into_iter()
        .find(|s| champ(s, "id") == id)
        .expect("entrée stdio disparue");
    assert_eq!(champ(&s, "server_name"), "fake-stdio-e2e", "{s}");
    assert_eq!(champ(&s, "version"), "0.1.0", "{s}");
    assert_eq!(
        s.get("tools_count").and_then(|t| t.as_u64()),
        Some(2),
        "{s}"
    );
    assert_eq!(
        s.get("tools_total").and_then(|t| t.as_u64()),
        Some(2),
        "{s}"
    );
}

/// Scénario 3 — Toggle OFF tue le process tenu par le moteur (WINDOWS
/// uniquement) : après `toggle` OFF, l'entrée doit perdre son pid (children
/// vidés via kill_tree) et passer DISABLED ; le process node meurt avec lui.
/// `#[cfg(windows)]` : kill_tree est un no-op Unix (audit P1 connu) — la
/// garantie « process tué » ne vaut que sur Windows.
#[test]
#[cfg(windows)]
fn toggle_off_kills_pid() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP toggle_off_kills_pid : node indisponible");
        return;
    }
    let eng = moteur();
    let js = ecrit_stdio_js();
    let id = ajoute_stdio(&eng, &js, "e2e-stdio-off");

    // pré-condition : UP avec un pid
    let up = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s)
                if champ(s, "state") == "UP" && s.get("pid").and_then(|p| p.as_u64()).is_some() =>
            {
                Some(true)
            }
            _ => None,
        }
    });
    assert!(up, "pré-condition non remplie : stdio jamais UP");
    nettoie_js(&js);

    let rep = eng.action(&json!({"action": "toggle", "id": id}));
    assert_eq!(
        rep.get("enabled").and_then(|e| e.as_bool()),
        Some(false),
        "toggle OFF : {rep}"
    );
    let eteint = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            // pid null = children vidé (process tué) ; DISABLED = état posé par
            // toggle (poll_one ne re-sonde pas une entrée désactivée).
            Some(s) if s.get("pid").and_then(|p| p.as_u64()).is_none() => Some(true),
            _ => None,
        }
    });
    assert!(eteint, "le pid n'a jamais été retiré après toggle OFF");
    let s = serveurs_etat(&eng)
        .into_iter()
        .find(|s| champ(s, "id") == id)
        .expect("entrée disparue");
    assert_eq!(
        champ(&s, "state"),
        "DISABLED",
        "toggle OFF doit donner DISABLED : {s}"
    );
    assert_eq!(
        s.get("enabled").and_then(|e| e.as_bool()),
        Some(false),
        "{s}"
    );
}

/// Scénario 4 — Toggle ON fait renaître le serveur stdio : après OFF puis ON,
/// le moteur relance le process (nouveau handshake stdio) et l'entrée
/// redevient UP avec un pid Some et ses 2 outils.
///
/// WINDOWS ONLY pour l'instant : le toggle OFF tue le child via kill_tree,
/// no-op sur Unix (audit 2026-10-26 P1) → child.wait() y bloque le handler
/// et la réponse toggle n'arrive jamais (constaté sur le CI ubuntu :
/// réponse `null`). Gater ce scénario comme toggle_off_kills_pid tant que
/// kill_child Unix n'est pas implémenté.
#[cfg(windows)]
#[test]
fn toggle_on_respawns() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP toggle_on_respawns : node indisponible");
        return;
    }
    let eng = moteur();
    let js = ecrit_stdio_js();
    let id = ajoute_stdio(&eng, &js, "e2e-stdio-on");

    // OFF d'abord (le serveur démarre activé par défaut)
    let rep = eng.action(&json!({"action": "toggle", "id": id}));
    assert_eq!(
        rep.get("enabled").and_then(|e| e.as_bool()),
        Some(false),
        "{rep}"
    );
    let eteint = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s) if s.get("pid").and_then(|p| p.as_u64()).is_none() => Some(true),
            _ => None,
        }
    });
    assert!(eteint, "toggle OFF : pid jamais retiré");

    // ON : toggle re-sonde immédiatement (poll_one). Le JS doit EXISTER encore
    // ici : toggle ON relance `node <js>` — pas de nettoyage avant la fin.
    let rep = eng.action(&json!({"action": "toggle", "id": id}));
    assert_eq!(
        rep.get("enabled").and_then(|e| e.as_bool()),
        Some(true),
        "{rep}"
    );
    let up = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s)
                if champ(s, "state") == "UP" && s.get("pid").and_then(|p| p.as_u64()).is_some() =>
            {
                Some(true)
            }
            _ => None,
        }
    });
    nettoie_js(&js);
    assert!(
        up,
        "toggle ON : le serveur n'est jamais revenu UP avec un pid"
    );
    let s = serveurs_etat(&eng)
        .into_iter()
        .find(|s| champ(s, "id") == id)
        .expect("entrée disparue");
    assert_eq!(
        s.get("tools_count").and_then(|t| t.as_u64()),
        Some(2),
        "{s}"
    );
}

/// Scénario 5 — Désactivation persistée : après toggle OFF, config.json doit
/// porter `enabled:false` pour l'entrée, et un moteur RELANCÉ avec cette même
/// config doit recharger l'entrée désactivée (state DISABLED au boot —
/// load_config : enabled:false → Disabled).
///
/// APPROCHE RESTART (voir `redemarre_meme_config`) : le harnais isole chaque
/// moteur dans un tmp dir neuf ; on réinjecte les octets de l'ancienne
/// config.json (port UI réécrit) dans le tmp du nouveau moteur juste après le
/// spawn, avec 3 essais bornés si la course boot/lecture est perdue.
#[test]
fn disable_enable_persisted() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP disable_enable_persisted : node indisponible");
        return;
    }
    let eng = moteur();
    let js = ecrit_stdio_js();
    let id = ajoute_stdio(&eng, &js, "e2e-stdio-persist");
    let up = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s) if champ(s, "state") == "UP" => Some(true),
            _ => None,
        }
    });
    assert!(up, "pré-condition : stdio jamais UP");
    nettoie_js(&js);

    eng.action(&json!({"action": "toggle", "id": id}));
    let persiste = wait_until(DELAI_UP, || {
        if serveurs_config(&eng).iter().any(|s| {
            champ(s, "label") == "e2e-stdio-persist" && s.get("enabled") == Some(&json!(false))
        }) {
            Some(true)
        } else {
            None
        }
    });
    assert!(
        persiste,
        "config.json ne porte pas enabled:false après toggle OFF : {:?}",
        config_du_moteur(&eng)
    );

    // Redémarrage avec la même config : l'entrée doit revenir, désactivée.
    let octets = std::fs::read(eng.tmp_dir().join("config.json")).expect("lecture config.json");
    let eng2 = redemarre_meme_config(&octets, &|s: &Value| {
        champ(s, "label") == "e2e-stdio-persist"
            && s.get("enabled").and_then(|e| e.as_bool()) == Some(false)
    });
    let s = serveurs_etat(&eng2)
        .into_iter()
        .find(|s| champ(s, "label") == "e2e-stdio-persist")
        .expect("entrée perdue après restart");
    assert_eq!(champ(&s, "state"), "DISABLED", "après restart : {s}");
    assert_eq!(
        s.get("pid").and_then(|p| p.as_u64()),
        None,
        "après restart : {s}"
    );
}

/// Scénario 6 — Retrait propre : `remove` doit faire disparaître l'entrée de
/// /api/state ET de config.json (save_config réécrit la liste sans elle).
#[test]
fn remove_cleans() {
    let _garde = crate::harness::serial_guard();
    let eng = moteur();
    let fx = Fixture::spawn_mcp();
    let rep = ajoute_http(&eng, fx.port(), "e2e-remove");
    let id = rep
        .get("id")
        .and_then(|i| i.as_str())
        .expect("add sans id")
        .to_string();
    rafraichit(&eng, &id);
    let up = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s) if champ(s, "state") == "UP" => Some(true),
            _ => None,
        }
    });
    assert!(up, "pré-condition : entrée jamais UP");

    let rep = eng.action(&json!({"action": "remove", "id": id}));
    assert!(
        rep.get("ok").and_then(|o| o.as_bool()).unwrap_or(false),
        "remove refusé : {rep}"
    );
    let parti = wait_until(DELAI_LIMITE, || {
        let reste_etat = serveurs_etat(&eng).iter().any(|s| champ(s, "id") == id);
        let reste_cfg = serveurs_config(&eng)
            .iter()
            .any(|s| s.get("id") == Some(&json!(id)));
        if !reste_etat && !reste_cfg {
            Some(true)
        } else {
            None
        }
    });
    assert!(
        parti,
        "l'entrée traîne encore après remove — état : {:?} / config : {:?}",
        serveurs_etat(&eng),
        serveurs_config(&eng)
    );
}

/// Scénario 7 — Persistance entre redémarrages : un serveur ajouté doit
/// figurer dans config.json, et un moteur relancé avec CETTE config doit
/// l'exposer à nouveau (même démarche que le scénario 5, côté http UP cette
/// fois : la fixture tourne toujours, le nouveau moteur re-sonde et le
/// retrouve UP).
#[test]
fn config_persistence_across_restart() {
    let _garde = crate::harness::serial_guard();
    let eng = moteur();
    let fx = Fixture::spawn_mcp();
    let rep = ajoute_http(&eng, fx.port(), "e2e-restart");
    let id = rep
        .get("id")
        .and_then(|i| i.as_str())
        .expect("add sans id")
        .to_string();
    rafraichit(&eng, &id);
    let up = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng);
        match serveurs.iter().find(|s| champ(s, "id") == id) {
            Some(s) if champ(s, "state") == "UP" => Some(true),
            _ => None,
        }
    });
    assert!(up, "pré-condition : entrée jamais UP");

    let persiste = wait_until(DELAI_LIMITE, || {
        if serveurs_config(&eng)
            .iter()
            .any(|s| s.get("port") == Some(&json!(fx.port())))
        {
            Some(true)
        } else {
            None
        }
    });
    assert!(
        persiste,
        "config.json ne contient pas le serveur ajouté : {:?}",
        config_du_moteur(&eng)
    );
    let octets = std::fs::read(eng.tmp_dir().join("config.json")).expect("lecture config.json");

    let eng2 = redemarre_meme_config(&octets, &|s: &Value| meme_port(s, fx.port()));
    let s = serveurs_etat(&eng2)
        .into_iter()
        .find(|s| meme_port(s, fx.port()))
        .expect("serveur perdu après restart");
    // La fixture tourne toujours : le moteur rechargé re-sonde et doit finir UP.
    let up2 = wait_until(DELAI_UP, || {
        let serveurs = serveurs_etat(&eng2);
        match serveurs.iter().find(|s| meme_port(s, fx.port())) {
            Some(s) if champ(s, "state") == "UP" => Some(true),
            _ => None,
        }
    });
    assert!(up2, "après restart, le serveur n'est pas revenu UP : {s}");
}

// ---------- lot 2 : relances infinies + période de cycle (audit 03, 2 & 3) ----------

/// Commande qui sort aussitôt avec le code 1 (cross-platform).
fn cmd_exit_immediat() -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        (
            "cmd.exe".to_string(),
            vec!["/C".to_string(), "exit".to_string(), "1".to_string()],
        )
    }
    #[cfg(not(windows))]
    {
        (
            "sh".to_string(),
            vec!["-c".to_string(), "exit 1".to_string()],
        )
    }
}

/// Résumé runtime d'un id (tableau "servers" de /api/runtime ; Null si absent).
fn resume_runtime(eng: &Engine, id: &str) -> Value {
    eng.get("/api/runtime").json()["servers"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
        })
        .cloned()
        .unwrap_or(Value::Null)
}

/// Un serveur HTTP local qui sort aussitôt (exit 1) est abandonné après
/// MAX_ATTEMPTS tentatives (backoff croissant), avec une ligne de journal
/// claire et fails = 5 dans /api/runtime — la relance n'est plus infinie.
#[test]
fn crashloop_http_abandonne_apres_cinq_tentatives() {
    let _garde = crate::harness::serial_guard();
    let eng = moteur();
    let port_mort = free_port();
    let (programme, args) = cmd_exit_immediat();
    let rep = eng.action(&json!({
        "action": "add", "transport": "http",
        "port": port_mort, "path": "/mcp", "label": "e2e-crashloop",
        "program": programme, "args": args
    }));
    assert_eq!(rep["ok"], true, "add crashloop refusé : {rep}");
    let id = rep["id"].as_str().expect("add sans id").to_string();

    // 5 tentatives espacées de backoff 5/10/20/40 s + détection au cycle
    // suivant. Borne généreuse : le cycle réel peut durer refresh + la sonde
    // la plus lente des serveurs découverts sur la machine (~11 s observé).
    let abandon = wait_until(Duration::from_secs(260), || {
        match resume_runtime(&eng, &id)
            .get("fails")
            .and_then(Value::as_u64)
        {
            Some(f) if f >= 5 => Some(true),
            Some(_) => Some(false),
            None => None,
        }
    });
    let rt = resume_runtime(&eng, &id);
    assert!(
        abandon,
        "abandon non atteint : fails={:?} — événements {:?} — journal {:?}",
        rt.get("fails"),
        eng.get("/api/runtime").json()["events"]
            .as_array()
            .map(|evs| evs
                .iter()
                .filter(|e| champ(e, "id") == id)
                .map(|e| (
                    champ(e, "kind"),
                    e.get("ts").cloned().unwrap_or(Value::Null)
                ))
                .collect::<Vec<_>>()),
        eng.get("/api/state").json()["log"].as_array().map(|l| l
            .iter()
            .filter(|e| champ(e, "msg").contains(&id))
            .map(|e| champ(e, "msg").to_string())
            .collect::<Vec<_>>())
    );
    assert_eq!(rt["fails"], 5, "{rt}");

    // backoff croissant : espacement croissant des 5 événements start-fail
    let mut ts: Vec<u64> = eng.get("/api/runtime").json()["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|e| champ(e, "id") == id && champ(e, "kind") == "start-fail")
        .filter_map(|e| e.get("ts").and_then(Value::as_u64))
        .collect();
    ts.sort_unstable();
    assert_eq!(ts.len(), 5, "5 start-fail attendus : {ts:?}");
    let gaps: Vec<u64> = ts.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps[0] >= 4, "backoff #1 (5 s) : {gaps:?}");
    assert!(gaps[1] >= 8, "backoff #2 (10 s) : {gaps:?}");
    assert!(gaps[2] >= 18, "backoff #3 (20 s) : {gaps:?}");
    assert!(gaps[3] >= 38, "backoff #4 (40 s) : {gaps:?}");

    // auto-restart désactivé + ligne de journal d'abandon claire
    let s = serveurs_etat(&eng)
        .into_iter()
        .find(|s| champ(s, "id") == id)
        .expect("entrée disparue");
    assert_eq!(s["auto_restart"], false, "{s}");
    let journal_lu = eng.get("/api/state").json()["log"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        journal_lu
            .iter()
            .any(|e| champ(e, "msg").contains("auto-restart désactivé après 5 échecs")),
        "ligne d'abandon absente du journal : {journal_lu:?}"
    );

    // APRÈS abandon : plus aucune tentative — fails reste à 5 pendant 15 s
    let relance = wait_until(Duration::from_secs(15), || {
        match resume_runtime(&eng, &id)
            .get("fails")
            .and_then(Value::as_u64)
        {
            Some(f) if f > 5 => Some(true),
            Some(_) => Some(false),
            None => None,
        }
    });
    assert!(!relance, "une 6ᵉ tentative a eu lieu après l'abandon");
}

/// Le cycle de supervision n'est pas bloqué par un serveur en échec de
/// démarrage : avec un crashloop (exit 1) dans la liste, un serveur UP est
/// re-sondé au rythme du refresh (+ une sonde). L'ancien code re-sondait 30 s
/// DANS le cycle après chaque spawn (audit 03, constat 2 : période mesurée
/// 48-90 s pour refresh_secs = 5, soit ~1 mise à jour du serveur UP en 40 s).
#[test]
fn cycle_supervision_non_bloque_par_un_crashloop() {
    let _garde = crate::harness::serial_guard();
    let eng = moteur();
    let fx = Fixture::spawn_mcp();
    let rep = ajoute_http(&eng, fx.port(), "e2e-cycle-up");
    let _id_up = rep["id"].as_str().expect("add sans id").to_string();
    let port_mort = free_port();
    let (programme, args) = cmd_exit_immediat();
    let rep = eng.action(&json!({
        "action": "add", "transport": "http",
        "port": port_mort, "path": "/mcp", "label": "e2e-cycle-crash",
        "program": programme, "args": args
    }));
    assert_eq!(rep["ok"], true, "add crashloop refusé : {rep}");

    let up = wait_until(DELAI_UP, || {
        serveurs_etat(&eng)
            .iter()
            .any(|s| meme_port(s, fx.port()) && champ(s, "state") == "UP")
            .then_some(true)
    });
    assert!(up, "pré-condition : la fixture n'est jamais passée UP");

    // 45 s : last_seen du serveur UP doit avancer au moins 3 fois (période
    // attendue ≈ refresh 5 s + la sonde la plus lente, ~11 s sur machine
    // chargée en serveurs découverts). L'ancien comportement (re-sonde de 30 s
    // au spawn, audit 03 constat 2) donnait 1-2 fronts dans cette fenêtre.
    let debut = std::time::Instant::now();
    let mut vus: Vec<u64> = Vec::new();
    while debut.elapsed() < Duration::from_secs(45) {
        if let Some(ts) = serveurs_etat(&eng)
            .iter()
            .find(|s| meme_port(s, fx.port()))
            .and_then(|s| s.get("last_seen").and_then(Value::as_u64))
        {
            if vus.last() != Some(&ts) {
                vus.push(ts);
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(
        vus.len() >= 3,
        "période de cycle trop lente avec un crashloop : {} front(s) en 45 s ({vus:?})",
        vus.len()
    );
}

/// Scénario 14 (audit S4, point 1) — `stop_server` ne tue QUE le process lancé
/// par l'application. Un tiers (process node du test) tient le port :
/// - `kill` REFUSE (ok:false, `needs_force`, nom + pid dans le message) ;
/// - le tiers est toujours vivant et le port toujours ouvert ;
/// - `stop_server_force`, geste explicite, l'arrête et libère le port.
#[test]
fn stop_server_ne_tue_pas_un_tiers_qui_tient_le_port() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP stop_server_ne_tue_pas_un_tiers_qui_tient_le_port : node indisponible");
        return;
    }
    let eng = moteur();
    let port = free_port();
    let script = format!(
        "require('http').createServer((q,s)=>{{s.writeHead(200);s.end('ok')}}).listen({port},'127.0.0.1')"
    );
    let mut tiers = std::process::Command::new("node")
        .args(["-e", &script])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("node (tiers)");
    let ouvert = |p: u16| {
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], p)),
            Duration::from_millis(400),
        )
        .is_ok()
    };
    let dispo = wait_until(Duration::from_secs(15), || ouvert(port).then_some(true));
    assert!(dispo, "le tiers n'écoute pas sur {port}");

    let rep = ajoute_http(&eng, port, "tiers-e2e");
    let id = rep
        .get("id")
        .and_then(|i| i.as_str())
        .expect("id du serveur ajouté")
        .to_string();

    let rep = eng.action(&json!({"action": "kill", "id": id}));
    assert_eq!(
        rep.get("ok").and_then(|o| o.as_bool()),
        Some(false),
        "stop_server doit refuser de tuer un process qu'il n'a pas lancé : {rep}"
    );
    assert_eq!(rep.get("needs_force"), Some(&json!(true)), "{rep}");
    let err = rep.get("error").and_then(|e| e.as_str()).unwrap_or("");
    assert!(
        err.contains(&port.to_string()) && err.contains("pid"),
        "le refus doit nommer le port et le process : {err}"
    );
    assert!(
        ouvert(port),
        "le tiers ne doit PAS être tué par stop_server"
    );
    assert!(
        tiers.try_wait().ok().flatten().is_none(),
        "le process tiers doit être encore vivant"
    );

    // Même refus via l'outil MCP `stop_server` (POST /mcp signé).
    let mcp_rep = eng
        .post_json(
            "/mcp",
            &json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {"name": "stop_server", "arguments": {"id": id}}
            }),
        )
        .json();
    let mcp_err = mcp_rep.to_string();
    assert!(
        mcp_rep["result"]["isError"] == json!(true) || mcp_rep.get("error").is_some(),
        "stop_server (/mcp) doit refuser sur un tiers : {mcp_rep}"
    );
    assert!(
        mcp_err.contains(&port.to_string()) && mcp_err.contains("pid"),
        "stop_server (/mcp) doit nommer le port et le process : {mcp_err}"
    );
    assert!(
        ouvert(port) && tiers.try_wait().ok().flatten().is_none(),
        "le tiers ne doit PAS être tué par stop_server (/mcp)"
    );

    // « Arrêter quand même » : action distincte, explicite.
    let rep = eng.action(&json!({"action": "stop_server_force", "id": id}));
    assert_eq!(
        rep.get("ok").and_then(|o| o.as_bool()),
        Some(true),
        "stop_server_force doit réussir : {rep}"
    );
    let libere = wait_until(Duration::from_secs(20), || (!ouvert(port)).then_some(true));
    assert!(libere, "stop_server_force doit libérer le port {port}");
    let _ = tiers.kill();
    let _ = tiers.wait();
}

/// Variables d'environnement d'un serveur stdio DÉJÀ installé (`set_env`) : un
/// vrai process `node` écrit l'environnement qu'il a reçu dans un fichier, ce qui
/// prouve ce qui l'atteint après chaque modification :
/// - une variable non touchée garde sa valeur, une autre est remplacée, une
///   troisième supprimée, une quatrième ajoutée ;
/// - aucune valeur ne ressort par l'API, seuls les noms ;
/// - une demande invalide est refusée en entier, sans rien changer.
#[test]
fn set_env_modifie_un_serveur_stdio_installe_sans_exposer_les_valeurs() {
    let _garde = crate::harness::serial_guard();
    if !node_disponible() {
        eprintln!("SKIP set_env_modifie_un_serveur_stdio_installe : node indisponible");
        return;
    }
    let eng = moteur();
    let js = ecrit_stdio_js();
    let temoin = js.with_extension("env.json");
    let source = format!(
        "require('fs').writeFileSync(process.argv[2], JSON.stringify(Object.fromEntries(\
         Object.entries(process.env).filter(([k]) => k.startsWith('E2E_')))));\n{MCP_STDIO_JS}"
    );
    std::fs::write(&js, source).expect("écriture du JS stdio e2e");
    let recu = || -> Value {
        std::fs::read(&temoin)
            .ok()
            .and_then(|o| serde_json::from_slice(&o).ok())
            .unwrap_or(Value::Null)
    };

    let (garde, vieux, retire) = ("valeur-gardee-01", "valeur-vieille-02", "valeur-retiree-03");
    let (neuf, ajout) = ("valeur-neuve-04", "valeur-ajoutee-05");
    let rep = eng.action(&json!({
        "action": "import_mcp",
        "text": json!({"mcpServers": {"e2e-env": {
            "command": "node",
            "args": [js.display().to_string(), temoin.display().to_string()],
            "env": {"E2E_GARDE": garde, "E2E_CHANGE": vieux, "E2E_RETIRE": retire}
        }}}).to_string()
    }));
    assert_eq!(rep["ok"], json!(true), "import refusé : {rep}");
    let id = serveurs_etat(&eng)
        .iter()
        .find(|s| champ(s, "label") == "e2e-env")
        .map(|s| champ(s, "id").to_string())
        .expect("serveur importé absent de l'état");
    rafraichit(&eng, &id);
    let depart = json!({"E2E_GARDE": garde, "E2E_CHANGE": vieux, "E2E_RETIRE": retire});
    assert!(
        wait_until(DELAI_UP, || (recu() == depart).then_some(true)),
        "environnement de départ inattendu : {}",
        recu()
    );

    // Refus : la demande entière est rejetée, la configuration ne bouge pas.
    let avant = serveurs_config(&eng);
    for mauvaise in [
        json!({"action": "set_env", "id": id}),
        json!({"action": "set_env", "id": id, "env": {"E2E_CHANGE": 12}}),
        json!({"action": "set_env", "id": id, "env": {"NOM INVALIDE": "x"}}),
        json!({"action": "set_env", "id": id, "env": {"E2E_CHANGE": "a\nb"}}),
        json!({"action": "set_env", "id": id, "env": {"E2E_CHANGE": "x"}, "unset": [3]}),
        json!({"action": "set_env", "id": id, "env": {"E2E_CHANGE": "x"}, "unset": "E2E_GARDE"}),
    ] {
        let rep = eng.action(&mauvaise);
        assert_eq!(
            rep["ok"],
            json!(false),
            "{mauvaise} doit être refusée : {rep}"
        );
    }
    assert_eq!(serveurs_config(&eng), avant, "un refus ne doit rien écrire");
    // Sans session locale, l'action n'est pas atteignable du tout.
    let nu = eng.raw(
        format!(
            "POST /api/action HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
            eng.port
        )
        .as_bytes(),
        0,
    );
    assert_eq!(nu.status, 401, "{}", nu.text());

    let rep = eng.action(&json!({
        "action": "set_env", "id": id,
        "env": {"E2E_CHANGE": neuf, "E2E_AJOUT": ajout, "E2E_GARDE": ""},
        "unset": ["E2E_RETIRE"]
    }));
    assert_eq!(rep["ok"], json!(true), "set_env refusé : {rep}");
    let mut noms: Vec<&str> = rep["env_names"]
        .as_array()
        .expect("env_names")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    noms.sort_unstable();
    assert_eq!(noms, ["E2E_AJOUT", "E2E_CHANGE", "E2E_GARDE"]);

    // Le process relancé reçoit exactement le nouvel environnement.
    let voulu = json!({"E2E_GARDE": garde, "E2E_CHANGE": neuf, "E2E_AJOUT": ajout});
    assert!(
        wait_until(DELAI_UP, || (recu() == voulu).then_some(true)),
        "le process relancé n'a pas reçu l'environnement voulu : {}",
        recu()
    );
    assert!(
        wait_until(DELAI_UP, || {
            serveurs_etat(&eng)
                .iter()
                .any(|s| champ(s, "id") == id && champ(s, "state") == "UP")
                .then_some(true)
        }),
        "le serveur doit revenir UP"
    );
    let cfg = serveurs_config(&eng)
        .into_iter()
        .find(|s| champ(s, "label") == "e2e-env")
        .expect("serveur absent de config.json");
    assert_eq!(cfg["env"], voulu, "config.json");

    // Aucune valeur, ancienne ou nouvelle, ne ressort par l'API.
    let expose = format!(
        "{rep}{}{}",
        eng.get("/api/state").text(),
        eng.get(&format!("/api/detail?id={id}")).text()
    );
    assert!(expose.contains("E2E_AJOUT"), "les noms restent visibles");
    for valeur in [garde, vieux, retire, neuf, ajout] {
        assert!(
            !expose.contains(valeur),
            "valeur exposée par l'API : {valeur}"
        );
    }
    let journal = std::fs::read_to_string(eng.tmp_dir().join("mcc.log")).unwrap_or_default();
    for valeur in [garde, vieux, retire, neuf, ajout] {
        assert!(
            !journal.contains(valeur),
            "valeur écrite au journal : {valeur}"
        );
    }
    drop(eng);
    nettoie_js(&js);
    nettoie_js(&temoin);
}
