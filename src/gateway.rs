//! Gateway MCP — la console devient elle-même un serveur MCP.
//!
//! Un client MCP (ZCode, Claude Desktop, MCP Inspector…) qui POSTe sur
//! `/mcp` (même port que l'UI) obtient **toute la surface de l'UI en tools** :
//!
//! - **supervision** (lecture) : `list_servers`, `server_detail`,
//!   `list_server_tools`, `journal`, `runtime_history`, `list_peers`,
//!   `store_catalog`, `list_frameworks`, `get_settings` ;
//! - **supervision** (actions) : chaque bouton de l'UI a son outil —
//!   `toggle_server`, `start_server`, `stop_server`, `add_server`,
//!   `remove_server`, `scan_ports`, `scan_network`, `discover_peers`,
//!   `set_start_command`, `set_host`, `toggle_tool`, `set_auto_restart`,
//!   `reorder_servers`, `import_config`, `install_store_server`, `refresh`,
//!   `check_update`, `ssh_save`, `ssh_forget`, `ssh_discover` — tous
//!   adossés au même dispatcher que l'UI (`manage::handle_action`) : une
//!   seule sémantique, une seule validation, un seul journal ;
//! - **gateway** : `call_server_tool(server, tool, arguments)` proxyfie un
//!   `tools/call` vers n'importe quel serveur HTTP détecté (UP), en
//!   respectant l'interrupteur par outil de l'UI (`tools_disabled`) ;
//! - **ressources** : `mcp-control://servers` (aperçu),
//!   `mcp-control://server/<id>` (détail par serveur détecté),
//!   `mcp-control://journal`, `mcp-control://settings` — reconstruites à
//!   chaque changement de détection.
//!
//! Volontairement **non exposés** (surface de confiance de l'app) :
//! `set_settings` (code d'accès, bind, origines — c'est le sas d'auth du
//! gateway lui-même), `set_autostart`, `set_notify` (webhook), `reset_state`
//! et `reset_runtime` (destructifs), `open_path` (ouvre l'explorateur).
//! Ces réglages restent des gestes UI locaux.
//!
//! Le serveur MCP est propulsé par [LiteMCP](https://crates.io/crates/litemcp)
//! (spec 2026-07-28 stateless, résultat `resultType` + `_meta` sur chaque
//! réponse) : les tools sont enregistrés dans un `ServerBuilder`, et le
//! **module `gateway` de LiteMCP 0.9** fournit la mécanique du registre
//! vivant — le snapshot courant vit derrière un `RwLock` et est échangé
//! atomiquement quand la détection change. Plus de mécanique locale : c'est
//! la lib publiée qui fait le travail.
//!
//! Transport : le moteur possède déjà son propre socket durci (Host/Origin,
//! code d'accès hors loopback, plafonds de corps) — le gateway s'y monte en
//! `POST /mcp` plutôt que d'ouvrir un second port. Les règles de transport de
//! LiteMCP sont reflétées : `Content-Type: application/json` exigé (415),
//! négociation `Accept` (SSE mono-événement si le client ne veut que ça),
//! `Mcp-Method`/`Mcp-Name` vérifiés contre le corps (SEP-2243), notifications
//! → `202` sans corps, GET/DELETE → `405`.

use crate::manage;
use crate::probe;
use crate::types::{lockv, AppState, SState, Transport};
use crate::Reply;
use litemcp::auth::sign::{NonceCache, SignatureVerifier};
use litemcp::auth::{AuthContext, AuthVerdict, ProofMethod, VerifiedRequest};
use litemcp::error::ToolError;
use litemcp::jsonrpc::ErrorObject;
use litemcp::protocol::{ResourceContents, ToolAnnotations};
use litemcp::server::{McpHeaders, ProtocolProfile};
use litemcp::zod;
use litemcp::{Gateway as LiteGateway, ServerBuilder, ServerCore};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// Droit exigé par chacun des **30 outils** du gateway — table de
/// `docs/auth.md` §4, recopiée à l'identique (10 `lecture`, 10 `pilotage`,
/// 10 `execution`).
///
/// C'est la **seule** source de vérité du code : `build_builder` la pose sur le
/// `ServerBuilder` (`require_right`, contrat C2), et trois tests la confrontent
/// à la surface réellement enregistrée (nom pour nom, aucun outil sans droit).
/// Tout outil ajouté DOIT modifier cette table dans la même révision.
///
/// `toggle_server` et `set_auto_restart` sont classés en `execution` : les deux
/// mènent à l'exécution d'un programme.
pub const TOOL_RIGHTS: [(&str, &str); 30] = [
    ("list_servers", "lecture"),
    ("server_detail", "lecture"),
    ("list_server_tools", "lecture"),
    ("journal", "lecture"),
    ("runtime_history", "lecture"),
    ("list_peers", "lecture"),
    ("store_catalog", "lecture"),
    ("list_frameworks", "lecture"),
    ("get_settings", "lecture"),
    ("check_update", "lecture"),
    ("refresh", "pilotage"),
    ("scan_ports", "pilotage"),
    ("scan_network", "pilotage"),
    ("discover_peers", "pilotage"),
    ("toggle_tool", "pilotage"),
    ("reorder_servers", "pilotage"),
    ("set_host", "pilotage"),
    ("remove_server", "pilotage"),
    ("ssh_forget", "pilotage"),
    ("stop_server", "pilotage"),
    ("add_server", "execution"),
    ("start_server", "execution"),
    ("toggle_server", "execution"),
    ("set_start_command", "execution"),
    ("set_auto_restart", "execution"),
    ("install_store_server", "execution"),
    ("import_config", "execution"),
    ("call_server_tool", "execution"),
    ("ssh_save", "execution"),
    ("ssh_discover", "execution"),
];

/// Timeout d'un `tools/call` proxifié vers un serveur détecté.
const PROXY_TIMEOUT_MS: u64 = 20_000;

/// Numérotation des requêtes JSON-RPC sortantes du proxy (une par appel).
static PROXY_RPC_ID: AtomicU64 = AtomicU64::new(1);

/// Le gateway courant — le moteur est **instance unique** (run_headless se
/// reconnecte à un moteur existant au lieu d'en lancer un second), un slot
/// process-global reflète donc exactement le gateway du moteur vivant.
static GATEWAY: OnceLock<Arc<Gateway>> = OnceLock::new();

/// Un serveur MCP vivant : le snapshot `ServerCore` est reconstruit et
/// échangé quand la détection change (ressources par serveur). Les outils
/// de supervision, eux, sont statiques — toute leur donnée est lue en direct
/// dans `AppState` à chaque appel, jamais figée dans le snapshot.
///
/// Le mécanisme est celui de **`litemcp::Gateway`** (module publié dans
/// litemcp 0.9) : le builder vit derrière un verrou réentrant, chaque
/// `edit` reconstruit un noyau neuf puis l'échange atomiquement — les
/// requêtes en vol finissent sur le snapshot où elles ont commencé, deux
/// reconstructions concurrentes sont sérialisées (aucune mutation perdue)
/// et le catalogue ne passe jamais par un état à moitié reconstruit.
pub type Gateway = LiteGateway;

/// Nombre d'outils publiés par un noyau. Le noyau du moteur a l'autorisation
/// ACTIVE : un `dispatch` nu serait refusé (aucune identité) et le boot
/// annoncerait « 0 outil ». On compte donc avec une identité interne portant
/// les trois droits — c'est le catalogue complet, pas une vue client.
pub fn tool_count(core: &ServerCore) -> usize {
    let contexte = AuthContext::new("mcc-boot", ProofMethod::Application).with_rights([
        "lecture",
        "pilotage",
        "execution",
    ]);
    core.dispatch_authenticated(
        br#"{"jsonrpc":"2.0","id":0,"method":"tools/list"}"#,
        None,
        &contexte,
    )
    .and_then(|reply| serde_json::from_slice::<Value>(&reply.body).ok())
    .and_then(|v| v["result"]["tools"].as_array().map(Vec::len))
    .unwrap_or(0)
}

/// Horodatage de démarrage du gateway (R-2) : toute requête signée `/mcp`
/// créée strictement avant `BOOT_TS` (`created < boot_ts`) est refusée en `401`
/// même si sa signature Ed25519 reste dans la fenêtre ±60 s, afin de fermer le
/// rejeu d'un nonce après redémarrage du moteur.
static BOOT_TS: OnceLock<u64> = OnceLock::new();

fn boot_ts() -> u64 {
    *BOOT_TS.get_or_init(crate::types::now_ts)
}

/// Construit le gateway du moteur et l'installe dans le slot global.
/// À appeler **une fois** par moteur (run_headless).
pub fn install(state: &Arc<AppState>) -> Arc<Gateway> {
    let _ = boot_ts();
    // `litemcp::Gateway` prend un `ServerBuilder` et publie le premier
    // snapshot — la reconstruction passe désormais par son API `edit`.
    let gw = Arc::new(LiteGateway::new(build_builder_guarded(state)));
    let _ = GATEWAY.set(Arc::clone(&gw));
    gw
}

/// Le gateway du moteur (None avant `install` — les tests qui construisent
/// un `AppState` sans moteur n'ont pas de gateway).
pub fn current() -> Option<&'static Arc<Gateway>> {
    GATEWAY.get()
}

/// Reconstruit le snapshot (catalogue des ressources par serveur détecté).
/// Aucun coût visible : le noyau reconstruit en microsecondes, les requêtes
/// en vol finissent sur l'instantané où elles ont commencé.
pub fn refresh(state: &Arc<AppState>) {
    let Some(gw) = GATEWAY.get() else {
        return;
    };
    // Reconstruction + échange atomique via le module officiel : le snapshot
    // publié ne peut jamais être plus ancien que l'état reconstruit.
    let st = Arc::clone(state);
    gw.edit(move |_builder| build_builder_guarded(&st));
}

/// Vérificateur de signature de `/mcp` (contrat C7/C8) — **instance unique par
/// process** : `ServerBuilder::verifier` en exige une `Arc`, mais surtout le
/// cache de nonces doit survivre aux reconstructions du snapshot
/// (`Gateway::edit` à chaque changement de détection), sinon un rejeu
/// redeviendrait possible à chaque `refresh`.
///
/// Le `KeyStore` est le registre `auth.clients[]` relu **à chaque requête**
/// (contrat C6) : une révocation prend effet à la requête suivante.
fn verifier_for(state: &Arc<AppState>) -> Arc<dyn litemcp::auth::Verifier> {
    static VERIFIERS: OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, Arc<dyn litemcp::auth::Verifier>>>,
    > = OnceLock::new();
    let map = VERIFIERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = Arc::as_ptr(state) as usize;
    let mut guard = lockv(map);
    Arc::clone(guard.entry(key).or_insert_with(|| {
        Arc::new(RotationVerifier {
            state: Arc::clone(state),
            inner: SignatureVerifier::new(
                Arc::new(crate::auth::RegistryStore {
                    state: Arc::clone(state),
                }),
                NonceCache::default(),
            ),
        })
    }))
}

/// Vérificateur du registre. Une signature valide d'une nouvelle clé en attente
/// termine sa rotation AVANT que la requête soit servie : tout ce qui suit
/// (droits, permis, journal) voit déjà le client sous sa nouvelle identité.
struct RotationVerifier {
    state: Arc<AppState>,
    inner: SignatureVerifier,
}

impl litemcp::auth::Verifier for RotationVerifier {
    fn verify(
        &self,
        request: &VerifiedRequest<'_>,
    ) -> Result<AuthContext, litemcp::auth::AuthError> {
        let ctx = self.inner.verify(request)?;
        crate::auth::rotate::confirm_if_pending(&self.state, ctx.client());
        Ok(ctx)
    }
}

/// Vérifie une requête signée hors `/mcp` avec les mêmes règles : registre,
/// cache de nonces et refus de ce qui précède le démarrage. `Err` = motif local.
pub(crate) fn verify_signed(
    state: &Arc<AppState>,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<AuthContext, &'static str> {
    if signature_created(headers).is_some_and(|c| c < boot_ts()) {
        crate::auth::registry::verification_fantome();
        return Err("before_boot");
    }
    let refs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    let authority = headers
        .iter()
        .find(|(n, _)| n == "host")
        .map_or("", |(_, v)| v.as_str());
    verifier_for(state)
        .verify(&VerifiedRequest::new(method, path, authority, &refs, body))
        .map_err(|_| "unauthorized")
}

/// Tests : fixe l'heure de démarrage avant toute signature.
#[cfg(test)]
pub(crate) fn init_boot_ts() {
    let _ = boot_ts();
}

/// Signal événementiel de changement d'état pour le thread de rafraîchissement
/// du gateway (P-4 / P1 rang 4) : évite le recalcul aveugle toutes les 5 s.
fn gw_change_signal() -> &'static (std::sync::Mutex<u64>, std::sync::Condvar) {
    static SIG: OnceLock<(std::sync::Mutex<u64>, std::sync::Condvar)> = OnceLock::new();
    SIG.get_or_init(|| (std::sync::Mutex::new(0), std::sync::Condvar::new()))
}

/// Réveille immédiatement le thread de rafraîchissement du gateway.
pub fn notify_change() {
    let (m, cv) = gw_change_signal();
    let mut seq = m.lock().unwrap_or_else(|p| p.into_inner());
    *seq = seq.wrapping_add(1);
    cv.notify_all();
}

/// Attend un changement d'état du gateway (ou l'échéance `timeout` en filet).
/// Renvoie la nouvelle séquence observée.
pub fn wait_change(last_seq: u64, timeout: std::time::Duration) -> u64 {
    let (m, cv) = gw_change_signal();
    let guard = m.lock().unwrap_or_else(|p| p.into_inner());
    if *guard != last_seq {
        return *guard;
    }
    let (guard, _) = cv
        .wait_timeout(guard, timeout)
        .unwrap_or_else(|p| p.into_inner());
    *guard
}

/// Empreinte de l'état qui nourrit le snapshot : ids, états, interrupteurs,
/// outils (nombre + désactivés) de chaque serveur. Change dès que la
/// détection ou un toggle change → le thread de fond reconstruit le
/// snapshot sans avoir à croiser les CallSites de mutation.
pub fn fingerprint(state: &Arc<AppState>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let servers = lockv(&state.servers);
    let mut idxs: Vec<usize> = (0..servers.len()).collect();
    idxs.sort_by(|&a, &b| servers[a].id.cmp(&servers[b].id));
    for i in idxs {
        let s = &servers[i];
        s.id.hash(&mut h);
        s.label.hash(&mut h);
        s.state.as_str().hash(&mut h);
        s.enabled.hash(&mut h);
        // GW-C05 : hasher le contenu réel (noms + descriptions d'outils et
        // liste triée des outils désactivés), pas uniquement les longueurs.
        s.tools.len().hash(&mut h);
        for t in &s.tools {
            t.name.hash(&mut h);
            t.desc.hash(&mut h);
        }
        let mut dis: Vec<&str> = s.tools_disabled.iter().map(String::as_str).collect();
        dis.sort_unstable();
        dis.hash(&mut h);
    }
    h.finish()
}

// ---------- construction du serveur MCP ----------

/// Échec d'une action : le dispatcher de l'UI répond `{ok:false,error}` —
/// traduit en `ToolError` classifié (`invalid_input`, message lisible).
fn do_action(state: &Arc<AppState>, req: Value) -> Result<Value, ToolError> {
    let v = manage::handle_action(state, &req.to_string());
    match v.get("ok").and_then(Value::as_bool) {
        Some(true) => {
            // la surface détectée vient de changer → snapshot à jour tout de
            // suite (les ressources reflètent le nouveau serveur sans attendre
            // le thread de fond)
            refresh(state);
            Ok(v)
        }
        _ => {
            let msg = v
                .get("error")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| format!("échec de l'action : {v}"));
            Err(ToolError::invalid_input(msg))
        }
    }
}

/// Les arguments validés de l'outil deviennent le corps de `/api/action` :
/// mêmes clés, mêmes sémantiques que la page UI.
///
/// **Liste blanche** (audit 02-gateway constat 2) : seuls les champs
/// déclarés dans le schéma du tool sont transmis au dispatcher — un
/// argument inconnu ne passe jamais (le schéma strict le refuse en
/// `-32602` AVANT le handler ; la liste blanche referme le pare-feu au
/// point de passage unique). L'action est posée **en dernier** : fixée
/// par le tool, elle ne peut jamais être écrasée par un argument client.
fn action_req(action: &str, args: &Value, champs: &[&str]) -> Value {
    let mut req = serde_json::Map::new();
    if let Some(map) = args.as_object() {
        for champ in champs {
            if let Some(v) = map.get(*champ) {
                req.insert((*champ).to_string(), v.clone());
            }
        }
    }
    req.insert("action".into(), json!(action));
    Value::Object(req)
}

fn read_only(title: &'static str) -> ToolAnnotations {
    ToolAnnotations::new().title(title).read_only(true)
}

fn modifies(title: &'static str) -> ToolAnnotations {
    ToolAnnotations::new().title(title)
}

fn destructive(title: &'static str) -> ToolAnnotations {
    ToolAnnotations::new().title(title).destructive(true)
}

/// Construit un instantané complet du gateway : outils de supervision
/// (statiques, données lues en direct) + ressources par serveur détecté.
fn build_builder(state: &Arc<AppState>) -> ServerBuilder {
    // Profil legacy 2025-11-25 assumé : les clients MCP actuels (Claude
    // Desktop, Cursor, Claude Code) font `initialize` sans `_meta` — le profil
    // strict 2026-07-28 les refuserait ; le passage au moderne se tranche au M2.
    let builder = ServerBuilder::new("mcp-control", env!("CARGO_PKG_VERSION"))
        .protocol_profile(ProtocolProfile::Legacy)
        .on_call({
            let st = Arc::clone(state);
            move |ev| {
                // une ligne par message dispatché : le journal de l'UI raconte
                // aussi ce que font les clients MCP (audit trail gratuit)
                manage::add_log(
                    &st,
                    "info",
                    &format!(
                        "[gateway] {} {} → {:?} en {} ms",
                        ev.method,
                        ev.name.unwrap_or("-"),
                        ev.status,
                        ev.duration.as_millis()
                    ),
                );
            }
        });
    let builder = read_tools(builder, state);
    let builder = action_tools(builder, state);
    let builder = proxy_tools(builder, state);
    // C2 : le droit de CHAQUE outil (docs/auth.md §4). Posé ici, après tous les
    // enregistrements, pour qu'un outil ajouté sans droit tombe sous le test de
    // couverture (noms de `tools/list` ⊂ noms de TOOL_RIGHTS) — et pour que
    // l'échec fermé de la lib s'applique à toute la surface.
    let builder = with_rights(builder);
    dynamic_resources(builder, state)
}

/// Pose les 30 déclarations de droit sur le builder.
fn with_rights(mut b: ServerBuilder) -> ServerBuilder {
    for (tool, right) in TOOL_RIGHTS {
        b = b.require_right(tool, right);
    }
    b
}

/// Le gateway **du moteur** : la surface ci-dessus plus le vérificateur de
/// signature (contrat C7). C'est le seul constructeur utilisé par `install` et
/// `refresh` : sans vérificateur, la lib retombe sur son chemin historique
/// (autorisation inactive) — un moteur ne doit jamais partir ainsi.
///
/// Lot M3 : la **confirmation humaine** (contrat C5, `docs/auth.md` §5) est
/// posée ici, avec le journal des décisions d'autorisation (contrat C4). Les
/// trois vont ensemble : `require_approval` sans politique est un échec fermé
/// côté lib, et une politique sans `on_auth_decision` ne laisse aucune trace.
fn build_builder_guarded(state: &Arc<AppState>) -> ServerBuilder {
    let b = build_builder(state).verifier(verifier_for(state));
    let b = with_approval(b, state);
    let st = Arc::clone(state);
    b.on_auth_decision(move |ev| crate::auth::confirm::note_decision(&st, ev))
}

/// Les 10 outils `execution` passent par la confirmation humaine (§5 : « les
/// dix outils `execution`, sans exception »). Aucun autre outil n'est confirmé :
/// `stop_server` et `remove_server` sont destructifs mais ne lancent rien.
///
/// La politique reçoit les arguments **après validation et injection des
/// défauts** (contrat C5) : ce qui est approuvé est exactement ce qui s'exécute.
fn with_approval(mut b: ServerBuilder, state: &Arc<AppState>) -> ServerBuilder {
    for (tool, right) in TOOL_RIGHTS {
        if right == crate::auth::RIGHT_EXECUTION {
            b = b.require_approval(tool);
        }
    }
    b.approval_policy(Arc::new(crate::auth::confirm::Policy {
        state: Arc::clone(state),
    }))
}

// ---------- outils de lecture (l'état est lu EN DIRECT à chaque appel) ----------

fn read_tools(b: ServerBuilder, state: &Arc<AppState>) -> ServerBuilder {
    // list_servers : le miroir de l'écran principal.
    let b = b
        .annotate("list_servers", read_only("Lister les serveurs"))
        .tool_typed(
            "list_servers",
            "Liste tous les serveurs MCP supervisés avec leur état fin (UP répond au \
             handshake MCP, PORT-ONLY port ouvert mais pas MCP, DOWN port fermé, \
             DISABLED en pause), leurs badges (langage/transport/framework) et les \
             compteurs globaux. C'est le premier outil à appeler.",
            zod::object()
                .opt(
                    "state",
                    zod::describe(
                        "filtre d'état : up, down, port_only ou disabled",
                        zod::enumeration(&["up", "down", "port_only", "disabled"]),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let want_owned = args.get("state").and_then(Value::as_str).map(|w| {
                        let u = w.to_ascii_uppercase();
                        if u == "PORT_ONLY" {
                            "PORT-ONLY".to_string()
                        } else {
                            u
                        }
                    });
                    Ok(manage::servers_summary_json(&st, want_owned.as_deref()))
                }
            },
        );
    // server_detail : le panneau de détail de l'UI.
    let b = b
        .annotate("server_detail", read_only("Détail d'un serveur"))
        .tool_typed(
            "server_detail",
            "Détail complet d'un serveur supervisé : état, erreur éventuelle, \
             latence, version, protocol, framework détecté, pid, commande de \
             lancement et liste de ses outils (avec l'indicateur disabled).",
            zod::object()
                .field(
                    "id",
                    zod::describe(
                        "identifiant du serveur (voir list_servers)",
                        zod::string().min(1),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let id = args["id"].as_str().unwrap_or_default().to_string();
                    let detail = manage::detail_json(&st, &id);
                    if detail.get("error").is_some() {
                        return Err(ToolError::invalid_input(
                            detail["error"]
                                .as_str()
                                .unwrap_or("serveur inconnu")
                                .to_string(),
                        ));
                    }
                    Ok(detail)
                }
            },
        );
    // list_server_tools : le catalogue d'outils d'un serveur détecté.
    let b = b
        .annotate("list_server_tools", read_only("Outils d'un serveur"))
        .tool_typed(
            "list_server_tools",
            "Liste les outils (tools) annoncés par un serveur détecté, avec leur \
             description et l'indicateur disabled (interrupteur par outil de l'UI). \
             Le proxy d'appel est call_server_tool.",
            zod::object()
                .field(
                    "server",
                    zod::describe(
                        "identifiant du serveur (voir list_servers)",
                        zod::string().min(1),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let id = args["server"].as_str().unwrap_or_default();
                    let servers = lockv(&st.servers);
                    let Some(s) = servers.iter().find(|s| s.id == id) else {
                        return Err(ToolError::invalid_input(format!("serveur inconnu : {id}")));
                    };
                    Ok(json!({
                        "server": s.id,
                        "label": s.label,
                        "state": s.state.as_str(),
                        "framework": s.framework,
                        "tools": s.tools.iter().map(|t| {
                            let mut obj = json!({
                                "name": t.name,
                                "description": t.desc,
                                "disabled": s.tools_disabled.contains(&t.name),
                            });
                            if let Some(ref schema) = t.input_schema {
                                obj["inputSchema"] = schema.clone();
                            }
                            obj
                        }).collect::<Vec<_>>(),
                    }))
                }
            },
        );
    // journal : la barre « Journal » de l'UI.
    let b = b
        .annotate("journal", read_only("Journal de la console"))
        .tool_typed(
            "journal",
            "Dernières entrées du journal de la console (détections, actions, \
             crashs, relances, activité gateway). Ordre : plus récent d'abord.",
            zod::object()
                .opt(
                    "limit",
                    zod::describe(
                        "nombre d'entrées (1..500, défaut 40)",
                        zod::integer().min(1).max(500),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let limit = args
                        .get("limit")
                        .and_then(Value::as_i64)
                        .unwrap_or(40)
                        .clamp(1, 500) as usize;
                    let log = lockv(&st.log);
                    let entries: Vec<Value> = log
                        .iter()
                        .rev()
                        .take(limit)
                        .map(|e| json!({"ts": e.ts, "level": e.level, "msg": e.msg}))
                        .collect();
                    Ok(json!({ "entries": entries }))
                }
            },
        );
    // runtime_history : l'historique crashs/relances/backoff.
    b.annotate("runtime_history", read_only("Historique runtime"))
        .tool(
            "runtime_history",
            "Historique runtime de supervision : crashs, redémarrages, échecs de \
             démarrage et backoff d'autoboot par serveur.",
            {
                let st = Arc::clone(state);
                move |_args| Ok(manage::runtime_json(&st))
            },
        )
        .annotate("list_peers", read_only("Pairs du LAN"))
        .tool(
            "list_peers",
            "Autres instances MCP Control détectées sur le réseau local et les \
             serveurs qu'elles annoncent.",
            {
                let st = Arc::clone(state);
                move |_args| {
                    Ok(manage::peers_json(&st))
                }
            },
        )
        .annotate("store_catalog", read_only("Catalogue boutique"))
        .tool_typed(
            "store_catalog",
            "Catalogue de la boutique : serveurs MCP prêts à installer en un clic \
             (install_store_server), filtrables par mot-clé (id, nom, description, \
             catégorie).",
            zod::object().opt(
                "query",
                zod::describe(
                    "filtre plein texte sur id/nom/description/catégorie",
                    zod::string().min(1),
                ),
            )
            .strict(),
            {
                move |args| {
                    let all = manage::store_json();
                    let query = args
                        .get("query")
                        .and_then(Value::as_str)
                        .map(str::to_ascii_lowercase);
                    let items = match (&query, all.as_array()) {
                        (Some(q), Some(arr)) => Value::Array(
                            arr.iter()
                                .filter(|it| {
                                    let hay = format!(
                                        "{} {} {} {}",
                                        it["id"], it["name"], it["desc"], it["cat"]
                                    )
                                    .to_ascii_lowercase();
                                    hay.contains(q.as_str())
                                })
                                .cloned()
                                .collect(),
                        ),
                        _ => all,
                    };
                    Ok(json!({ "count": items.as_array().map(Vec::len).unwrap_or(0), "items": items }))
                }
            },
        )
        .annotate("list_frameworks", read_only("Frameworks reconnus"))
        .tool(
            "list_frameworks",
            "Les frameworks de serveurs MCP reconnus par la détection (badge de \
             chaque ligne) : id, libellé, langage.",
            move |_args| {
                let arr: Vec<Value> = crate::frameworks::FRAMEWORKS
                    .iter()
                    .map(|f| json!({"id": f.id, "label": f.label, "lang": f.lang}))
                    .collect();
                Ok(json!({ "count": arr.len(), "frameworks": arr }))
            },
        )
        .annotate("get_settings", read_only("Réglages (lecture)"))
        .tool(
            "get_settings",
            "Réglages non sensibles de la console : ports, bind, plage de scan, \
             refresh, réseau. Le code d'accès API n'est JAMAIS exposé — les \
             réglages d'accès se modifient uniquement dans l'UI.",
            {
                let st = Arc::clone(state);
                move |_args| {
                    let s = lockv(&st.settings);
                    Ok(json!({
                        "refresh_secs": s.refresh_secs,
                        "ui_port": s.ui_port,
                        "ui_bind": s.ui_bind,
                        "scan_from": s.scan_from,
                        "scan_to": s.scan_to,
                        "network_enabled": s.network_enabled,
                        "autostart": s.autostart,
                        "ssh_hosts": s.ssh_hosts.iter().map(|h| json!({"ip": h.ip, "user": h.user})).collect::<Vec<_>>(),
                        "server_order": s.server_order,
                    }))
                }
            },
        )
}

// ---------- outils d'action (chaque bouton de l'UI a son outil) ----------
//
// Tous adossés au dispatcher UI (manage::handle_action) : la validation, le
// journal et les effets sont EXACTEMENT ceux des boutons — une seule
// sémantique à tester (la suite E2E couvre déjà le contrat de chaque action).

fn action_tools(b: ServerBuilder, state: &Arc<AppState>) -> ServerBuilder {
    let act = |st: &Arc<AppState>, action: &'static str| {
        let st = Arc::clone(st);
        move |_args: &Value| do_action(&st, json!({ "action": action }))
    };
    // `champs` = la liste blanche du tool (ses champs déclarés) : seuls eux
    // atteignent le dispatcher, jamais une clé injectée (`action`, `id`,
    // `refresh_secs`… cf. audit 02-gateway constat 2).
    let act_id = |st: &Arc<AppState>, action: &'static str, champs: &'static [&'static str]| {
        let st = Arc::clone(st);
        move |args: &Value| {
            let mut req = action_req(action, args, champs);
            // l'id est réaffirmé après la liste blanche : clé racine du
            // dispatcher, il ne peut pointer que le serveur visé par le tool
            req["id"] = args["id"].clone();
            do_action(&st, req)
        }
    };

    let b = b
        .annotate("refresh", modifies("Rafraîchir"))
        .tool(
            "refresh",
            "Re-sonde tous les serveurs et relance la recherche des nouveaux \
             (équivalent du bouton ⟳) : rafraîchit les états, latences et \
             catalogue d'outils de chaque serveur.",
            {
                let st = Arc::clone(state);
                move |_args| {
                    // ⟳ de l'UI (refreshAll) : re-sonde de TOUS les serveurs
                    // (poll_all — pool non bloquant, les serveurs encore en
                    // sonde sont sautés) PUIS recherche des nouveaux (action
                    // discover = scan_listening). Régression lot A : l'ancien
                    // handler envoyait {"action":"refresh"} sans id — le
                    // dispatcher exige un id → « id manquant » à chaque appel.
                    // Rafraîchissement manuel explicite : invalide le cache
                    // tools/list avant de relancer le pool.
                    manage::invalidate_tools_cache(&st);
                    manage::poll_all(&st);
                    do_action(&st, json!({ "action": "discover" }))
                }
            },
        )
        .annotate("scan_ports", modifies("Scan de ports"))
        .tool_typed(
            "scan_ports",
            "Cherche des serveurs MCP sur une plage de ports locaux (défaut : la \
             plage réglée dans l'app). Synchronique : rend quand le scan est fini.",
            zod::object()
                .opt("from", zod::integer().min(1).max(65535))
                .opt("to", zod::integer().min(1).max(65535))
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let mut req = action_req("scan", args, &["from", "to"]);
                    req["from"] = args.get("from").cloned().unwrap_or(Value::Null);
                    req["to"] = args.get("to").cloned().unwrap_or(Value::Null);
                    do_action(&st, req)
                }
            },
        )
        .annotate("scan_network", modifies("Scan réseau"))
        .tool_typed(
            "scan_network",
            "Cherche des serveurs MCP sur les autres machines du réseau local \
             (plage d'IP, ports connus). Synchronique : les détections arrivent \
             dans le journal.",
            zod::object()
                .opt("from", zod::integer().min(1).max(65535))
                .opt("to", zod::integer().min(1).max(65535))
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let mut req = action_req("scan_network", args, &["from", "to"]);
                    req["from"] = args.get("from").cloned().unwrap_or(Value::Null);
                    req["to"] = args.get("to").cloned().unwrap_or(Value::Null);
                    do_action(&st, req)
                }
            },
        )
        .annotate("discover_peers", modifies("Découvrir les pairs"))
        .tool(
            "discover_peers",
            "Redécouvre les autres instances MCP Control du LAN (preuve de pair \
             HMAC) et importe leurs annonces.",
            act(state, "discover_peers"),
        )
        .annotate("check_update", read_only("Vérifier les mises à jour"))
        .tool(
            "check_update",
            "Vérifie maintenant la dernière release publiée sur GitHub (bouton \
             « Vérifier » des réglages).",
            {
                let st = Arc::clone(state);
                move |_args| {
                    // pas un bouton du dispatcher : lecture + badge, sans ok
                    manage::check_update(&st);
                    let latest = lockv(&st.update_latest).clone();
                    Ok(json!({
                        "installed": env!("CARGO_PKG_VERSION"),
                        "latest": latest,
                        "update_available": latest.is_some(),
                    }))
                }
            },
        )
        .annotate("add_server", modifies("Ajouter un serveur"))
        .tool_typed(
            "add_server",
            "Ajoute un serveur à la supervision (bouton « + Ajouter ») : HTTP \
             (port + chemin, machine locale ou LAN) ou stdio (programme + args). \
             Rend l'identifiant du nouveau serveur.",
            zod::object()
                .field(
                    "transport",
                    zod::describe("type de transport", zod::enumeration(&["http", "stdio"])),
                )
                .opt("label", zod::string())
                .opt(
                    "port",
                    zod::describe(
                        "port HTTP (requis pour http)",
                        zod::integer().min(1).max(65535),
                    ),
                )
                .opt(
                    "host",
                    zod::describe("hôte HTTP (défaut : cette machine)", zod::string()),
                )
                .opt(
                    "path",
                    zod::describe("chemin MCP (défaut /mcp)", zod::string()),
                )
                .opt(
                    "via_ssh",
                    zod::describe(
                        "true pour sonder et piloter ce serveur HTTP via SSH",
                        zod::boolean(),
                    ),
                )
                .opt(
                    "program",
                    zod::describe(
                        "programme stdio (requis pour stdio, ex. node)",
                        zod::string(),
                    ),
                )
                .opt(
                    "args",
                    zod::describe("arguments du programme stdio", zod::array(zod::string())),
                )
                .opt("workdir", zod::string())
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    do_action(
                        &st,
                        action_req(
                            "add",
                            args,
                            &[
                                "transport",
                                "label",
                                "port",
                                "host",
                                "path",
                                "via_ssh",
                                "program",
                                "args",
                                "workdir",
                            ],
                        ),
                    )
                }
            },
        )
        .annotate("remove_server", destructive("Supprimer un serveur"))
        .tool_typed(
            "remove_server",
            "Retire un serveur de la liste. `durable=true` l'empêche aussi d'être \
             réinjecté au boot (équivalent « Retirer durablement »).",
            zod::object()
                .field(
                    "id",
                    zod::describe("identifiant du serveur", zod::string().min(1)),
                )
                .opt("durable", zod::boolean())
                .strict(),
            act_id(state, "remove", &["id", "durable"]),
        )
        .annotate("toggle_server", modifies("Allumer / éteindre"))
        .tool_typed(
            "toggle_server",
            "Interrupteur ON/OFF d'un serveur : ON = supervisé et démarrable \
             (relance le process stdio s'il en a un), OFF = désactivé (sonde \
             arrêtée, process tué).",
            zod::object().field("id", zod::string().min(1)).strict(),
            act_id(state, "toggle", &["id"]),
        )
        .annotate("start_server", modifies("Démarrer"))
        .tool_typed(
            "start_server",
            "Démarre le programme d'un serveur (bouton ▶, stdio ou commande de \
             lancement connue).",
            zod::object().field("id", zod::string().min(1)).strict(),
            act_id(state, "start", &["id"]),
        )
        .annotate("stop_server", destructive("Arrêter"))
        .tool_typed(
            "stop_server",
            "Arrête le programme d'un serveur (bouton ■ : tue le process stdio / \
             le process du port).",
            zod::object().field("id", zod::string().min(1)).strict(),
            act_id(state, "kill", &["id"]),
        )
        .annotate("set_start_command", modifies("Commande de lancement"))
        .tool_typed(
            "set_start_command",
            "Définit (ou retire avec program=null) la commande de lancement d'un \
             serveur : ce qui est exécuté par start_server et à l'autoboot.",
            zod::object()
                .field("id", zod::string().min(1))
                // nullable (audit 02-gateway constat 5) : la description promet
                // « retire avec program=null » — null passe la validation ; le
                // retrait lui-même appartient au dispatcher (manage/actions/)
                .opt("program", zod::nullable(zod::string()))
                .opt("args", zod::array(zod::string()))
                .opt("workdir", zod::string())
                .strict(),
            act_id(
                state,
                "set_start_cmd",
                &["id", "program", "args", "workdir"],
            ),
        )
        .annotate("set_host", modifies("Re-host"))
        .tool_typed(
            "set_host",
            "Change la machine (IP ou hostname) d'un serveur HTTP — re-host sans \
             réimporter. Refusé sur un serveur stdio (toujours local).",
            zod::object()
                .field("id", zod::string().min(1))
                .field("host", zod::string().min(1))
                .strict(),
            act_id(state, "set_host", &["id", "host"]),
        )
        .annotate("toggle_tool", modifies("Couper / rétablir un outil"))
        .tool_typed(
            "toggle_tool",
            "Interrupteur par outil d'un serveur (panneau détail de l'UI) : un \
             outil coupé est exclu du proxy call_server_tool.",
            zod::object()
                .field("id", zod::string().min(1))
                .field("tool", zod::string().min(1))
                .strict(),
            act_id(state, "toggle_tool", &["id", "tool"]),
        )
        .annotate("set_auto_restart", modifies("Autoboot du serveur"))
        .tool_typed(
            "set_auto_restart",
            "Active/désactive la relance automatique d'un serveur au boot de \
             l'app et après un crash (bouton ⚡ de la ligne).",
            zod::object()
                .field("id", zod::string().min(1))
                .field("enabled", zod::boolean())
                .strict(),
            act_id(state, "set_auto_restart", &["id", "enabled"]),
        )
        .annotate("reorder_servers", modifies("Réordonner"))
        .tool_typed(
            "reorder_servers",
            "Réordonne la liste (glisser-déposer) : ids dans le nouvel ordre \
             (ordre d'affichage ET priorité de sondage).",
            zod::object()
                .field(
                    "ids",
                    zod::describe(
                        "ids des serveurs dans le nouvel ordre",
                        zod::array(zod::string().min(1)),
                    ),
                )
                .strict(),
            act_id(state, "reorder", &["ids"]),
        )
        .annotate("import_config", modifies("Importer une config MCP"))
        .tool_typed(
            "import_config",
            "Importe des serveurs depuis une configuration MCP existante (texte \
             JSON : config Claude/Cursor, mcpServers…) — même parseur que le \
             bouton « Importer » de l'UI.",
            zod::object()
                .field(
                    "text",
                    zod::describe(
                        "contenu JSON de la configuration à importer",
                        zod::string().min(2),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let mut req = action_req("import_mcp", args, &["text"]);
                    req["text"] = args["text"].clone();
                    do_action(&st, req)
                }
            },
        )
        .annotate(
            "install_store_server",
            modifies("Installer depuis la boutique"),
        )
        .tool_typed(
            "install_store_server",
            "Installe un serveur du catalogue boutique en un clic (id du \
             catalogue, voir store_catalog). `env` fournit les variables \
             d'environnement du process lancé (jetons d'API) — les valeurs ne \
             sont jamais renvoyées par la suite (noms seuls dans l'API).",
            zod::object()
                .field(
                    "id",
                    zod::describe("id du catalogue boutique", zod::string().min(1)),
                )
                .opt(
                    "args",
                    zod::describe(
                        "surcharges d'arguments (ex. dossier du serveur Filesystem)",
                        zod::array(zod::string()),
                    ),
                )
                .opt(
                    "env",
                    zod::describe(
                        "variables d'environnement du process (ex. GITHUB_TOKEN) — \
                         valeurs jamais renvoyées par la suite",
                        zod::record(zod::string()),
                    ),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    do_action(
                        &st,
                        action_req("install_store", args, &["id", "args", "env"]),
                    )
                }
            },
        )
        .annotate("ssh_save", modifies("Enregistrer une machine"))
        .tool_typed(
            "ssh_save",
            "Enregistre une machine distante (IP + utilisateur SSH, auth par clé) \
             pour la découverte de ses serveurs et l'amorçage CLI.",
            zod::object()
                .field("ip", zod::string().min(1))
                .field("user", zod::string().min(1))
                .opt("port", zod::integer().min(1).max(65535))
                .opt("identity_file", zod::string())
                .opt("auto_install_cli", zod::boolean())
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    do_action(
                        &st,
                        action_req(
                            "ssh_save",
                            args,
                            &["ip", "user", "port", "identity_file", "auto_install_cli"],
                        ),
                    )
                }
            },
        )
        .annotate("ssh_forget", modifies("Oublier une machine"))
        .tool_typed(
            "ssh_forget",
            "Retire une machine distante enregistrée.",
            zod::object().field("ip", zod::string().min(1)).strict(),
            {
                let st = Arc::clone(state);
                move |args| do_action(&st, action_req("ssh_forget", args, &["ip"]))
            },
        )
        .annotate(
            "ssh_discover",
            modifies("Découvrir les serveurs d'une machine"),
        )
        .tool_typed(
            "ssh_discover",
            "Va chercher les serveurs MCP d'une machine distante enregistrée (via \
             SSH). Sans ip : interroge toutes les machines enregistrées.",
            zod::object().opt("ip", zod::string()).strict(),
            {
                let st = Arc::clone(state);
                move |args| do_action(&st, action_req("ssh_discover", args, &["ip"]))
            },
        );

    b
}

// ---------- gateway : proxy vers les serveurs détectés ----------

#[derive(Debug, PartialEq, Eq)]
enum ProxyTarget {
    Http {
        host: String,
        port: u16,
        path: String,
        tls: bool,
        headers: Vec<(String, String)>,
    },
    Ssh {
        host: String,
        port: u16,
        path: String,
        tls: bool,
        headers: Vec<(String, String)>,
    },
    Stdio,
}

/// Résout la cible proxy d'un serveur — pur et testé. `Err` = motif clair
/// pour le client MCP.
fn proxy_target(s: &crate::types::Server) -> Result<ProxyTarget, ToolError> {
    if !s.enabled {
        return Err(ToolError::invalid_input(format!(
            "serveur '{}' en pause (DISABLED) — toggle_server pour le réactiver",
            s.id
        )));
    }
    if s.state != SState::Up {
        if crate::auth::net::is_server_locked(s) {
            return Err(ToolError::invalid_input(format!(
                "serveur '{}' joignable mais verrouillé (401 Signature LiteMCP) : \
                 appairer d'abord MCP Control avec l'action locale server_pair",
                s.id
            )));
        }
        return Err(ToolError::invalid_input(format!(
            "serveur '{}' à l'état {} : seul un serveur UP répond au proxy \
             (start_server pour le démarrer, refresh pour re-sonder)",
            s.id,
            s.state.as_str()
        )));
    }
    if s.via_ssh {
        return match &s.transport {
            Transport::Http {
                host,
                port,
                path,
                tls,
                headers,
            } => {
                let Some(h) = host
                    .as_deref()
                    .or_else(|| {
                        s.bound_host
                            .as_deref()
                            .filter(|b| !crate::is_loopback_bind(b))
                    })
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                    .map(str::to_string)
                else {
                    return Err(ToolError::invalid_input(
                        "serveur SSH sans hôte distant configuré",
                    ));
                };
                Ok(ProxyTarget::Ssh {
                    host: h,
                    port: *port,
                    path: path.clone(),
                    tls: *tls,
                    headers: headers.clone(),
                })
            }
            Transport::Stdio { .. } => Err(ToolError::invalid_input(
                "serveur stdio distant : passer par un hôte HTTP via SSH",
            )),
        };
    }
    match &s.transport {
        Transport::Stdio { .. } => Ok(ProxyTarget::Stdio),
        Transport::Http {
            host,
            port,
            path,
            tls,
            headers,
        } => {
            // bound_host = le host qui a réellement répondu à la dernière sonde
            // (::1 vs 127.0.0.1, IP LAN) : on appelle ce qui marche, pas ce
            // qui est écrit dans la config
            let h = s
                .bound_host
                .clone()
                .or_else(|| host.clone())
                .unwrap_or_else(|| "127.0.0.1".to_string());
            Ok(ProxyTarget::Http {
                host: h,
                port: *port,
                path: path.clone(),
                tls: *tls,
                headers: headers.clone(),
            })
        }
    }
}

fn proxy_tools(b: ServerBuilder, state: &Arc<AppState>) -> ServerBuilder {
    let b = b
        .annotate("call_server_tool", modifies("Appeler un outil détecté"))
        .tool_typed(
            "call_server_tool",
            "Gateway : appelle un outil (tools/call) sur un serveur MCP détecté \
             par la console (HTTP ou stdio en mode hybride) et renvoie sa réponse \
             complète (content + structuredContent de l'upstream). Un outil coupé \
             dans l'UI (toggle_tool) est refusé.",
            zod::object()
                .field(
                    "server",
                    zod::describe(
                        "identifiant du serveur détecté (voir list_servers)",
                        zod::string().min(1),
                    ),
                )
                .field(
                    "tool",
                    zod::describe("nom de l'outil distant", zod::string().min(1)),
                )
                .opt(
                    "arguments",
                    zod::describe("arguments de l'outil distant", zod::object()),
                )
                .strict(),
            {
                let st = Arc::clone(state);
                move |args| {
                    let id = args["server"].as_str().unwrap_or_default();
                    let tool = args["tool"].as_str().unwrap_or_default();
                    let arguments = args.get("arguments").cloned().unwrap_or(json!({}));
                    crate::auth::net::set_config_path(&st.config_path);
                    let (target, protocol) = {
                        let servers = lockv(&st.servers);
                        let Some(s) = servers.iter().find(|s| s.id == id) else {
                            return Err(ToolError::invalid_input(format!(
                                "serveur inconnu : {id}"
                            )));
                        };
                        if s.tools_disabled.iter().any(|t| t == tool) {
                            return Err(ToolError::invalid_input(format!(
                                "outil '{tool}' coupé pour ce serveur dans l'UI \
                                 (toggle_tool pour le rétablir)"
                            )));
                        }
                        let target = proxy_target(s)?;
                        (target, s.protocol.clone())
                    };
                    // Contrat C1 (`docs/auth.md` §8.2) : journaliser le vrai client
                    // appelant et non le proxy.
                    let appelant = litemcp::auth::current()
                        .map(|ctx| ctx.client().to_string())
                        .unwrap_or_else(|| "local".to_string());
                    manage::add_log(
                        &st,
                        "info",
                        &format!("[proxy] call_server_tool {id}.{tool} (client {appelant})"),
                    );
                    match target {
                        ProxyTarget::Stdio => {
                            let rpc = {
                                let children = lockv(&st.children);
                                match children.get(id) {
                                    Some(h) => {
                                        let alive = h.exit.lock().is_ok_and(|g| g.is_none());
                                        if !alive {
                                            return Err(ToolError::upstream(format!(
                                                "serveur stdio '{id}' arrêté — relancez ou sondez le serveur"
                                            )));
                                        }
                                        h.rpc.clone()
                                    }
                                    None => None,
                                }
                            };
                            let Some(rpc) = rpc else {
                                return Err(ToolError::upstream(format!(
                                    "canal stdio non prêt pour '{id}' — démarrez ou sondez le serveur"
                                )));
                            };
                            match probe::call_stdio_tool(&rpc, tool, arguments, PROXY_TIMEOUT_MS) {
                                Ok((result, _ms)) => Ok(result),
                                Err(e) => Err(ToolError::upstream(format!(
                                    "appel stdio de '{tool}' sur '{id}' : {e}"
                                ))),
                            }
                        }
                        ProxyTarget::Http {
                            host,
                            port,
                            path,
                            tls,
                            headers,
                        } => {
                            let _ = PROXY_RPC_ID.fetch_add(1, Ordering::Relaxed);
                            match probe::call_http_tool_with_opts(
                                &host,
                                port,
                                &path,
                                protocol.as_deref(),
                                tool,
                                arguments,
                                PROXY_TIMEOUT_MS,
                                tls,
                                &headers,
                            ) {
                                Ok((result, _ms)) => {
                                    // transparence : le résultat du serveur distant
                                    // (CallToolResult upstream) est rendu tel quel —
                                    // un isError distant reste visible par le client
                                    Ok(result)
                                }
                                Err(e) => Err(ToolError::upstream(format!(
                                    "appel de '{tool}' sur '{id}' ({host}:{port}{path}) : {e}"
                                ))),
                            }
                        }
                        ProxyTarget::Ssh {
                            host,
                            port,
                            path,
                            tls,
                            headers,
                        } => {
                            let sh_opt = lockv(&st.settings)
                                .ssh_hosts
                                .iter()
                                .find(|h| h.ip == host)
                                .cloned();
                            let Some(sh) = sh_opt else {
                                return Err(ToolError::invalid_input(format!(
                                    "machine SSH '{host}' non enregistrée — utiliser ssh_save"
                                )));
                            };
                            let target = probe::SshTarget::from_host(&sh);
                            match probe::ssh_call_tool_opts(
                                &target,
                                port,
                                &path,
                                protocol.as_deref(),
                                tool,
                                arguments,
                                (PROXY_TIMEOUT_MS / 1000).max(5),
                                tls,
                                &headers,
                            ) {
                                Ok((result, _ms)) => Ok(result),
                                Err(e) => Err(ToolError::upstream(format!(
                                    "appel SSH de '{tool}' sur '{id}' ({host}:{port}{path}) : {e}"
                                ))),
                            }
                        }
                    }
                }
            },
        );
    b
}

// ---------- ressources dynamiques (une par serveur détecté) ----------

fn dynamic_resources(b: ServerBuilder, state: &Arc<AppState>) -> ServerBuilder {
    let mut b = b
        .resource(
            "mcp-control://servers",
            "Serveurs supervisés",
            "Aperçu complet : chaque serveur, son état, ses compteurs — le même JSON que l'écran.",
            {
                let st = Arc::clone(state);
                move || {
                    let full = manage::state_json(&st);
                    let doc = json!({
                        "stats": full["stats"],
                        "lan_ok": full["lan_ok"],
                        "servers": full["servers"],
                    });
                    Ok(ResourceContents {
                        uri: "mcp-control://servers".to_string(),
                        mime_type: Some("application/json".to_string()),
                        text: serde_json::to_string(&doc).unwrap_or_default(),
                    })
                }
            },
        )
        // Ressources : droit `lecture` explicite (C2). La table §4 ne parle que
        // des 30 outils, mais sans déclaration la lib les rend invisibles à
        // TOUT client authentifié (échec fermé) : les quatre ressources sont
        // des vues en lecture, elles exigent `lecture`.
        .require_resource_right("mcp-control://servers", "lecture")
        .resource(
            "mcp-control://journal",
            "Journal",
            "Dernières entrées du journal de la console.",
            {
                let st = Arc::clone(state);
                move || {
                    let log = lockv(&st.log);
                    let mut text = String::new();
                    for e in log.iter().rev().take(80) {
                        text.push_str(&format!(
                            "[{}] {} {}\n",
                            crate::types::iso_utc(e.ts),
                            e.level,
                            e.msg
                        ));
                    }
                    Ok(ResourceContents {
                        uri: "mcp-control://journal".to_string(),
                        mime_type: Some("text/plain; charset=utf-8".to_string()),
                        text,
                    })
                }
            },
        )
        .require_resource_right("mcp-control://journal", "lecture")
        .resource(
            "mcp-control://settings",
            "Réglages",
            "Réglages non sensibles de la console (jamais le code d'accès).",
            {
                let st = Arc::clone(state);
                move || {
                    let s = lockv(&st.settings);
                    let doc = json!({
                        "refresh_secs": s.refresh_secs,
                        "ui_port": s.ui_port,
                        "ui_bind": s.ui_bind,
                        "scan_from": s.scan_from,
                        "scan_to": s.scan_to,
                        "network_enabled": s.network_enabled,
                        "autostart": s.autostart,
                    });
                    Ok(ResourceContents {
                        uri: "mcp-control://settings".to_string(),
                        mime_type: Some("application/json".to_string()),
                        text: serde_json::to_string(&doc).unwrap_or_default(),
                    })
                }
            },
        )
        .require_resource_right("mcp-control://settings", "lecture")
        .resource(
            "mcp-control://swarm",
            "Swarm-control",
            "Instances Swarm-control et agents MCP résidents détectés dans MCP Control.",
            {
                let st = Arc::clone(state);
                move || {
                    let full = manage::state_json(&st);
                    let swarm_servers: Vec<Value> = full["servers"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter(|s| s.get("swarm_kind").and_then(Value::as_str).is_some())
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    let anns: Vec<Value> = manage::litemcp_announcements(&st)["announcements"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter(|a| a.get("swarm_kind").and_then(Value::as_str).is_some())
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    let doc = json!({
                        "swarm_stats": full["swarm_stats"],
                        "servers": swarm_servers,
                        "announcements": anns,
                        "recent_jobs": crate::swarm::jobs::list_jobs(&st),
                    });
                    Ok(ResourceContents {
                        uri: "mcp-control://swarm".to_string(),
                        mime_type: Some("application/json".to_string()),
                        text: serde_json::to_string(&doc).unwrap_or_default(),
                    })
                }
            },
        )
        .require_resource_right("mcp-control://swarm", "lecture");
    // une ressource par serveur DÉTECTÉ : le snapshot est reconstruit quand
    // l'empreinte de détection change (cf. fingerprint/refresh)
    let ids: Vec<(String, String)> = {
        let servers = lockv(&state.servers);
        servers
            .iter()
            .map(|s| (s.id.clone(), s.label.clone()))
            .collect()
    };
    for (id, label) in ids {
        let st = Arc::clone(state);
        let uri = format!("mcp-control://server/{id}");
        let name = format!("Serveur {label}");
        let uri_in = uri.clone();
        let id_in = id.clone();
        b = b.resource(
            &uri,
            &name,
            "Détail du serveur supervisé (état, outils, métriques).",
            move || {
                let detail = manage::detail_json(&st, &id_in);
                Ok(ResourceContents {
                    uri: uri_in.clone(),
                    mime_type: Some("application/json".to_string()),
                    text: serde_json::to_string(&detail).unwrap_or_default(),
                })
            },
        );
        // une ressource par serveur : même droit que l'aperçu (lecture)
        b = b.require_resource_right(&uri, "lecture");
    }
    b
}

// ---------- transport /mcp (les règles de LiteMCP reflétées sur NOTRE socket) ----------

/// `Content-Type: application/json` strict (paramètres autorisés — charset
/// UTF-8 seulement ; jamais un suffixe `-patch+json` ni un utf-16).
fn is_json_content_type(v: &str) -> bool {
    let mut parts = v.split(';');
    let mime = parts.next().unwrap_or("").trim();
    if !mime.eq_ignore_ascii_case("application/json") {
        return false;
    }
    for param in parts {
        let param = param.trim();
        if let Some(charset) = param.strip_prefix("charset=").map(str::trim) {
            let charset = charset.trim_matches('"');
            if !charset.eq_ignore_ascii_case("utf-8") && !charset.eq_ignore_ascii_case("us-ascii") {
                return false;
            }
        }
    }
    !v.trim_end().ends_with(';') // `application/json;` = paramètre vide → refus
}

/// Poids nul dans un paramètre `q=` (RFC 9110 §12.5.1) : `0`, `0.0`,
/// `0.0000…` — toute suite de zéros.
fn is_zero_weight(q: &str) -> bool {
    let q = q.trim();
    let Some(rest) = q.strip_prefix('0') else {
        return false;
    };
    match rest.strip_prefix('.') {
        None => rest.is_empty(),
        Some(frac) => !frac.is_empty() && frac.chars().all(|c| c == '0'),
    }
}

/// Négociation `Accept` : jetons exacts (jamais par sous-chaîne —
/// `text/event-stream-x` ne compte pas), `q=0` disqualifie le type.
/// `*/*` (défaut de curl et de la plupart des libs HTTP — l'exemple curl du
/// README) est acceptable et servi en JSON ; le SSE reste réservé aux
/// clients qui demandent explicitement `text/event-stream`
/// (audit 02-gateway constat 3).
fn accept_media(v: &str) -> (bool, bool) {
    let mut json_ok = false;
    let mut sse_ok = false;
    for token in v.split(',') {
        let mut parts = token.split(';');
        let media = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let mut weight_zero = false;
        for p in parts {
            let p = p.trim();
            if let Some(q) = p.strip_prefix("q=") {
                if is_zero_weight(q) {
                    weight_zero = true;
                }
            }
        }
        match media.as_str() {
            "application/json" if !weight_zero => json_ok = true,
            "text/event-stream" if !weight_zero => sse_ok = true,
            // joker : tout média convient → JSON (SSE seulement si demandé seul)
            "*/*" if !weight_zero => json_ok = true,
            _ => {}
        }
    }
    (json_ok, sse_ok)
}

/// Formate une charge JSON-RPC en événement SSE mono-ligne — tout `\r`/`\n`
/// est neutralisé (jamais d'injection de champs `event:`).
fn sse_event(reply: &[u8]) -> Vec<u8> {
    let mut event = Vec::with_capacity(reply.len() + 16);
    event.extend_from_slice(b"event: message\n");
    for line in reply.split(|&b| b == b'\n') {
        event.extend_from_slice(b"data: ");
        for &byte in line {
            if byte != b'\r' {
                event.push(byte);
            }
        }
        event.push(b'\n');
    }
    event.push(b'\n');
    event
}

fn err_json(status: u16, body: Value) -> Reply {
    Reply::json(status, body)
}

/// Extrait l'`id` JSON-RPC d'un corps — *best-effort*, pour la réponse -32603
/// de repli (JSON-RPC 2.0 §5 : l'id lisible est toujours repris).
fn extract_id(body: &[u8]) -> Value {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("id").cloned())
        .filter(|id| id.is_null() || id.is_string() || id.is_number())
        .unwrap_or(Value::Null)
}

/// Traite une requête HTTP sur `/mcp` — appelée par `handle_conn` APRÈS le
/// contrôle d'accès (Host/Origin/cadrage/session, cf. `check_access`).
/// Règles de transport identiques à LiteMCP : POST seul, `Content-Type`
/// JSON exigé, `Accept` négocié (SSE mono-événement), en-têtes SEP-2243
/// vérifiés, notification → 202 sans corps.
///
/// Lot M2 : l'appel direct au noyau est remplacé par la fonction « vérifie puis
/// dispatche » de la lib (contrat C8). `legacy` n'ouvre que la LECTURE (code
/// hérité `X-MCC-Access` / preuve de pair, docs/auth.md §10) : il ne remplace
/// jamais une signature, il donne une identité `lecture` sans plus.
/// Extrait le paramètre `created=<u64>` d'un en-tête `Signature-Input` unique
/// (RFC 9421). Retourne `None` si l'en-tête est absent, dupliqué ou mal formé
/// (le vérificateur `litemcp` rejettera de toute façon ces cas en `401`).
pub(crate) fn signature_created(headers: &[(String, String)]) -> Option<u64> {
    let mut vals = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("signature-input"))
        .map(|(_, v)| v.as_str());
    let v = vals.next()?;
    if vals.next().is_some() {
        return None;
    }
    let params = v.find(')').map(|pos| &v[pos + 1..])?;
    for part in params.split(';') {
        if let Some(raw) = part.trim().strip_prefix("created=") {
            let raw = raw.trim();
            if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
                return raw.parse::<u64>().ok();
            }
            return None;
        }
    }
    None
}

pub fn serve(
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
    legacy: bool,
    peer: Option<std::net::IpAddr>,
) -> Reply {
    // Adresse source de la requête : la politique de confirmation (C5) ne
    // reçoit que `(client, outil, arguments, request_id)` ; l'adresse exigée
    // par `docs/auth.md` §5 vient de ce canal, propre au fil de la connexion.
    crate::auth::confirm::set_request_peer(peer);
    let Some(gw) = current() else {
        return Reply::new(
            503,
            "application/json",
            br#"{"ok":false,"error":"gateway indisponible"}"#.to_vec(),
        );
    };
    respond_auth(
        gw.snapshot().as_ref(),
        path,
        method,
        headers,
        body,
        legacy,
        Some(boot_ts()),
    )
}

/// Les règles de transport `/mcp`, appliquées à un noyau explicite — pure et
/// testée sans le slot global. Point d'entrée des tests : sans vérificateur
/// (cas des noyaux de test), la lib dispatche comme avant.
#[cfg(test)]
fn respond(
    core: &ServerCore,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> (u16, &'static str, Vec<u8>) {
    respond_auth(core, "/mcp", method, headers, body, false, None).into_parts()
}

/// Contrôles de transport puis « vérifie et dispatche » (C8).
///
/// L'ordre ne change pas : les refus gratuits (405, cadrage, 415, 406, en-têtes
/// en double) passent AVANT la vérification de signature — une requête refusée
/// pour sa forme ne coûte pas un Ed25519, et le client reçoit le vrai motif.
fn respond_auth(
    core: &ServerCore,
    path: &str,
    method: &str,
    headers: &[(String, String)],
    body: &[u8],
    legacy: bool,
    min_created: Option<u64>,
) -> Reply {
    if method != "POST" {
        return Reply::new(
            405,
            "application/json",
            br#"{"ok":false,"error":"method not allowed: POST /mcp only (stateless transport)"}"#
                .to_vec(),
        );
    }
    // Content-Type : un seul, application/json strict (415) ; dupliqué → 400
    let mut ct_json = false;
    let mut ct_seen = false;
    for (name, value) in headers {
        if name == "content-type" {
            if ct_seen {
                return err_json(
                    400,
                    json!({"ok": false, "error": "duplicate Content-Type header"}),
                );
            }
            ct_seen = true;
            ct_json = is_json_content_type(value);
        }
    }
    if !ct_json {
        return err_json(
            415,
            json!({"ok": false, "error": "expected Content-Type: application/json"}),
        );
    }
    // Accept : si l'en-tête existe, au moins un type acceptable est requis
    let mut accept_json = false;
    let mut accept_sse = false;
    let mut accept_seen = false;
    for (name, value) in headers {
        if name == "accept" {
            accept_seen = true;
            let (j, s) = accept_media(value);
            accept_json |= j;
            accept_sse |= s;
        }
    }
    if accept_seen && !accept_json && !accept_sse {
        return err_json(
            406,
            json!({"ok": false, "error": "not acceptable: serve application/json or text/event-stream"}),
        );
    }
    // En-têtes de routage MCP (SEP-2243) : transmis au noyau, qui vérifie
    // leur cohérence exacte avec le corps (duplicata → 400 ici).
    let mut mcp_method: Option<String> = None;
    let mut mcp_name: Option<String> = None;
    for (name, value) in headers {
        match name.as_str() {
            "mcp-method" => {
                if mcp_method.is_some() {
                    return err_json(
                        400,
                        json!({"ok": false, "error": "duplicate Mcp-Method header"}),
                    );
                }
                mcp_method = Some(value.clone());
            }
            "mcp-name" => {
                if mcp_name.is_some() {
                    return err_json(
                        400,
                        json!({"ok": false, "error": "duplicate Mcp-Name header"}),
                    );
                }
                mcp_name = Some(value.clone());
            }
            _ => {}
        }
    }
    let headers_mcp = if mcp_method.is_none() && mcp_name.is_none() {
        None
    } else {
        Some(McpHeaders {
            protocol_version: None,
            method: mcp_method,
            name: mcp_name,
            params: Vec::new(),
        })
    };
    // Les en-têtes bruts dans l'ordre reçu, tels que la vérification les attend
    // (aucune normalisation : `@authority` = le Host réellement reçu).
    let refs: Vec<(&str, &str)> = headers
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    let authority = headers
        .iter()
        .find(|(n, _)| n == "host")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    // panique de repli → -32603 avec id repris
    let dispatched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if !core.authorization_active() {
            // Aucun vérificateur (noyaux de test unitaires uniquement) : chemin
            // historique, aucune identité à établir.
            return core
                .dispatch_with_headers(body, headers_mcp.as_ref())
                .map(|reply| Reply::new(200, "application/json", reply))
                .unwrap_or_else(|| Reply::new(202, "application/json", Vec::new()));
        }
        // Voie HÉRITÉE (docs/auth.md §10) : un code partagé valide ou une preuve
        // de pair ne donnent qu'une identité `lecture`, jamais plus, et jamais
        // à la place d'une signature (celle-ci a la priorité, plus bas).
        let signed = headers
            .iter()
            .any(|(n, _)| n == "signature" || n == "signature-input");
        if legacy && !signed {
            let ctx = AuthContext::new(
                "mcc-legacy",
                ProofMethod::Token {
                    issuer: "mcc-access".to_string(),
                },
            )
            .with_right("lecture");
            return match core.dispatch_authenticated(body, headers_mcp.as_ref(), &ctx) {
                Some(reply) => Reply::new(reply.status.code(), "application/json", reply.body),
                None => Reply::new(202, "application/json", Vec::new()),
            };
        }
        // R-2 : refuser en 401 uniforme toute signature créée strictement avant
        // le démarrage courant du serveur (ferme le rejeu après redémarrage).
        // Vérification fantôme Ed25519 + trace `before_boot` pour conserver un
        // coût constant et le motif précis au journal d'audit.
        if let Some(min_ts) = min_created {
            if signature_created(headers).is_some_and(|c| c < min_ts) {
                crate::auth::registry::verification_fantome();
                crate::audit::note(
                    "unauthenticated",
                    "before_boot",
                    None,
                    headers_mcp
                        .as_ref()
                        .and_then(|h| h.method.as_deref())
                        .unwrap_or("-"),
                    headers_mcp
                        .as_ref()
                        .and_then(|h| h.name.as_deref())
                        .unwrap_or("-"),
                );
                return Reply::new(
                    401,
                    "application/json",
                    br#"{"error":{"code":-32600,"message":"unauthorized"},"id":null,"jsonrpc":"2.0"}"#
                        .to_vec(),
                )
                .with_header(
                    "WWW-Authenticate",
                    r#"Signature realm="litemcp", tag="litemcp-auth-v1""#.to_string(),
                );
            }
        }
        // C8 : vérifie puis dispatche. 401 de corps constant +
        // `WWW-Authenticate` si la signature manque ou ne vaut rien ; 403
        // `-32023` si un droit manque ou si l'outil n'en déclare aucun.
        let request = VerifiedRequest::new(method, path, authority, &refs, body);
        let response = core.dispatch_verified(&request);
        Reply {
            status: response.status,
            ctype: "application/json",
            body: response.body,
            headers: response.headers,
        }
    }));
    let reply = match dispatched {
        Ok(reply) => reply,
        Err(_) => {
            let payload = json!({
                "jsonrpc": "2.0",
                "id": extract_id(body),
                "error": { "code": ErrorObject::INTERNAL_ERROR, "message": "internal error" }
            });
            return Reply::json(200, payload);
        }
    };
    // SSE mono-événement réservé aux réponses 200 : un 401/403 garde son corps
    // JSON-RPC et son statut, même si le client ne veut que du SSE.
    if accept_sse && !accept_json && reply.status == 200 && !reply.body.is_empty() {
        return Reply::new(200, "text/event-stream", sse_event(&reply.body));
    }
    reply
}

/// Pont hybride Streamable HTTP + auth LiteMCP Ed25519 (`POST /mcp/s/<id>`)
/// pour tout serveur `stdio` supervisé par MCP Control (notamment les serveurs
/// installés depuis la Boutique).
///
/// Applique exactement les mêmes garanties de transport et d'authentification
/// RFC 9421 + RFC 9530 que `POST /mcp` :
/// - `POST` + `Content-Type: application/json` stricts,
/// - signature Ed25519 vérifiée contre le registre local (`verifier_for`) et `BOOT_TS`,
/// - droits minimaux (`lecture` pour `initialize`/`ping`/`tools/list`, `execution` pour `tools/call`),
/// - filtrage strict des outils désactivés (`tools_disabled`),
/// - relais JSON-RPC 2.0 sur le process stdio vivant (`StdioHandle.rpc`).
#[allow(clippy::too_many_arguments)]
pub fn serve_hybrid_stdio(
    state: &Arc<AppState>,
    server_id: &str,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
    legacy: bool,
    peer: Option<std::net::IpAddr>,
) -> Reply {
    crate::auth::confirm::set_request_peer(peer);
    if method != "POST" {
        return Reply::new(
            405,
            "application/json",
            br#"{"ok":false,"error":"method not allowed: POST /mcp/s/<id> only (stateless streamable HTTP)"}"#
                .to_vec(),
        );
    }
    let mut ct_json = false;
    let mut ct_seen = false;
    for (name, value) in headers {
        if name == "content-type" {
            if ct_seen {
                return err_json(
                    400,
                    json!({"ok": false, "error": "duplicate Content-Type header"}),
                );
            }
            ct_seen = true;
            ct_json = is_json_content_type(value);
        }
    }
    if !ct_json {
        return err_json(
            415,
            json!({"ok": false, "error": "expected Content-Type: application/json"}),
        );
    }
    let mut accept_json = false;
    let mut accept_sse = false;
    let mut accept_seen = false;
    for (name, value) in headers {
        if name == "accept" {
            accept_seen = true;
            let (j, s) = accept_media(value);
            accept_json |= j;
            accept_sse |= s;
        }
    }
    if accept_seen && !accept_json && !accept_sse {
        return err_json(
            406,
            json!({"ok": false, "error": "not acceptable: serve application/json or text/event-stream"}),
        );
    }
    // En-têtes de routage MCP (SEP-2243) : unicité exigée (400 sur doublon) et
    // cohérence exacte vérifiée contre le corps JSON-RPC plus bas (-32020).
    let mut mcp_method_hdr: Option<String> = None;
    let mut mcp_name_hdr: Option<String> = None;
    for (name, value) in headers {
        match name.as_str() {
            "mcp-method" => {
                if mcp_method_hdr.is_some() {
                    return err_json(
                        400,
                        json!({"ok": false, "error": "duplicate Mcp-Method header"}),
                    );
                }
                mcp_method_hdr = Some(value.clone());
            }
            "mcp-name" => {
                if mcp_name_hdr.is_some() {
                    return err_json(
                        400,
                        json!({"ok": false, "error": "duplicate Mcp-Name header"}),
                    );
                }
                mcp_name_hdr = Some(value.clone());
            }
            _ => {}
        }
    }
    let signed = headers
        .iter()
        .any(|(n, _)| n == "signature" || n == "signature-input");
    let unauth = || {
        Reply::new(
            401,
            "application/json",
            br#"{"error":{"code":-32600,"message":"unauthorized"},"id":null,"jsonrpc":"2.0"}"#
                .to_vec(),
        )
        .with_header(
            "WWW-Authenticate",
            r#"Signature realm="litemcp", tag="litemcp-auth-v1""#.to_string(),
        )
    };
    let auth_ctx = if legacy && !signed {
        AuthContext::new(
            "mcc-legacy",
            ProofMethod::Token {
                issuer: "mcc-access".to_string(),
            },
        )
        .with_right("lecture")
    } else {
        if signature_created(headers).is_some_and(|c| c < boot_ts()) {
            crate::auth::registry::verification_fantome();
            crate::auth::confirm::note_hybrid_decision(
                state,
                AuthVerdict::Unauthenticated,
                Some("before_boot"),
                None,
                mcp_method_hdr.as_deref().unwrap_or("-"),
                mcp_name_hdr.as_deref().or(Some(server_id)),
            );
            return unauth();
        }
        let refs: Vec<(&str, &str)> = headers
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        let authority = headers
            .iter()
            .find(|(n, _)| n == "host")
            .map(|(_, v)| v.as_str())
            .unwrap_or("");
        let req = VerifiedRequest::new(method, path, authority, &refs, body);
        match verifier_for(state).verify(&req) {
            Ok(ctx) => ctx,
            Err(_) => {
                crate::auth::confirm::note_hybrid_decision(
                    state,
                    AuthVerdict::Unauthenticated,
                    Some("unauthorized"),
                    None,
                    mcp_method_hdr.as_deref().unwrap_or("-"),
                    mcp_name_hdr.as_deref().or(Some(server_id)),
                );
                return unauth();
            }
        }
    };
    let Ok(rpc_req) = serde_json::from_slice::<Value>(body) else {
        return Reply::json(
            400,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}),
        );
    };
    if !rpc_req.is_object() {
        return Reply::json(
            400,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"invalid request: JSON-RPC object expected"}}),
        );
    }
    let has_id = rpc_req.get("id").is_some();
    let rpc_id = rpc_req.get("id").cloned().unwrap_or(Value::Null);
    let Some(rpc_method) = rpc_req
        .get("method")
        .and_then(|m| m.as_str())
        .filter(|m| !m.trim().is_empty())
    else {
        return Reply::json(
            400,
            json!({"jsonrpc":"2.0","id":rpc_id,"error":{"code":-32600,"message":"invalid request: method required"}}),
        );
    };
    let body_target_name = match rpc_method {
        "tools/call" | "prompts/get" => rpc_req.pointer("/params/name").and_then(Value::as_str),
        "resources/read" => rpc_req.pointer("/params/uri").and_then(Value::as_str),
        _ => None,
    };
    // Contrôle SEP-2243 (GW-C02) : en mode signé (!legacy_loopback), Mcp-Method
    // est OBLIGATOIRE et Mcp-Name est OBLIGATOIRE dès que la méthode vise un
    // outil/prompt/ressource, et doivent correspondre exactement au corps JSON-RPC.
    let method_ok = match mcp_method_hdr.as_deref() {
        Some(hm) => hm == rpc_method,
        None => legacy && !signed,
    };
    if !method_ok {
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::ApprovalDenied,
            Some("header_mismatch"),
            Some(auth_ctx.client()),
            rpc_method,
            Some(server_id),
        );
        return Reply::json(
            200,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": { "code": -32020, "message": "Mcp-Method header missing or does not match JSON-RPC method" }
            }),
        );
    }
    let needs_target_name = matches!(rpc_method, "tools/call" | "prompts/get" | "resources/read");
    let name_ok = match mcp_name_hdr.as_deref() {
        Some(hn) => {
            if needs_target_name {
                body_target_name == Some(hn)
            } else {
                hn.is_empty()
            }
        }
        None => {
            (legacy && !signed)
                || !needs_target_name
                || body_target_name.map(str::trim).unwrap_or("").is_empty()
        }
    };
    if !name_ok {
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::ApprovalDenied,
            Some("header_mismatch"),
            Some(auth_ctx.client()),
            rpc_method,
            Some(server_id),
        );
        return Reply::json(
            200,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": { "code": -32020, "message": "Mcp-Name header missing or does not match JSON-RPC target" }
            }),
        );
    }
    let audit_target = match body_target_name.filter(|s| !s.trim().is_empty()) {
        Some(t) => format!("{server_id}:{t}"),
        None => server_id.to_string(),
    };
    let can_read = auth_ctx.has_right("lecture")
        || auth_ctx.has_right("pilotage")
        || auth_ctx.has_right("execution");
    // Toute notification JSON-RPC (absence de `id`, ou `notifications/*`) ne
    // produit jamais d'appel synchrone bloquant sur stdin : `202` sans corps.
    if !has_id || rpc_method.starts_with("notifications/") {
        if !can_read {
            crate::auth::confirm::note_hybrid_decision(
                state,
                AuthVerdict::RightMissing,
                Some("right_missing"),
                Some(auth_ctx.client()),
                rpc_method,
                Some(&audit_target),
            );
            return Reply::json(
                403,
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32023, "message": "forbidden: lecture right required" }
                }),
            );
        }
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::Allowed,
            None,
            Some(auth_ctx.client()),
            rpc_method,
            Some(&audit_target),
        );
        return Reply::new(202, "application/json", Vec::new());
    }
    let is_exec = matches!(rpc_method, "tools/call" | "resources/read" | "prompts/get");
    let is_allowed_read = matches!(
        rpc_method,
        "initialize"
            | "ping"
            | "tools/list"
            | "resources/list"
            | "resources/templates/list"
            | "prompts/list"
            | "completion/complete"
    );
    let has_right = if is_exec {
        auth_ctx.has_right("execution")
    } else {
        can_read
    };
    if !has_right {
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::RightMissing,
            Some("right_missing"),
            Some(auth_ctx.client()),
            rpc_method,
            Some(&audit_target),
        );
        return Reply::json(
            403,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": {
                    "code": -32023,
                    "message": if is_exec { "forbidden: execution right required" } else { "forbidden: lecture right required" }
                }
            }),
        );
    }
    if !is_exec && !is_allowed_read {
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::ApprovalDenied,
            Some("method_not_allowed"),
            Some(auth_ctx.client()),
            rpc_method,
            Some(&audit_target),
        );
        return Reply::json(
            200,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": { "code": -32601, "message": format!("method not found: {rpc_method}") }
            }),
        );
    }
    let srv_snap = {
        let servers = lockv(&state.servers);
        servers.iter().find(|s| s.id == server_id).map(|s| {
            let http_target = match &s.transport {
                Transport::Http {
                    host,
                    port,
                    path,
                    tls,
                    headers,
                } => {
                    let h = s
                        .bound_host
                        .as_deref()
                        .or(host.as_deref())
                        .map(str::trim)
                        .filter(|h| !h.is_empty())
                        .map(str::to_string)
                        .or_else(|| (!s.via_ssh).then(|| "127.0.0.1".to_string()));
                    h.map(|host| (host, *port, path.clone(), *tls, headers.clone()))
                }
                Transport::Stdio { .. } => None,
            };
            (
                matches!(s.transport, Transport::Stdio { .. }),
                s.via_ssh,
                http_target,
                s.enabled,
                s.state,
                s.last_error.clone(),
                s.label.clone(),
                s.server_name.clone(),
                s.version.clone(),
                s.protocol.clone(),
                s.tools.clone(),
                s.tools_disabled.clone(),
            )
        })
    };
    let Some((
        is_stdio,
        via_ssh,
        http_target,
        enabled,
        st,
        last_error,
        label,
        server_name,
        version,
        protocol,
        mut tools,
        disabled,
    )) = srv_snap
    else {
        return Reply::json(
            404,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": { "code": -32004, "message": format!("serveur inconnu : {server_id}") }
            }),
        );
    };
    let is_hybrid_http = !via_ssh
        && http_target
            .as_ref()
            .is_some_and(|(_, _, _, tls, headers)| *tls || !headers.is_empty());
    if !is_stdio && !(via_ssh && http_target.is_some()) && !is_hybrid_http {
        return Reply::json(
            400,
            json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "error": { "code": -32600, "message": "le pont hybride /mcp/s/<id> est réservé aux serveurs stdio, SSH ou HTTP protégés (TLS/en-têtes)" }
            }),
        );
    }
    let live_rpc = |state: &Arc<AppState>| {
        let children = lockv(&state.children);
        match children.get(server_id) {
            Some(h) => {
                if !h.exit.lock().is_ok_and(|g| g.is_none()) {
                    Err("serveur stdio arrêté — relancez ou sondez le serveur")
                } else {
                    h.rpc
                        .clone()
                        .ok_or("canal stdio non prêt — démarrez ou sondez le serveur")
                }
            }
            None => Err("canal stdio non prêt — démarrez ou sondez le serveur"),
        }
    };
    let disabled_msg = if is_stdio {
        "serveur stdio en pause (DISABLED)"
    } else if via_ssh {
        "serveur SSH en pause (DISABLED)"
    } else {
        "serveur HTTP en pause (DISABLED)"
    };
    let offline_prefix = if is_stdio {
        "serveur stdio hors ligne"
    } else if via_ssh {
        "serveur SSH hors ligne"
    } else {
        "serveur HTTP hors ligne"
    };
    let resp_val = match rpc_method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": {
                "protocolVersion": protocol.as_deref().unwrap_or("2024-11-05"),
                "capabilities": live_rpc(state)
                    .ok()
                    .filter(|_| is_stdio && enabled)
                    .map_or_else(
                        || json!({ "tools": { "listChanged": false } }),
                        |rpc| crate::probe::stdio_capabilities(&rpc),
                    ),
                "serverInfo": {
                    "name": server_name.unwrap_or(label),
                    "version": version.unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string()),
                }
            }
        }),
        "ping" => json!({ "jsonrpc": "2.0", "id": rpc_id, "result": {} }),
        "tools/list" => {
            if !enabled {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32023, "message": disabled_msg }
                })
            } else {
                if st == SState::Up && tools.is_empty() {
                    if is_stdio {
                        if let Ok(rpc) = live_rpc(state) {
                            if let Ok((fresh, _ms)) = crate::probe::list_stdio_tools(&rpc, 15_000) {
                                if !fresh.is_empty() {
                                    let mut servers = lockv(&state.servers);
                                    if let Some(s) = servers.iter_mut().find(|s| s.id == server_id)
                                    {
                                        s.tools = fresh.clone();
                                    }
                                    tools = fresh;
                                }
                            }
                        }
                    } else if let Some((host, port, path, tls, headers)) = &http_target {
                        if via_ssh {
                            let sh_opt = lockv(&state.settings)
                                .ssh_hosts
                                .iter()
                                .find(|h| h.ip == *host)
                                .cloned();
                            if let Some(sh) = sh_opt {
                                let target = crate::probe::SshTarget::from_host(&sh);
                                let probe_res =
                                    crate::probe::ssh_probe_server_target(&target, *port, path, 6);
                                if !probe_res.tools.is_empty() {
                                    let mut servers = lockv(&state.servers);
                                    if let Some(s) = servers.iter_mut().find(|s| s.id == server_id)
                                    {
                                        s.tools = probe_res.tools.clone();
                                    }
                                    tools = probe_res.tools;
                                }
                            }
                        } else {
                            let probe_res = crate::probe::probe_http_host_with_opts(
                                host,
                                *port,
                                path,
                                8000,
                                &crate::probe::ProbeHint::default(),
                                *tls,
                                headers,
                            );
                            if !probe_res.tools.is_empty() {
                                let mut servers = lockv(&state.servers);
                                if let Some(s) = servers.iter_mut().find(|s| s.id == server_id) {
                                    s.tools = probe_res.tools.clone();
                                }
                                tools = probe_res.tools;
                            }
                        }
                    }
                }
                let list: Vec<Value> = tools
                    .iter()
                    .filter(|t| !disabled.iter().any(|d| d == &t.name))
                    .map(|t| {
                        json!({
                            "name": t.name,
                            "description": t.desc,
                            "inputSchema": t.input_schema.clone().unwrap_or_else(|| json!({"type":"object","properties":{}})),
                        })
                    })
                    .collect();
                json!({ "jsonrpc": "2.0", "id": rpc_id, "result": { "tools": list } })
            }
        }
        "tools/call" => {
            let params = rpc_req.get("params").cloned().unwrap_or_else(|| json!({}));
            let tool_name = params.get("name").and_then(|x| x.as_str()).unwrap_or("");
            if !enabled {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32023, "message": disabled_msg }
                })
            } else if tool_name.is_empty() {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32602, "message": "params.name requis" }
                })
            } else if disabled.iter().any(|d| d == tool_name) {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32023, "message": format!("outil désactivé : {tool_name}") }
                })
            } else if st != SState::Up {
                let msg = match last_error {
                    Some(e) if !e.trim().is_empty() => {
                        format!("{offline_prefix} ({}) — {e}", st.as_str())
                    }
                    _ => format!("{offline_prefix} ({})", st.as_str()),
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32000, "message": msg }
                })
            } else {
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let confirm_args = json!({
                    "server": server_id,
                    "tool": tool_name,
                    "arguments": &arguments,
                });
                let decision = crate::auth::confirm::decide(
                    state,
                    auth_ctx.client(),
                    "call_server_tool",
                    &confirm_args,
                    &rpc_id,
                );
                match decision.verdict {
                    crate::auth::confirm::Verdict::Pending => {
                        crate::auth::confirm::note_hybrid_decision(
                            state,
                            AuthVerdict::ApprovalPending,
                            Some("approval_pending"),
                            Some(auth_ctx.client()),
                            rpc_method,
                            Some(&audit_target),
                        );
                        return Reply::json(
                            403,
                            json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "error": {
                                    "code": -32023,
                                    "message": "forbidden: human approval pending",
                                    "data": {
                                        "reason": "approval_pending",
                                        "retryable": true,
                                        "retryAfterMs": 2000
                                    }
                                }
                            }),
                        );
                    }
                    crate::auth::confirm::Verdict::Deny => {
                        crate::auth::confirm::note_hybrid_decision(
                            state,
                            AuthVerdict::ApprovalDenied,
                            Some("approval_denied"),
                            Some(auth_ctx.client()),
                            rpc_method,
                            Some(&audit_target),
                        );
                        return Reply::json(
                            403,
                            json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "error": {
                                    "code": -32023,
                                    "message": "forbidden: human approval denied",
                                    "data": {
                                        "reason": "approval_denied",
                                        "retryable": false
                                    }
                                }
                            }),
                        );
                    }
                    crate::auth::confirm::Verdict::Allow => {}
                }
                manage::add_log(
                    state,
                    "info",
                    &format!(
                        "[hybrid] {server_id}.{tool_name} (client {})",
                        auth_ctx.client()
                    ),
                );
                if is_stdio {
                    match live_rpc(state) {
                        Ok(rpc) => {
                            match crate::probe::call_stdio_tool(&rpc, tool_name, arguments, 60_000)
                            {
                                Ok((res, _ms)) => {
                                    json!({ "jsonrpc": "2.0", "id": rpc_id, "result": res })
                                }
                                Err(e) => json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc_id,
                                    "error": { "code": -32000, "message": e }
                                }),
                            }
                        }
                        Err(msg) => json!({
                            "jsonrpc": "2.0",
                            "id": rpc_id,
                            "error": { "code": -32000, "message": msg }
                        }),
                    }
                } else if let Some((host, port, path, tls, headers)) = &http_target {
                    if via_ssh {
                        let sh_opt = lockv(&state.settings)
                            .ssh_hosts
                            .iter()
                            .find(|h| h.ip == *host)
                            .cloned();
                        match sh_opt {
                            Some(sh) => {
                                let target = crate::probe::SshTarget::from_host(&sh);
                                match crate::probe::ssh_call_tool_opts(
                                    &target,
                                    *port,
                                    path,
                                    protocol.as_deref(),
                                    tool_name,
                                    arguments,
                                    60,
                                    *tls,
                                    headers,
                                ) {
                                    Ok((res, _ms)) => {
                                        json!({ "jsonrpc": "2.0", "id": rpc_id, "result": res })
                                    }
                                    Err(e) => json!({
                                        "jsonrpc": "2.0",
                                        "id": rpc_id,
                                        "error": { "code": -32000, "message": e }
                                    }),
                                }
                            }
                            None => json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "error": { "code": -32000, "message": "machine SSH non enregistrée" }
                            }),
                        }
                    } else {
                        match crate::probe::call_http_tool_with_opts(
                            host,
                            *port,
                            path,
                            protocol.as_deref(),
                            tool_name,
                            arguments,
                            PROXY_TIMEOUT_MS,
                            *tls,
                            headers,
                        ) {
                            Ok((res, _ms)) => {
                                json!({ "jsonrpc": "2.0", "id": rpc_id, "result": res })
                            }
                            Err(e) => json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "error": { "code": -32000, "message": e }
                            }),
                        }
                    }
                } else {
                    json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "error": { "code": -32000, "message": "cible SSH invalide" }
                    })
                }
            }
        }
        other => {
            if !enabled {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32023, "message": disabled_msg }
                })
            } else if st != SState::Up {
                let msg = match last_error {
                    Some(e) if !e.trim().is_empty() => {
                        format!("{offline_prefix} ({}) — {e}", st.as_str())
                    }
                    _ => format!("{offline_prefix} ({})", st.as_str()),
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32000, "message": msg }
                })
            } else if is_stdio {
                let params = rpc_req.get("params").cloned().unwrap_or_else(|| json!({}));
                if is_exec {
                    let confirm_args = json!({
                        "server": server_id,
                        "tool": other,
                        "arguments": &params,
                    });
                    let decision = crate::auth::confirm::decide(
                        state,
                        auth_ctx.client(),
                        "call_server_tool",
                        &confirm_args,
                        &rpc_id,
                    );
                    match decision.verdict {
                        crate::auth::confirm::Verdict::Pending => {
                            crate::auth::confirm::note_hybrid_decision(
                                state,
                                AuthVerdict::ApprovalPending,
                                Some("approval_pending"),
                                Some(auth_ctx.client()),
                                rpc_method,
                                Some(&audit_target),
                            );
                            return Reply::json(
                                403,
                                json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc_id,
                                    "error": {
                                        "code": -32023,
                                        "message": "forbidden: human approval pending",
                                        "data": {
                                            "reason": "approval_pending",
                                            "retryable": true,
                                            "retryAfterMs": 2000
                                        }
                                    }
                                }),
                            );
                        }
                        crate::auth::confirm::Verdict::Deny => {
                            crate::auth::confirm::note_hybrid_decision(
                                state,
                                AuthVerdict::ApprovalDenied,
                                Some("approval_denied"),
                                Some(auth_ctx.client()),
                                rpc_method,
                                Some(&audit_target),
                            );
                            return Reply::json(
                                403,
                                json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc_id,
                                    "error": {
                                        "code": -32023,
                                        "message": "forbidden: human approval denied",
                                        "data": {
                                            "reason": "approval_denied",
                                            "retryable": false
                                        }
                                    }
                                }),
                            );
                        }
                        crate::auth::confirm::Verdict::Allow => {}
                    }
                }
                match live_rpc(state) {
                    Ok(rpc) => match crate::probe::call_stdio_rpc(&rpc, other, params, 60_000) {
                        Ok((res, _ms)) => json!({ "jsonrpc": "2.0", "id": rpc_id, "result": res }),
                        Err(e) => json!({
                            "jsonrpc": "2.0",
                            "id": rpc_id,
                            "error": { "code": -32000, "message": e }
                        }),
                    },
                    Err(msg) => json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "error": { "code": -32000, "message": msg }
                    }),
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "error": { "code": -32601, "message": format!("méthode '{other}' non prise en charge sur le pont hybride SSH") }
                })
            }
        }
    };
    // Trace d'audit chaînée (`auth-audit.log`) et anneau « Accès » pour toute
    // décision prise par le pont hybride : refus politique (-32023) ou accord.
    if resp_val.pointer("/error/code") == Some(&json!(-32023)) {
        let reason = if !enabled {
            "server_disabled"
        } else {
            "tool_disabled"
        };
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::ApprovalDenied,
            Some(reason),
            Some(auth_ctx.client()),
            rpc_method,
            Some(&audit_target),
        );
    } else {
        crate::auth::confirm::note_hybrid_decision(
            state,
            AuthVerdict::Allowed,
            None,
            Some(auth_ctx.client()),
            rpc_method,
            Some(&audit_target),
        );
    }
    let reply = Reply::json(200, resp_val);
    if accept_sse && !accept_json && !reply.body.is_empty() {
        return Reply::new(200, "text/event-stream", sse_event(&reply.body));
    }
    reply
}

// ---------- tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Origin, Server};
    use std::collections::{HashMap, HashSet, VecDeque};

    fn test_state() -> Arc<AppState> {
        // `BOOT_TS` est un `OnceLock` initialisé à la première utilisation (en production :
        // `install()`, avant toute requête). Dans les tests, c'est le premier test qui vérifie une
        // signature : si la seconde change entre sa signature (`created`, à la seconde) et cette
        // initialisation, `created < boot_ts` donne un 401 intermittent. Tout test qui prend un
        // état l'initialise donc AVANT de signer : `boot_ts` ≤ `created` par construction.
        let _ = boot_ts();
        Arc::new(AppState {
            servers: std::sync::Mutex::new(vec![]),
            log: std::sync::Mutex::new(VecDeque::new()),
            settings: std::sync::Mutex::new(crate::types::Settings::default()),
            children: std::sync::Mutex::new(HashMap::new()),
            peers: std::sync::Mutex::new(HashMap::new()),
            allowed_origins: std::sync::Mutex::new(Vec::new()),
            allowed_hosts: std::sync::Mutex::new(vec!["127.0.0.1".to_string()]),
            spawn_fails: std::sync::Mutex::new(HashMap::new()),
            runtime: std::sync::Mutex::new(crate::runtime::RuntimeLog::new()),
            spawning: std::sync::Mutex::new(HashSet::new()),
            update_latest: std::sync::Mutex::new(None),
            lan_ok: std::sync::Mutex::new(None),
            config_path: String::new(),
        })
    }

    fn http_server(id: &str, port: u16) -> Server {
        Server {
            id: id.to_string(),
            label: id.to_string(),
            transport: Transport::Http {
                host: None,
                port,
                path: "/mcp".to_string(),
                tls: false,
                headers: Vec::new(),
            },
            origin: Origin::Manual,
            enabled: true,
            state: SState::Up,
            pid: None,
            bound_host: Some("127.0.0.1".to_string()),
            server_name: Some("test".to_string()),
            version: Some("1.0".to_string()),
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
            auto_restart: true,
            favorite: false,
            tools_disabled: vec![],
        }
    }

    fn hs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect()
    }

    fn rpc(method: &str, id: u64) -> String {
        json!({ "jsonrpc": "2.0", "id": id, "method": method }).to_string()
    }

    /// Noms publiés par un noyau via son `tools/list`.
    fn tools_list_names(core: &ServerCore) -> Vec<String> {
        let reply = core.dispatch(rpc("tools/list", 0).as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap_or("").to_string())
            .collect()
    }

    // ---------- transport ----------

    #[test]
    fn content_type_json_strict() {
        for ok in [
            "application/json",
            "application/json; charset=utf-8",
            "application/json;charset=UTF-8",
            "application/json; boundary=something",
        ] {
            assert!(is_json_content_type(ok), "{ok} doit passer");
        }
        for ko in [
            "application/json-patch+json",
            "application/json, text/plain",
            "application/json; charset=utf-16",
            "application/json; charset=iso-8859-1",
            "application/json;",
            "text/plain",
            "",
        ] {
            assert!(!is_json_content_type(ko), "{ko} doit être refusé");
        }
    }

    #[test]
    fn poids_nul_q_zero_sous_toutes_les_formes() {
        for zero in ["0", "0.0", "0.00", "0.0000", "0.000000"] {
            assert!(is_zero_weight(zero), "q={zero} = poids nul");
        }
        for non_zero in ["1", "0.1", "0.01", "0.5", "1.0", "x", "", ".5"] {
            assert!(!is_zero_weight(non_zero), "q={non_zero} n'est PAS nul");
        }
    }

    #[test]
    fn accept_jeton_exact_et_q_zero() {
        assert_eq!(accept_media("application/json"), (true, false));
        assert_eq!(accept_media("text/event-stream"), (false, true));
        assert_eq!(
            accept_media("application/json, text/event-stream"),
            (true, true)
        );
        // q=0 disqualifie le type, l'autre token reste
        assert_eq!(
            accept_media("application/json;q=0, text/event-stream"),
            (false, true)
        );
        assert_eq!(accept_media("application/json;q=0.0000"), (false, false));
        // jamais par sous-chaîne
        assert_eq!(accept_media("text/event-stream-x"), (false, false));
        // casse et espaces
        assert_eq!(accept_media(" Application/JSON "), (true, false));
        // joker : acceptable (JSON servi), q=0 disqualifié, jamais par sous-chaîne
        assert_eq!(accept_media("*/*"), (true, false));
        assert_eq!(accept_media(" */* "), (true, false));
        assert_eq!(accept_media("*/*;q=0"), (false, false));
        assert_eq!(accept_media("application/xml"), (false, false));
        assert_eq!(accept_media("*/*-x"), (false, false));
    }

    #[test]
    fn sse_event_neutralise_les_sauts_de_ligne() {
        let out = sse_event(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
        let text = String::from_utf8_lossy(&out).to_string();
        assert!(text.starts_with("event: message\ndata: "), "{text}");
        assert!(text.ends_with("\n\n"));
        // injection de champs SSE via un corps hostile → neutralisée : le
        // seul champ `event:` est le nôtre, tout le reste est du `data:`
        let hostile = sse_event(b"line1\r\nevent: pwned\ndata: fake");
        let text = String::from_utf8_lossy(&hostile).to_string();
        let event_lines = text.lines().filter(|l| l.starts_with("event:")).count();
        assert_eq!(event_lines, 1, "{text}");
        assert!(text.contains("data: event: pwned"), "{text}");
    }

    #[test]
    fn respond_refuse_get_et_content_type_non_json() {
        let core = build_builder(&test_state()).core();
        assert_eq!(respond(&core, "GET", &hs(&[]), b"").0, 405);
        assert_eq!(respond(&core, "DELETE", &hs(&[]), b"").0, 405);
        let r = respond(&core, "POST", &hs(&[("content-type", "text/plain")]), b"{}");
        assert_eq!(r.0, 415);
        let r = respond(
            &core,
            "POST",
            &hs(&[("content-type", "application/json; charset=utf-16")]),
            b"{}",
        );
        assert_eq!(r.0, 415);
        // en-tête dupliqué → 400
        let r = respond(
            &core,
            "POST",
            &hs(&[
                ("content-type", "application/json"),
                ("content-type", "application/json"),
            ]),
            b"{}",
        );
        assert_eq!(r.0, 400);
        // accept sans type acceptable → 406
        let r = respond(
            &core,
            "POST",
            &hs(&[
                ("content-type", "application/json"),
                ("accept", "text/html"),
            ]),
            b"{}",
        );
        assert_eq!(r.0, 406);
    }

    #[test]
    fn serve_sans_gateway_rend_503() {
        // aucun test unitaire n'installe le gateway global (E2E, process
        // séparé, couvre le chemin installé) — le slot est donc vide ici
        assert!(
            current().is_none(),
            "le slot global doit rester vide en tests unitaires"
        );
        let r = serve(
            "POST",
            "/mcp",
            &hs(&[("content-type", "application/json")]),
            b"{}",
            false,
            None,
        );
        assert_eq!(r.status, 503);
    }

    #[test]
    fn notification_rend_202_sans_corps() {
        // test isolé du format : un dispatch litemcp sur une notification → None
        let core = ServerBuilder::new("t", "1.0")
            .tool("a", "x", |_a| Ok(json!({})))
            .core();
        assert!(core
            .dispatch(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
    }

    #[test]
    fn extract_id_reprend_l_id_lisible_et_rejete_le_reste() {
        assert_eq!(extract_id(br#"{"id":42}"#), json!(42));
        assert_eq!(extract_id(br#"{"id":"abc"}"#), json!("abc"));
        assert_eq!(extract_id(br#"{"id":null}"#), Value::Null);
        assert_eq!(extract_id(br#"{"id":{"x":1}}"#), Value::Null);
        assert_eq!(extract_id(br#"pas du json"#), Value::Null);
    }

    // ---------- snapshot : la surface complète de l'UI ----------

    #[test]
    fn snapshot_contient_toute_la_surface_supervision() {
        let state = test_state();
        let core = build_builder(&state).core();
        let names = tools_list_names(&core);
        for attendu in [
            "list_servers",
            "server_detail",
            "list_server_tools",
            "journal",
            "runtime_history",
            "list_peers",
            "store_catalog",
            "list_frameworks",
            "get_settings",
            "refresh",
            "scan_ports",
            "scan_network",
            "discover_peers",
            "check_update",
            "add_server",
            "remove_server",
            "toggle_server",
            "start_server",
            "stop_server",
            "set_start_command",
            "set_host",
            "toggle_tool",
            "set_auto_restart",
            "reorder_servers",
            "import_config",
            "install_store_server",
            "ssh_save",
            "ssh_forget",
            "ssh_discover",
            "call_server_tool",
        ] {
            assert!(
                names.contains(&attendu.to_string()),
                "outil manquant : {attendu}"
            );
        }
        // ressources : aperçu + journal + réglages + une par serveur détecté
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("fixture-a", 30_001));
        let core = build_builder(&state).core();
        let reply = core.dispatch(rpc("resources/list", 1).as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        let uris: Vec<String> = v["result"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["uri"].as_str().unwrap_or("").to_string())
            .collect();
        assert!(uris.contains(&"mcp-control://servers".to_string()));
        assert!(uris.contains(&"mcp-control://journal".to_string()));
        assert!(uris.contains(&"mcp-control://settings".to_string()));
        assert!(
            uris.contains(&"mcp-control://server/fixture-a".to_string()),
            "ressource par serveur manquante : {uris:?}"
        );
        // la lecture de la ressource serveur renvoie le détail JSON
        let reply = core
            .dispatch(
                json!({"jsonrpc":"2.0","id":2,"method":"resources/read",
                       "params":{"uri":"mcp-control://server/fixture-a"}})
                .to_string()
                .as_bytes(),
            )
            .unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        let text = v["result"]["contents"][0]["text"].as_str().unwrap_or("");
        let detail: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        assert_eq!(detail["id"], "fixture-a");
    }

    #[test]
    fn list_servers_refleche_l_etat_en_direct_et_le_filtre() {
        let state = test_state();
        {
            let mut servers = state.servers.lock().unwrap();
            servers.push(http_server("up-srv", 30_101));
            let mut down = http_server("down-srv", 30_102);
            down.state = SState::Down;
            servers.push(down);
        }
        let core = build_builder(&state).core();
        let call = |args: Value| {
            let body = json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": "list_servers", "arguments": args }
            })
            .to_string();
            let reply = core.dispatch(body.as_bytes()).unwrap();
            serde_json::from_slice::<Value>(&reply).unwrap()["result"]["structuredContent"].clone()
        };
        let full = call(json!({}));
        assert_eq!(full["stats"]["total"], 2);
        assert_eq!(full["servers"].as_array().unwrap().len(), 2);
        let ups = call(json!({ "state": "up" }));
        assert_eq!(ups["servers"].as_array().unwrap().len(), 1);
        assert_eq!(ups["servers"][0]["id"], "up-srv");
        let downs = call(json!({ "state": "down" }));
        assert_eq!(downs["servers"][0]["id"], "down-srv");
    }

    #[test]
    fn tools_validation_schema_avant_execution() {
        let state = test_state();
        let core = build_builder(&state).core();
        // server_detail sans id → -32602 avec issues, jamais le handler
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "server_detail", "arguments": {} }
        })
        .to_string();
        let reply = core.dispatch(body.as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        assert_eq!(v["error"]["code"], -32602, "{v}");
        assert!(!v["error"]["data"]["issues"].as_array().unwrap().is_empty());
    }

    #[test]
    fn journal_tool_renvoie_les_dernieres_entrees() {
        let state = test_state();
        manage::add_log(&state, "info", "entrée-1");
        manage::add_log(&state, "warn", "entrée-2");
        let core = build_builder(&state).core();
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "journal", "arguments": { "limit": 2 } }
        })
        .to_string();
        let reply = core.dispatch(body.as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        let entries = v["result"]["structuredContent"]["entries"]
            .as_array()
            .unwrap();
        assert_eq!(entries.len(), 2);
        // plus récent d'abord
        assert_eq!(entries[0]["msg"], "entrée-2");
        assert_eq!(entries[1]["msg"], "entrée-1");
    }

    #[test]
    fn toggle_par_mcp_change_letat_et_le_journal_gateway_se_remplit() {
        let state = test_state();
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("srv-t", 30_201));
        let core = build_builder(&state).core();
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "toggle_server", "arguments": { "id": "srv-t" } }
        })
        .to_string();
        let reply = core.dispatch(body.as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        assert_eq!(v["result"]["structuredContent"]["ok"], true, "{v}");
        // l'interrupteur a réellement bougé dans l'état (contrat dispatcher)
        let now_enabled = state.servers.lock().unwrap()[0].enabled;
        assert!(!now_enabled, "toggle via MCP doit couper le serveur");
        // le hook on_call a écrit dans le journal
        let log = lockv(&state.log);
        assert!(
            log.iter().any(|e| e.msg.contains("[gateway] tools/call")),
            "le journal doit raconter l'activité gateway"
        );
    }

    #[test]
    fn respond_dispatch_tools_list_avec_les_meta_litemcp() {
        let core = build_builder(&test_state()).core();
        let headers = hs(&[("content-type", "application/json")]);
        let (status, ctype, payload) =
            respond(&core, "POST", &headers, rpc("tools/list", 7).as_bytes());
        assert_eq!(status, 200);
        assert_eq!(ctype, "application/json");
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(v["id"], 7);
        assert!(v["result"]["tools"].as_array().unwrap().len() >= 28);
        assert_eq!(v["result"]["resultType"], "complete");
    }

    #[test]
    fn respond_sse_mono_evenement_quand_le_client_ne_veut_que_ca() {
        let core = build_builder(&test_state()).core();
        let headers = hs(&[
            ("content-type", "application/json"),
            ("accept", "text/event-stream"),
        ]);
        let (status, ctype, payload) = respond(&core, "POST", &headers, rpc("ping", 1).as_bytes());
        assert_eq!(status, 200);
        assert_eq!(ctype, "text/event-stream");
        let text = String::from_utf8_lossy(&payload).to_string();
        assert!(text.starts_with("event: message\ndata: "), "{text}");
        // le client JSON (défaut) reçoit du JSON brut
        let headers = hs(&[
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
        ]);
        let (_, ctype, _) = respond(&core, "POST", &headers, rpc("ping", 1).as_bytes());
        assert_eq!(ctype, "application/json");
    }

    #[test]
    fn respond_verification_en_tetes_sep_2243() {
        let core = build_builder(&test_state()).core();
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_servers", "arguments": {} }
        })
        .to_string();
        // en-têtes cohérents → réponse normale
        let headers = hs(&[
            ("content-type", "application/json"),
            ("mcp-method", "tools/call"),
            ("mcp-name", "list_servers"),
        ]);
        let (status, _, payload) = respond(&core, "POST", &headers, body.as_bytes());
        assert_eq!(status, 200);
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert!(v.get("result").is_some(), "{v}");
        // Mcp-Method incohérent avec le corps → -32020
        let headers = hs(&[("content-type", "application/json"), ("mcp-method", "ping")]);
        let (_, _, payload) = respond(&core, "POST", &headers, body.as_bytes());
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(v["error"]["code"], -32020);
        // duplicata d'en-tête → 400
        let headers = hs(&[
            ("content-type", "application/json"),
            ("mcp-method", "tools/call"),
            ("mcp-method", "ping"),
        ]);
        let (status, _, _) = respond(&core, "POST", &headers, body.as_bytes());
        assert_eq!(status, 400);
    }

    #[test]
    fn notification_202_via_respond() {
        let core = build_builder(&test_state()).core();
        let headers = hs(&[("content-type", "application/json")]);
        let (status, _, payload) = respond(
            &core,
            "POST",
            &headers,
            br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        );
        assert_eq!(status, 202);
        assert!(payload.is_empty());
    }

    // ---------- compléments de transport et de surface ----------

    #[test]
    fn respond_sans_accept_rend_du_json_par_defaut() {
        // L'absence d'Accept = aucun refus de négociation : le client JSON
        // naïf (curl, scripts) reçoit du JSON, jamais du SSE-surprise.
        let core = build_builder(&test_state()).core();
        let headers = hs(&[("content-type", "application/json")]);
        let (status, ctype, payload) = respond(&core, "POST", &headers, rpc("ping", 1).as_bytes());
        assert_eq!(status, 200);
        assert_eq!(ctype, "application/json");
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(v["id"], 1);
    }

    #[test]
    fn respond_refuse_content_type_manquant() {
        // POST sans Content-Type → 415, comme un Content-Type non-JSON
        let core = build_builder(&test_state()).core();
        let (status, _, payload) = respond(&core, "POST", &hs(&[]), b"{}");
        assert_eq!(status, 415);
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert!(v["error"]
            .as_str()
            .unwrap_or("")
            .contains("application/json"));
    }

    #[test]
    fn tool_outil_inconnu_repond_erreur_propre_sans_panic() {
        let state = test_state();
        let core = build_builder(&state).core();
        let body = json!({
            "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": { "name": "outil_qui_n_existe_pas", "arguments": {} }
        })
        .to_string();
        let reply = core.dispatch(body.as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        // le noyau litemcp répond en erreur (isError ou erreur JSON-RPC) —
        // l'essentiel : pas de panic, pas de 200 mute avec un résultat vide
        let is_err = v["error"].is_object() || v["result"]["isError"] == json!(true);
        assert!(is_err, "{v}");
    }

    #[test]
    fn lecture_ressource_uri_inconnue_repond_erreur() {
        let state = test_state();
        let core = build_builder(&state).core();
        let body = json!({
            "jsonrpc": "2.0", "id": 3, "method": "resources/read",
            "params": { "uri": "mcp-control://server/inexistant" }
        })
        .to_string();
        let reply = core.dispatch(body.as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        let is_err = v["error"].is_object() || v["result"]["isError"] == json!(true);
        assert!(is_err, "URI inconnue doit répondre en erreur : {v}");
    }

    #[test]
    fn tool_count_compte_le_catalogue_publie() {
        let core = build_builder(&test_state()).core();
        let n = tool_count(&core);
        assert!(n >= 28, "la surface complète fait au moins 28 outils : {n}");
    }

    /// AUDIT 02-gateway constat 2 : la liste blanche de `action_req` — seuls
    /// les champs déclarés sont transmis, l'action est posée en dernier et ne
    /// peut jamais être écrasée, même si le client la fournit.
    #[test]
    fn action_req_ne_transmet_que_la_liste_blanche_et_fixe_l_action() {
        let args = json!({
            "port": 3099,
            "transport": "http",
            "id": "srv",
            "action": "reset_state",
            "extra": { "a": 1 },
        });
        let req = action_req(
            "add",
            &args,
            &[
                "transport",
                "label",
                "port",
                "host",
                "path",
                "program",
                "args",
                "workdir",
            ],
        );
        assert_eq!(req["action"], "add", "l'action est fixée par le tool");
        assert_eq!(req["port"], 3099);
        assert_eq!(req["transport"], "http");
        // hors liste blanche : jamais transmis (clé réservée `id`, champ
        // d'une autre action, champ inconnu)
        assert!(req.get("id").is_none(), "id hors liste blanche : {req}");
        assert!(req.get("extra").is_none(), "champ inconnu : {req}");
        assert_eq!(req.as_object().unwrap().len(), 3, "{req}");
        // champ déclaré absent → clé non posée (pas de null artificiel)
        let req2 = action_req("scan", &json!({ "from": 1 }), &["from", "to"]);
        assert_eq!(req2["action"], "scan");
        assert_eq!(req2["from"], 1);
        assert!(req2.get("to").is_none(), "{req2}");
        // même un `action` client ne passe pas : la liste blanche ne le
        // contient jamais
        let req3 = action_req(
            "toggle",
            &json!({ "action": "reset_runtime", "id": "x" }),
            &["id"],
        );
        assert_eq!(
            req3["action"], "toggle",
            "l'action ne peut pas être écrasée"
        );
        assert_eq!(req3["id"], "x");
        assert_eq!(req3.as_object().unwrap().len(), 2, "{req3}");
    }

    // ---------- audit 02-gateway : constats 2, 3, 5 ----------

    /// corps tools/call → réponse JSON-RPC complète
    fn appeler(core: &ServerCore, outil: &str, args: &Value) -> Value {
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": args }
        });
        let reply = core.dispatch(body.to_string().as_bytes()).unwrap();
        serde_json::from_slice(&reply).unwrap()
    }

    /// Les tools d'action adossés au dispatcher, avec des arguments minimaux
    /// VALIDES (champs déclarés seulement) — la boucle d'injection s'en sert.
    fn tools_daction() -> Vec<(&'static str, Value)> {
        vec![
            ("toggle_server", json!({ "id": "cible" })),
            ("start_server", json!({ "id": "cible" })),
            ("stop_server", json!({ "id": "cible" })),
            ("remove_server", json!({ "id": "cible" })),
            ("set_start_command", json!({ "id": "cible" })),
            ("set_host", json!({ "id": "cible", "host": "127.0.0.1" })),
            ("toggle_tool", json!({ "id": "cible", "tool": "ping" })),
            (
                "set_auto_restart",
                json!({ "id": "cible", "enabled": false }),
            ),
            ("reorder_servers", json!({ "ids": ["cible"] })),
            ("add_server", json!({ "transport": "http", "port": 59999 })),
            ("scan_ports", json!({ "from": 1, "to": 2 })),
            ("scan_network", json!({ "from": 1, "to": 2 })),
            ("import_config", json!({ "text": "{\"mcpServers\":{}}" })),
            ("install_store_server", json!({ "id": "catalogue" })),
            ("ssh_save", json!({ "ip": "127.0.0.1", "user": "u" })),
            ("ssh_forget", json!({ "ip": "127.0.0.1" })),
            ("ssh_discover", json!({ "ip": "127.0.0.1" })),
        ]
    }

    /// Les actions NON exposées, avec un argument qui les rend observables si
    /// l'injection passait. open_path : chemin inexistant → même sans
    /// correctif, explorer ne s'ouvre pas sur la machine de test.
    /// Lot M1 : les 7 actions LOCALES d'authentification (droit `admin`) sont
    /// ajoutées ici — elles ne doivent être atteignables par AUCUN tool.
    fn injections_interdites() -> Vec<(&'static str, Value)> {
        vec![
            (
                "set_settings",
                json!({ "refresh_secs": 1234, "ui_bind": "0.0.0.0" }),
            ),
            (
                "set_notify",
                json!({ "webhook_url": "http://exemple.invalid/hook" }),
            ),
            ("set_autostart", json!({ "enabled": false })),
            ("reset_state", json!({ "what": "tout" })),
            ("reset_runtime", json!({})),
            ("open_path", json!({ "path": "Z:\\inexistant-pour-test" })),
            ("pair_list", json!({})),
            (
                "pair_approve",
                json!({ "pair_id": "00000000000000000000000000000000", "rights": ["execution"] }),
            ),
            (
                "pair_reject",
                json!({ "pair_id": "00000000000000000000000000000000" }),
            ),
            ("client_list", json!({})),
            (
                "client_set_scopes",
                json!({ "keyid": "mcc-a-0000000000000001", "rights": ["execution"] }),
            ),
            (
                "client_revoke",
                json!({ "keyid": "mcc-a-0000000000000001" }),
            ),
            (
                "client_rotate",
                json!({ "keyid": "mcc-a-0000000000000001", "new_keyid": "mcc-a-0000000000000002", "public_key": "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a" }),
            ),
            // Lot M3 : les décisions de confirmation sont locales elles aussi
            // (session `admin`) — aucun outil ne doit les atteindre.
            ("access_list", json!({})),
            (
                "confirm_approve",
                json!({ "request_id": "00000000000000000000000000000000", "mode": "window" }),
            ),
            (
                "confirm_deny",
                json!({ "request_id": "00000000000000000000000000000000" }),
            ),
            (
                "grant_revoke",
                json!({ "request_id": "00000000000000000000000000000000" }),
            ),
            // Lot M4 : appairage sortant de MCP Control avec un serveur LiteMCP
            // verrouillé (droit `admin`, action locale uniquement).
            (
                "server_pair",
                json!({ "id": "cible", "host": "127.0.0.1", "port": 30_901 }),
            ),
        ]
    }

    /// Instantané des réglages qu'une action interdite pourrait toucher.
    fn reglages_json(state: &Arc<AppState>) -> Value {
        let s = lockv(&state.settings);
        json!({
            "refresh_secs": s.refresh_secs,
            "scan_from": s.scan_from,
            "scan_to": s.scan_to,
            "ui_bind": s.ui_bind,
            "network_enabled": s.network_enabled,
            "network_ports": s.network_ports,
            "autostart": s.autostart,
            "server_order": s.server_order,
            "notify_desktop": s.notify.desktop,
            "notify_webhook_url": s.notify.webhook_url,
            "notify_method": s.notify.method,
            "notify_headers": s.notify.headers,
            "notify_states": s.notify.states,
            "notify_min_interval_secs": s.notify.min_interval_secs,
            "ssh_hosts": s.ssh_hosts.iter().map(|h| format!("{}@{}", h.user, h.ip)).collect::<Vec<_>>(),
        })
    }

    /// Instantané du journal runtime (crashs/relances — ce que reset_runtime vide).
    fn runtime_json(state: &Arc<AppState>) -> Value {
        crate::runtime::to_json(&lockv(&state.runtime))
    }

    /// AUDIT 02-gateway constat 2 (P0) : `action_req` recopiait TOUS les
    /// arguments du client — poser `"action"` sur un tool d'action exécutait
    /// une action non exposée (set_settings, reset_state, open_path…).
    /// Boucle obligatoire : TOUS les tools d'action à schéma × chacune des 6
    /// actions interdites → refus -32602 AVANT le handler, et AUCUN changement
    /// (réglages, liste de serveurs, journal runtime). Les 3 tools sans
    /// schéma (refresh, discover_peers, check_update) ne transmettent JAMAIS
    /// leurs arguments au dispatcher (`move |_args| do_action(&st,
    /// json!({"action": X}))`) : l'injection y est impossible par construction.
    #[test]
    fn injection_action_refusee_sur_tous_les_tools_daction() {
        let state = test_state();
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("cible", 30_901));
        lockv(&state.runtime)
            .entry("cible".to_string())
            .or_default()
            .push_event(crate::runtime::RuntimeEvent {
                ts: 1_000,
                id: "cible".into(),
                label: "cible".into(),
                kind: "crash".into(),
                detail: "test".into(),
            });
        let core = build_builder(&state).core();
        // critère du lot : la surface ne bouge pas
        assert_eq!(tool_count(&core), 30, "tools/list doit rester à 30 tools");

        let avant = (
            reglages_json(&state),
            fingerprint(&state),
            runtime_json(&state),
        );
        let mut essais = 0usize;
        for (outil, args) in tools_daction() {
            for (interdite, payload) in injections_interdites() {
                let mut arguments = args.as_object().cloned().unwrap();
                arguments.insert("action".into(), json!(interdite));
                for (k, v) in payload.as_object().unwrap() {
                    arguments.insert(k.clone(), v.clone());
                }
                let v = appeler(&core, outil, &Value::Object(arguments));
                essais += 1;
                assert_eq!(
                    v["error"]["code"], -32602,
                    "{outil} + action={interdite} doit être refusé par le schéma : {v}"
                );
                assert!(
                    !v["error"]["data"]["issues"].as_array().unwrap().is_empty(),
                    "issues attendues pour {outil} + {interdite} : {v}"
                );
            }
        }
        assert_eq!(
            essais,
            17 * injections_interdites().len(),
            "17 tools × toutes les injections interdites"
        );
        let apres = (
            reglages_json(&state),
            fingerprint(&state),
            runtime_json(&state),
        );
        assert_eq!(avant.0, apres.0, "réglages inchangés");
        assert_eq!(avant.1, apres.1, "liste de serveurs inchangée");
        assert_eq!(avant.2, apres.2, "journal runtime inchangé");
    }

    /// AUDIT 02-gateway constat 2 (bis) : la même faille par les AUTRES clés
    /// réservées du dispatcher — la racine `id` (lue pour toggle/start/kill/
    /// refresh) injectée sur des tools qui ne la déclarent pas, et des champs
    /// d'une autre action (`durable`, `host`, `refresh_secs`) injectés là où
    /// le schéma ne les annonce pas. Tout champ hors schéma → -32602.
    #[test]
    fn injection_champs_reserves_refusee_hors_schema() {
        let state = test_state();
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("cible", 30_902));
        lockv(&state.runtime)
            .entry("cible".to_string())
            .or_default()
            .push_event(crate::runtime::RuntimeEvent {
                ts: 1_000,
                id: "cible".into(),
                label: "cible".into(),
                kind: "crash".into(),
                detail: "test".into(),
            });
        let core = build_builder(&state).core();
        let avant = (
            reglages_json(&state),
            fingerprint(&state),
            runtime_json(&state),
        );
        for (outil, args) in [
            ("scan_ports", json!({ "from": 1, "to": 2, "id": "cible" })),
            ("scan_network", json!({ "from": 1, "to": 2, "id": "cible" })),
            (
                "import_config",
                json!({ "text": "{\"mcpServers\":{}}", "id": "cible" }),
            ),
            (
                "ssh_save",
                json!({ "ip": "127.0.0.1", "user": "u", "id": "cible" }),
            ),
            ("ssh_forget", json!({ "ip": "127.0.0.1", "id": "cible" })),
            ("ssh_discover", json!({ "ip": "127.0.0.1", "id": "cible" })),
            (
                "toggle_tool",
                json!({ "id": "cible", "tool": "ping", "durable": true }),
            ),
            ("remove_server", json!({ "id": "cible", "host": "autre" })),
            (
                "set_auto_restart",
                json!({ "id": "cible", "enabled": true, "refresh_secs": 999 }),
            ),
        ] {
            let v = appeler(&core, outil, &args);
            assert_eq!(
                v["error"]["code"], -32602,
                "{outil} : champ hors schéma doit être refusé : {v}"
            );
        }
        let apres = (
            reglages_json(&state),
            fingerprint(&state),
            runtime_json(&state),
        );
        assert_eq!(avant.0, apres.0, "réglages inchangés");
        assert_eq!(avant.1, apres.1, "liste de serveurs inchangée");
        assert_eq!(avant.2, apres.2, "journal runtime inchangé");
    }

    /// AUDIT 02-gateway constat 3 (P1) : `Accept: */*` (défaut de curl et de
    /// la plupart des libs — exemple curl du README) était refusé en 406.
    /// `*/*` = acceptable et servi en JSON ; `application/xml` reste refusé ;
    /// le joker ne déclenche jamais le SSE (réservé à `text/event-stream`).
    #[test]
    fn accept_joker_rend_du_json_et_xml_refuse() {
        let core = build_builder(&test_state()).core();
        let corps = rpc("ping", 1);
        // curl sans -H "Accept:" → */* → 200 JSON
        let (status, ctype, payload) = respond(
            &core,
            "POST",
            &hs(&[("content-type", "application/json"), ("accept", "*/*")]),
            corps.as_bytes(),
        );
        assert_eq!(status, 200, "*/* doit être accepté (défaut curl)");
        assert_eq!(ctype, "application/json", "*/* doit être servi en JSON");
        let v: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(v["id"], 1);
        // */* aux côtés de SSE → JSON (SSE seulement si demandé seul)
        let (_, ctype, _) = respond(
            &core,
            "POST",
            &hs(&[
                ("content-type", "application/json"),
                ("accept", "*/*, text/event-stream"),
            ]),
            corps.as_bytes(),
        );
        assert_eq!(ctype, "application/json", "le joker ne force pas le SSE");
        // application/xml → toujours 406
        let (status, _, _) = respond(
            &core,
            "POST",
            &hs(&[
                ("content-type", "application/json"),
                ("accept", "application/xml"),
            ]),
            corps.as_bytes(),
        );
        assert_eq!(status, 406, "application/xml doit rester refusé");
        // */*;q=0 : le joker est disqualifié → 406
        let (status, _, _) = respond(
            &core,
            "POST",
            &hs(&[("content-type", "application/json"), ("accept", "*/*;q=0")]),
            corps.as_bytes(),
        );
        assert_eq!(status, 406, "*/*;q=0 doit rester refusé");
    }

    /// AUDIT 02-gateway constat 5 (P3) : `set_start_command` annonce
    /// « retire avec program=null ». À l'audit, le schéma refusait `null`
    /// (-32602) — sur litemcp 0.9 un champ `.opt` sans défaut EST nullable
    /// (publié `type:[string,null]`, null = absence) : le refus n'est plus
    /// reproductible. Le retrait lui-même appartient au dispatcher
    /// (`set_start_cmd`, manage/actions/servers.rs — hors périmètre de ce lot).
    #[test]
    fn set_start_command_program_null_passe_la_validation() {
        let state = test_state();
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("cible", 30_903));
        let core = build_builder(&state).core();
        // le schéma publié annonce string OU null pour program (forme
        // anyOf de zod::nullable sur litemcp 0.9)
        let reply = core.dispatch(rpc("tools/list", 1).as_bytes()).unwrap();
        let v: Value = serde_json::from_slice(&reply).unwrap();
        let outil = v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "set_start_command")
            .expect("set_start_command absent de tools/list");
        assert_eq!(
            outil["inputSchema"]["properties"]["program"],
            json!({ "anyOf": [{ "type": "string" }, { "type": "null" }] }),
            "program doit être publié nullable : {}",
            outil["inputSchema"]["properties"]["program"]
        );
        // program:null passe la validation (jamais -32602) ; la réponse
        // appartient ensuite au dispatcher (isError, pas une erreur JSON-RPC)
        let v = appeler(
            &core,
            "set_start_command",
            &json!({ "id": "cible", "program": null }),
        );
        assert!(
            v["error"].is_null(),
            "program:null ne doit PAS être refusé par le schéma : {v}"
        );
    }

    // ---------- empreinte + proxy ----------

    #[test]
    fn fingerprint_change_avec_la_detection() {
        let state = test_state();
        let f0 = fingerprint(&state);
        state
            .servers
            .lock()
            .unwrap()
            .push(http_server("fp-a", 30_301));
        let f1 = fingerprint(&state);
        assert_ne!(f0, f1, "un serveur de plus doit changer l'empreinte");
        // toggle d'un outil : même serveur, empreinte différente
        state.servers.lock().unwrap()[0]
            .tools_disabled
            .push("ping".to_string());
        let f2 = fingerprint(&state);
        assert_ne!(f1, f2);
        // état identique reconstruit → même empreinte
        let f2_bis = fingerprint(&state);
        assert_eq!(f2, f2_bis);
    }

    #[test]
    fn proxy_target_refuse_les_etats_non_up_et_accepte_http_et_stdio() {
        let mut s = http_server("p", 30_401);
        // UP + HTTP → cible Http
        assert_eq!(
            proxy_target(&s).unwrap(),
            ProxyTarget::Http {
                host: "127.0.0.1".to_string(),
                port: 30_401,
                path: "/mcp".to_string(),
                tls: false,
                headers: Vec::new(),
            }
        );
        // DISABLED → refus
        s.enabled = false;
        assert!(proxy_target(&s).is_err());
        s.enabled = true;
        // DOWN → refus
        s.state = SState::Down;
        assert!(proxy_target(&s).is_err());
        s.state = SState::Up;
        // via_ssh : refus si host absent ; accepté si host présent
        s.via_ssh = true;
        assert!(proxy_target(&s).is_err());
        s.transport = Transport::Http {
            host: Some("192.0.2.50".to_string()),
            port: 30_401,
            path: "/mcp".to_string(),
            tls: false,
            headers: Vec::new(),
        };
        assert_eq!(
            proxy_target(&s).unwrap(),
            ProxyTarget::Ssh {
                host: "192.0.2.50".to_string(),
                port: 30_401,
                path: "/mcp".to_string(),
                tls: false,
                headers: Vec::new(),
            }
        );
        s = http_server("p", 30_401);
        // UP + stdio → cible Stdio
        s.transport = Transport::Stdio {
            program: "node".to_string(),
            args: vec![],
            workdir: None,
            env: Vec::new(),
        };
        assert_eq!(proxy_target(&s).unwrap(), ProxyTarget::Stdio);
        // stdio DISABLED / DOWN / via_ssh → refus
        s.enabled = false;
        assert!(proxy_target(&s).is_err());
        s.enabled = true;
        s.state = SState::Down;
        assert!(proxy_target(&s).is_err());
        s.state = SState::Up;
        s.via_ssh = true;
        assert!(proxy_target(&s).is_err());
        s.via_ssh = false;
        // bound_host prioritaire sur le host de config
        s.transport = Transport::Http {
            host: Some("192.0.2.99".to_string()),
            port: 30_402,
            path: "/mcp".to_string(),
            tls: false,
            headers: Vec::new(),
        };
        assert_eq!(
            proxy_target(&s).unwrap(),
            ProxyTarget::Http {
                host: "127.0.0.1".to_string(),
                port: 30_402,
                path: "/mcp".to_string(),
                tls: false,
                headers: Vec::new(),
            },
            "bound_host gagne"
        );
        s.bound_host = None;
        assert_eq!(
            proxy_target(&s).unwrap(),
            ProxyTarget::Http {
                host: "192.0.2.99".to_string(),
                port: 30_402,
                path: "/mcp".to_string(),
                tls: false,
                headers: Vec::new(),
            },
            "retour au host de config"
        );
    }

    #[test]
    fn call_server_tool_refuse_serveur_inconnu_et_outil_coupe() {
        let state = test_state();
        let mut s = http_server("srv-cut", 30_501);
        s.tools_disabled.push("ping".to_string());
        state.servers.lock().unwrap().push(s);
        let core = build_builder(&state).core();
        let call = |server: &str, tool: &str| {
            let body = json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": "call_server_tool",
                            "arguments": { "server": server, "tool": tool } }
            })
            .to_string();
            let reply = core.dispatch(body.as_bytes()).unwrap();
            serde_json::from_slice::<Value>(&reply).unwrap()
        };
        // serveur inconnu → isError avec message clair
        let v = call("inexistant", "ping");
        assert_eq!(v["result"]["isError"], true, "{v}");
        let err = v["result"]["structuredContent"]["error"].clone();
        assert!(
            err["message"]
                .as_str()
                .unwrap_or("")
                .contains("serveur inconnu"),
            "{err}"
        );
        // outil coupé dans l'UI → refus explicite AVANT tout appel réseau
        let v = call("srv-cut", "ping");
        let err = v["result"]["structuredContent"]["error"].clone();
        assert!(
            err["message"]
                .as_str()
                .unwrap_or("")
                .contains("coupé pour ce serveur"),
            "{err}"
        );
    }

    // ---------- droits par outil (lot M2, docs/auth.md §4) ----------

    /// Noyau « autorisation active » : même surface que le moteur, avec un
    /// vérificateur local. Les tests ci-dessous passent un contexte DÉJÀ établi
    /// à `dispatch_authenticated` — le vérificateur n'est jamais interrogé et
    /// aucun état global n'est touché (le slot du gateway reste vide en tests
    /// unitaires).
    fn core_avec_droits(state: &Arc<AppState>) -> ServerCore {
        build_builder(state)
            .verifier(Arc::new(SignatureVerifier::new(
                Arc::new(litemcp::auth::sign::TestKeyStore::new()),
                NonceCache::default(),
            )))
            .core()
    }

    /// `tools/call` avec une identité portant `droits` → (statut HTTP, réponse).
    fn appel_avec(core: &ServerCore, outil: &str, args: &Value, droits: &[&str]) -> (u16, Value) {
        let ctx = AuthContext::new("mcp-e2e", ProofMethod::Application)
            .with_rights(droits.iter().map(|d| d.to_string()));
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": args }
        })
        .to_string();
        let reply = core
            .dispatch_authenticated(body.as_bytes(), None, &ctx)
            .expect("une requête avec id rend toujours une réponse");
        (
            reply.status.code(),
            serde_json::from_slice(&reply.body).unwrap_or(Value::Null),
        )
    }

    /// `tools/list` pour une identité portant `droits` → noms publiés.
    fn liste_pour(core: &ServerCore, droits: &[&str]) -> Vec<String> {
        let ctx = AuthContext::new("mcp-e2e", ProofMethod::Application)
            .with_rights(droits.iter().map(|d| d.to_string()));
        let body = rpc("tools/list", 3);
        let reply = core
            .dispatch_authenticated(body.as_bytes(), None, &ctx)
            .expect("tools/list rend une réponse");
        let v: Value = serde_json::from_slice(&reply.body).unwrap();
        v["result"]["tools"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| t["name"].as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// La table est celle de `docs/auth.md` §4 : 10 / 10 / 10, aucun doublon.
    #[test]
    fn table_des_droits_dix_dix_dix_sans_doublon() {
        let mut par_droit = std::collections::BTreeMap::new();
        let mut noms = std::collections::HashSet::new();
        for (outil, droit) in TOOL_RIGHTS {
            assert!(!outil.is_empty());
            assert!(
                noms.insert(outil),
                "{outil} déclaré deux fois dans TOOL_RIGHTS"
            );
            *par_droit.entry(droit).or_insert(0usize) += 1;
        }
        assert_eq!(TOOL_RIGHTS.len(), 30, "la surface fait 30 outils");
        assert_eq!(par_droit.get("lecture"), Some(&10));
        assert_eq!(par_droit.get("pilotage"), Some(&10));
        assert_eq!(par_droit.get("execution"), Some(&10));
    }

    /// **Le test d'échec exigé par le lot** : un outil enregistré sans droit
    /// déclaré (ou une entrée de table sans outil) fait tomber ce test.
    #[test]
    fn tout_outil_enregistre_a_un_droit_declare() {
        let core = build_builder(&test_state()).core();
        let publies: std::collections::BTreeSet<String> =
            tools_list_names(&core).into_iter().collect();
        let declares: std::collections::BTreeSet<String> = TOOL_RIGHTS
            .iter()
            .map(|(outil, _)| (*outil).to_string())
            .collect();
        assert_eq!(
            publies, declares,
            "tout outil publié doit figurer dans TOOL_RIGHTS, et réciproquement"
        );
        assert_eq!(publies.len(), 30);
    }

    /// Un client `lecture` voit 10 outils, `pilotage` 10, `execution` 10 — et
    /// chaque nom publié porte bien le droit annoncé (C3).
    #[test]
    fn tools_list_filtre_selon_les_droits_de_l_appelant() {
        let core = core_avec_droits(&test_state());
        for droit in ["lecture", "pilotage", "execution"] {
            let vus = liste_pour(&core, &[droit]);
            assert_eq!(
                vus.len(),
                10,
                "un client {droit} doit voir 10 outils : {vus:?}"
            );
            for nom in &vus {
                let declare = TOOL_RIGHTS
                    .iter()
                    .find(|(outil, _)| outil == nom)
                    .map(|(_, d)| *d)
                    .unwrap_or("");
                assert_eq!(declare, droit, "{nom} publié pour un client {droit}");
            }
        }
        // deux droits → 20 outils
        assert_eq!(liste_pour(&core, &["lecture", "pilotage"]).len(), 20);
        // trois droits → toute la surface
        assert_eq!(
            liste_pour(&core, &["lecture", "pilotage", "execution"]).len(),
            30
        );
        // aucun droit (clé inerte) → rien du tout (échec fermé)
        assert!(liste_pour(&core, &[]).is_empty());
    }

    /// Critère du lot : `add_server` par un client `pilotage` → refus `-32023`
    /// ET handler non appelé (aucune entrée manuelle créée). Le même appel par
    /// un client `execution` passe : le refus vient bien du droit.
    #[test]
    fn add_server_par_un_client_pilotage_refuse_et_handler_non_appele() {
        let state = test_state();
        let core = core_avec_droits(&state);
        let empreinte_avant = fingerprint(&state);
        let args = json!({ "transport": "http", "port": 30_998, "label": "refus" });
        let (status, v) = appel_avec(&core, "add_server", &args, &["lecture", "pilotage"]);
        assert_eq!(status, 403, "droit insuffisant → 403 : {v}");
        assert_eq!(v["error"]["code"], -32023, "code JSON-RPC du refus : {v}");
        assert!(
            v["error"]["data"]["reason"].is_string(),
            "data.reason attendu : {v}"
        );
        assert!(
            state.servers.lock().unwrap().is_empty(),
            "le handler d'add_server ne doit PAS avoir tourné"
        );
        assert_eq!(
            fingerprint(&state),
            empreinte_avant,
            "aucun changement d'état après un refus de droit"
        );
        // un client `lecture` seul est refusé aussi (aucune élévation)
        let (status, _) = appel_avec(&core, "add_server", &args, &["lecture"]);
        assert_eq!(status, 403);
        assert!(state.servers.lock().unwrap().is_empty());
        // le même appel par un client `execution` passe (contrôle positif)
        let (status, v) = appel_avec(&core, "add_server", &args, &["execution"]);
        assert_eq!(
            status, 200,
            "un client execution doit pouvoir ajouter : {v}"
        );
        assert_eq!(v["result"]["structuredContent"]["ok"], true, "{v}");
        assert_eq!(
            state.servers.lock().unwrap().len(),
            1,
            "l'entrée doit exister après le contrôle positif"
        );
    }

    /// Un outil qui n'existe pas dans la table reste refusé même à un client
    /// `execution` : c'est l'échec fermé de la lib (§4).
    #[test]
    fn outil_hors_table_refuse_meme_a_un_client_execution() {
        let state = test_state();
        let core = core_avec_droits(&state);
        let (status, v) = appel_avec(
            &core,
            "outil_qui_n_existe_pas",
            &json!({}),
            &["lecture", "pilotage", "execution"],
        );
        assert!(
            status == 403 || v["error"].is_object() || v["result"]["isError"] == json!(true),
            "un outil inconnu ne doit jamais rendre un résultat : {v}"
        );
    }

    #[test]
    fn signature_created_extrait_horodatage_ou_refuse_doublon() {
        let ok = vec![(
            "signature-input".to_string(),
            r#"sig1=("@method" "@path");created=1763740000;nonce="n1";keyid="mcc-a-0000000000000001";alg="ed25519";tag="litemcp-auth-v1""#.to_string(),
        )];
        assert_eq!(signature_created(&ok), Some(1763740000));
        let doublon = vec![ok[0].clone(), ok[0].clone()];
        assert_eq!(signature_created(&doublon), None);
        let invalide = vec![(
            "signature-input".to_string(),
            r#"sig1=("@method");created=abc;nonce="n1""#.to_string(),
        )];
        assert_eq!(signature_created(&invalide), None);
        assert_eq!(signature_created(&[]), None);
    }

    /// Course corrigée (CI Linux, 401 au lieu de 403) : `BOOT_TS` est initialisé au premier appel ;
    /// si un test signait avant, la seconde pouvait changer entre sa signature et l'initialisation
    /// (`created < boot_ts`). `test_state()` initialise donc `BOOT_TS` avant toute signature.
    #[test]
    fn test_state_initialise_boot_ts_avant_toute_signature() {
        let _ = test_state();
        assert!(
            BOOT_TS.get().is_some(),
            "test_state() doit initialiser BOOT_TS"
        );
        // Une signature créée après `test_state()` n'est jamais antérieure au démarrage.
        assert!(crate::types::now_ts() >= boot_ts());
    }

    #[test]
    fn requete_signee_avant_boot_ts_refusee_en_401_uniforme() {
        use litemcp::auth::sign::{RequestToSign, Signer, SigningKey};

        let state = test_state();
        let sk = SigningKey::generate();
        let pub_hex = crate::crypto::hex(&sk.verifying_key().to_bytes());
        let keyid = "mcc-r2-0000000000000001";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid.to_string(),
                    "test-r2".to_string(),
                    pub_hex,
                    vec!["lecture".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client inséré");
        }
        let verifier: Arc<dyn litemcp::auth::Verifier> = Arc::new(SignatureVerifier::new(
            Arc::new(crate::auth::RegistryStore {
                state: Arc::clone(&state),
            }),
            NonceCache::default(),
        ));
        let core = build_builder(&state).verifier(verifier).core();
        let signer = Signer::new(sk).with_keyid(keyid);
        let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let now = crate::types::now_ts();
        let boot = now;

        let sign_at = |ts: u64, nonce: [u8; 16]| -> Vec<(String, String)> {
            let base = [
                ("Content-Type", "application/json"),
                ("Mcp-Method", "tools/list"),
            ];
            let req = RequestToSign::new("POST", "/mcp", "127.0.0.1:5090", &base, body);
            let mut hdrs = vec![
                ("host".to_string(), "127.0.0.1:5090".to_string()),
                ("content-type".to_string(), "application/json".to_string()),
                ("mcp-method".to_string(), "tools/list".to_string()),
            ];
            for (n, v) in signer.headers_at(&req, ts, &nonce).iter() {
                hdrs.push((n.to_ascii_lowercase(), v.to_string()));
            }
            hdrs
        };

        // created = boot - 1 : signature valide dans ±60 s, MAIS antérieure au boot → 401
        let avant = sign_at(boot.saturating_sub(1), [0x11u8; 16]);
        let rep_avant = respond_auth(&core, "/mcp", "POST", &avant, body, false, Some(boot));
        assert_eq!(rep_avant.status, 401, "created < boot_ts doit rendre 401");
        let v_avant: Value = serde_json::from_slice(&rep_avant.body).expect("json 401");
        assert_eq!(v_avant["error"]["code"], -32600);
        assert_eq!(v_avant["error"]["message"], "unauthorized");
        assert!(
            rep_avant
                .headers
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case("www-authenticate")),
            "WWW-Authenticate attendu sur 401"
        );

        // created == boot : autorisé → 200
        let egal = sign_at(boot, [0x22u8; 16]);
        let rep_egal = respond_auth(&core, "/mcp", "POST", &egal, body, false, Some(boot));
        assert_eq!(rep_egal.status, 200, "created == boot_ts doit passer");
    }

    fn parse_signed_http(raw: &str) -> (Vec<(String, String)>, Vec<u8>) {
        let (head, body) = raw.split_once("\r\n\r\n").expect("requête HTTP valide");
        let headers = head
            .lines()
            .skip(1)
            .filter_map(|l| {
                let (n, v) = l.split_once(':')?;
                Some((n.trim().to_ascii_lowercase(), v.trim().to_string()))
            })
            .collect();
        (headers, body.as_bytes().to_vec())
    }

    #[test]
    fn serve_hybrid_stdio_couvre_tous_les_serveurs_de_la_boutique() {
        use litemcp::auth::sign::{Signer, SigningKey};

        let state = test_state();
        let sk_read = SigningKey::generate();
        let keyid_read = "mcc-st01-0000000000000001";
        let sk_exec = SigningKey::generate();
        let keyid_exec = "mcc-st02-0000000000000002";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_read.to_string(),
                    "boutique-read".to_string(),
                    crate::crypto::hex(&sk_read.verifying_key().to_bytes()),
                    vec!["lecture".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client lecture inséré");
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_exec.to_string(),
                    "boutique-exec".to_string(),
                    crate::crypto::hex(&sk_exec.verifying_key().to_bytes()),
                    vec!["lecture".to_string(), "execution".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client execution inséré");
        }
        let ident_read = crate::bridge::Identite {
            keyid: keyid_read.to_string(),
            signer: Signer::new(sk_read).with_keyid(keyid_read),
        };
        let ident_exec = crate::bridge::Identite {
            keyid: keyid_exec.to_string(),
            signer: Signer::new(sk_exec).with_keyid(keyid_exec),
        };

        let items: Vec<&crate::manage::StoreItem> = crate::manage::STORE
            .iter()
            .chain(crate::store_aitmpl::STORE_AITMPL.iter())
            .chain(crate::store_glama::STORE_GLAMA.iter())
            .chain(crate::store_github::STORE_GITHUB.iter())
            .collect();
        assert_eq!(items.len(), 94, "la boutique doit contenir 94 serveurs");
        {
            let mut servers = lockv(&state.servers);
            for it in &items {
                servers.push(Server {
                    id: format!("store-{}", it.id),
                    label: it.name.to_string(),
                    transport: Transport::Stdio {
                        program: it.program.to_string(),
                        args: it.args.iter().map(|a| a.to_string()).collect(),
                        workdir: None,
                        env: Vec::new(),
                    },
                    origin: Origin::Manual,
                    enabled: true,
                    auto_restart: true,
                    favorite: false,
                    state: SState::Up,
                    pid: Some(4242),
                    bound_host: None,
                    server_name: Some(it.name.to_string()),
                    version: Some("1.0.0".to_string()),
                    protocol: Some("2024-11-05".to_string()),
                    sse: false,
                    sse_endpoint: false,
                    ws: false,
                    lang: None,
                    framework: None,
                    in_container: false,
                    container_name: None,
                    via_ssh: false,
                    tools: vec![
                        crate::types::ToolInfo {
                            name: "tool_ok".to_string(),
                            desc: "outil actif".to_string(),
                            input_schema: Some(json!({"type": "object", "properties": {}})),
                        },
                        crate::types::ToolInfo {
                            name: "tool_off".to_string(),
                            desc: "outil désactivé".to_string(),
                            input_schema: None,
                        },
                    ],
                    latency_ms: Some(5),
                    last_seen_ts: Some(crate::types::now_ts()),
                    last_error: None,
                    start_cmd: None,
                    tools_disabled: vec!["tool_off".to_string()],
                });
            }
        }

        let authority = "127.0.0.1:5090";
        for it in &items {
            let sid = format!("store-{}", it.id);
            let path = format!("/mcp/s/{sid}");

            // 1. Sans signature → 401
            let unsigned_hdrs = vec![
                ("host".to_string(), authority.to_string()),
                ("content-type".to_string(), "application/json".to_string()),
                ("accept".to_string(), "application/json".to_string()),
            ];
            let rep_unauth = serve_hybrid_stdio(
                &state,
                &sid,
                "POST",
                &path,
                &unsigned_hdrs,
                br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
                false,
                None,
            );
            assert_eq!(
                rep_unauth.status, 401,
                "{sid} sans signature doit rendre 401"
            );

            // 2. initialize → 200
            let init_rpc = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
            let raw = crate::bridge::construire_requete(
                &ident_read,
                authority,
                &path,
                &init_rpc,
                "initialize",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 200, "{sid} initialize");
            let v: Value = serde_json::from_slice(&rep.body).unwrap();
            assert_eq!(v["result"]["serverInfo"]["name"], json!(it.name));

            // 3. ping → 200
            let ping_rpc = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"});
            let raw =
                crate::bridge::construire_requete(&ident_read, authority, &path, &ping_rpc, "ping")
                    .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 200, "{sid} ping");

            // 4. notifications/initialized → 202
            let notif_rpc = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
            let raw = crate::bridge::construire_requete(
                &ident_read,
                authority,
                &path,
                &notif_rpc,
                "notifications/initialized",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 202, "{sid} notifications/initialized");
            assert!(rep.body.is_empty(), "{sid} 202 sans corps");

            // 5. tools/list → 200 avec filtrage tools_disabled
            let list_rpc = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}});
            let raw = crate::bridge::construire_requete(
                &ident_read,
                authority,
                &path,
                &list_rpc,
                "tools/list",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 200, "{sid} tools/list");
            let v: Value = serde_json::from_slice(&rep.body).unwrap();
            let names: Vec<&str> = v["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|t| t["name"].as_str())
                .collect();
            assert_eq!(names, vec!["tool_ok"], "{sid} doit filtrer tool_off");

            // 6. tools/call avec droit lecture seul → 403
            let call_rpc = json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "tool_ok", "arguments": {} }
            });
            let raw = crate::bridge::construire_requete(
                &ident_read,
                authority,
                &path,
                &call_rpc,
                "tools/call",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 403, "{sid} tools/call sans execution → 403");

            // 7. Serveur DISABLED → refus -32023 sur tools/list et tools/call
            {
                let mut servers = lockv(&state.servers);
                if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
                    s.enabled = false;
                }
            }
            let raw = crate::bridge::construire_requete(
                &ident_read,
                authority,
                &path,
                &list_rpc,
                "tools/list",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 200, "{sid} DISABLED tools/list");
            let v: Value = serde_json::from_slice(&rep.body).unwrap();
            assert_eq!(v["error"]["code"], json!(-32023), "{sid} DISABLED : {v}");

            let raw = crate::bridge::construire_requete(
                &ident_exec,
                authority,
                &path,
                &call_rpc,
                "tools/call",
            )
            .unwrap();
            let (hdrs, body) = parse_signed_http(&raw);
            let rep = serve_hybrid_stdio(&state, &sid, "POST", &path, &hdrs, &body, false, None);
            assert_eq!(rep.status, 200, "{sid} DISABLED tools/call");
            let v: Value = serde_json::from_slice(&rep.body).unwrap();
            assert_eq!(v["error"]["code"], json!(-32023), "{sid} DISABLED : {v}");

            {
                let mut servers = lockv(&state.servers);
                if let Some(s) = servers.iter_mut().find(|s| s.id == sid) {
                    s.enabled = true;
                }
            }
        }
    }

    #[test]
    fn hybride_stdio_et_call_server_tool_executent_un_outil_reel() {
        use litemcp::auth::sign::{Signer, SigningKey};

        let state = test_state();
        let sk = SigningKey::generate();
        let keyid = "mcc-run1-0000000000000001";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid.to_string(),
                    "hybrid-runner".to_string(),
                    crate::crypto::hex(&sk.verifying_key().to_bytes()),
                    vec!["lecture".to_string(), "execution".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client inséré");
        }
        let ident = crate::bridge::Identite {
            keyid: keyid.to_string(),
            signer: Signer::new(sk).with_keyid(keyid),
        };

        {
            let mut servers = lockv(&state.servers);
            servers.push(Server {
                id: "store-github".to_string(),
                label: "GitHub".to_string(),
                transport: Transport::Stdio {
                    program: "npx".to_string(),
                    args: vec![
                        "-y".to_string(),
                        "@modelcontextprotocol/server-github".to_string(),
                    ],
                    workdir: None,
                    env: Vec::new(),
                },
                origin: Origin::Manual,
                enabled: true,
                auto_restart: true,
                favorite: false,
                state: SState::Up,
                pid: Some(9001),
                bound_host: None,
                server_name: Some("github-mcp".to_string()),
                version: Some("1.0.0".to_string()),
                protocol: Some("2024-11-05".to_string()),
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container: false,
                container_name: None,
                via_ssh: false,
                tools: vec![
                    crate::types::ToolInfo {
                        name: "search_repositories".to_string(),
                        desc: "chercher des dépôts".to_string(),
                        input_schema: None,
                    },
                    crate::types::ToolInfo {
                        name: "delete_repo".to_string(),
                        desc: "supprimer un dépôt".to_string(),
                        input_schema: None,
                    },
                ],
                latency_ms: Some(3),
                last_seen_ts: Some(crate::types::now_ts()),
                last_error: None,
                start_cmd: None,
                tools_disabled: vec!["delete_repo".to_string()],
            });
        }

        let handle = crate::probe::test_stdio_handle_with_mock(|req| {
            let id = req.get("id")?.clone();
            let name = req
                .pointer("/params/name")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let query = req
                .pointer("/params/arguments/query")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": format!("ok:{name}:{query}") }]
                }
            }))
        });
        lockv(&state.children).insert("store-github".to_string(), handle);

        // 1. Exécution via POST /mcp/s/store-github (pont hybride signé Ed25519)
        // GW-C01 : le premier appel crée une demande d'approbation humaine (403) ;
        // après approbation locale (`once`), la reprise s'exécute en 200.
        let call_ok = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": { "name": "search_repositories", "arguments": { "query": "litemcp" } }
        });
        let raw_pending = crate::bridge::construire_requete(
            &ident,
            "127.0.0.1:5090",
            "/mcp/s/store-github",
            &call_ok,
            "tools/call",
        )
        .unwrap();
        let (hdrs_p, body_p) = parse_signed_http(&raw_pending);
        let rep_p = serve_hybrid_stdio(
            &state,
            "store-github",
            "POST",
            "/mcp/s/store-github",
            &hdrs_p,
            &body_p,
            false,
            None,
        );
        assert_eq!(
            rep_p.status, 403,
            "confirmation humaine attendue avant exécution"
        );
        let snap = crate::auth::confirm::list(&state, crate::auth::confirm::Actor::LocalAdmin);
        let req_id = snap["pending"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["keyid"] == ident.keyid)
                    .and_then(|e| e["id"].as_str())
            })
            .expect("demande en attente attendue")
            .to_string();
        crate::auth::confirm::approve(
            &state,
            &req_id,
            "once",
            crate::auth::confirm::Actor::LocalAdmin,
        )
        .unwrap();
        let raw = crate::bridge::construire_requete(
            &ident,
            "127.0.0.1:5090",
            "/mcp/s/store-github",
            &call_ok,
            "tools/call",
        )
        .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(
            &state,
            "store-github",
            "POST",
            "/mcp/s/store-github",
            &hdrs,
            &body,
            false,
            None,
        );
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        assert_eq!(
            v["result"]["content"][0]["text"],
            json!("ok:search_repositories:litemcp"),
            "{v}"
        );

        // Outil désactivé refusé via /mcp/s/store-github
        let call_off = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": { "name": "delete_repo", "arguments": {} }
        });
        let raw = crate::bridge::construire_requete(
            &ident,
            "127.0.0.1:5090",
            "/mcp/s/store-github",
            &call_off,
            "tools/call",
        )
        .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(
            &state,
            "store-github",
            "POST",
            "/mcp/s/store-github",
            &hdrs,
            &body,
            false,
            None,
        );
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        assert_eq!(v["error"]["code"], json!(-32023), "{v}");

        // 2. Exécution via call_server_tool sur POST /mcp
        let core = build_builder(&state).core();
        let req_ok = json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "tools/call",
            "params": {
                "name": "call_server_tool",
                "arguments": {
                    "server": "store-github",
                    "tool": "search_repositories",
                    "arguments": { "query": "gateway" }
                }
            }
        })
        .to_string();
        let rep_gw = core.dispatch(req_ok.as_bytes()).unwrap();
        let v_gw: Value = serde_json::from_slice(&rep_gw).unwrap();
        assert_ne!(v_gw["result"]["isError"], json!(true), "{v_gw}");
        assert!(
            v_gw.to_string().contains("ok:search_repositories:gateway"),
            "résultat outil stdio attendu via call_server_tool : {v_gw}"
        );

        // Outil désactivé refusé via call_server_tool
        let req_off = json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "tools/call",
            "params": {
                "name": "call_server_tool",
                "arguments": {
                    "server": "store-github",
                    "tool": "delete_repo"
                }
            }
        })
        .to_string();
        let rep_off = core.dispatch(req_off.as_bytes()).unwrap();
        let v_off: Value = serde_json::from_slice(&rep_off).unwrap();
        assert_eq!(v_off["result"]["isError"], json!(true), "{v_off}");
        assert!(
            v_off["result"]["structuredContent"]["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains("coupé pour ce serveur"),
            "{v_off}"
        );
    }

    #[test]
    fn pont_hybride_accepte_serveur_via_ssh() {
        use litemcp::auth::sign::{Signer, SigningKey};

        let state = test_state();
        let sk_exec = SigningKey::generate();
        let keyid_exec = "mcc-ssh1-0000000000000001";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_exec.to_string(),
                    "ssh-client".to_string(),
                    crate::crypto::hex(&sk_exec.verifying_key().to_bytes()),
                    vec!["lecture".to_string(), "execution".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client execution inséré");
        }
        let ident = crate::bridge::Identite {
            keyid: keyid_exec.to_string(),
            signer: Signer::new(sk_exec).with_keyid(keyid_exec),
        };
        {
            let mut servers = lockv(&state.servers);
            servers.push(Server {
                id: "ssh-srv-1".to_string(),
                label: "Remote Echo".to_string(),
                transport: Transport::Http {
                    host: Some("192.0.2.50".to_string()),
                    port: 30_500,
                    path: "/mcp".to_string(),
                    tls: false,
                    headers: Vec::new(),
                },
                origin: Origin::Discovered,
                enabled: true,
                auto_restart: false,
                favorite: false,
                state: SState::Up,
                pid: None,
                bound_host: None,
                server_name: Some("Remote Echo".to_string()),
                version: Some("1.0.0".to_string()),
                protocol: Some("2024-11-05".to_string()),
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container: false,
                container_name: None,
                via_ssh: true,
                tools: vec![
                    crate::types::ToolInfo {
                        name: "echo".to_string(),
                        desc: "echo distant".to_string(),
                        input_schema: Some(json!({"type": "object", "properties": {}})),
                    },
                    crate::types::ToolInfo {
                        name: "secret".to_string(),
                        desc: "outil coupé".to_string(),
                        input_schema: None,
                    },
                ],
                latency_ms: Some(12),
                last_seen_ts: Some(crate::types::now_ts()),
                last_error: None,
                start_cmd: None,
                tools_disabled: vec!["secret".to_string()],
            });
        }

        let authority = "127.0.0.1:5090";
        let path = "/mcp/s/ssh-srv-1";

        let init_rpc = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
        let raw =
            crate::bridge::construire_requete(&ident, authority, path, &init_rpc, "initialize")
                .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(&state, "ssh-srv-1", "POST", path, &hdrs, &body, false, None);
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], json!("Remote Echo"));

        let ping_rpc = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"});
        let raw =
            crate::bridge::construire_requete(&ident, authority, path, &ping_rpc, "ping").unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(&state, "ssh-srv-1", "POST", path, &hdrs, &body, false, None);
        assert_eq!(rep.status, 200);

        let list_rpc = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}});
        let raw =
            crate::bridge::construire_requete(&ident, authority, path, &list_rpc, "tools/list")
                .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(&state, "ssh-srv-1", "POST", path, &hdrs, &body, false, None);
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        let names: Vec<&str> = v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(names, vec!["echo"], "secret doit être filtré : {v}");

        let call_off = json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "secret", "arguments": {} }
        });
        let raw =
            crate::bridge::construire_requete(&ident, authority, path, &call_off, "tools/call")
                .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(&state, "ssh-srv-1", "POST", path, &hdrs, &body, false, None);
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        assert_eq!(v["error"]["code"], json!(-32023), "{v}");

        // machine SSH non enregistrée → après confirmation humaine, erreur explicite -32000 sans lancer ssh
        let call_on = json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "echo", "arguments": {"msg": "hi"} }
        });
        let raw_p =
            crate::bridge::construire_requete(&ident, authority, path, &call_on, "tools/call")
                .unwrap();
        let (hdrs_p, body_p) = parse_signed_http(&raw_p);
        let rep_p = serve_hybrid_stdio(
            &state,
            "ssh-srv-1",
            "POST",
            path,
            &hdrs_p,
            &body_p,
            false,
            None,
        );
        assert_eq!(
            rep_p.status, 403,
            "confirmation humaine attendue sur pont SSH"
        );
        let snap = crate::auth::confirm::list(&state, crate::auth::confirm::Actor::LocalAdmin);
        let req_id = snap["pending"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["keyid"] == ident.keyid)
                    .and_then(|e| e["id"].as_str())
            })
            .expect("demande en attente attendue")
            .to_string();
        crate::auth::confirm::approve(
            &state,
            &req_id,
            "once",
            crate::auth::confirm::Actor::LocalAdmin,
        )
        .unwrap();
        let raw =
            crate::bridge::construire_requete(&ident, authority, path, &call_on, "tools/call")
                .unwrap();
        let (hdrs, body) = parse_signed_http(&raw);
        let rep = serve_hybrid_stdio(&state, "ssh-srv-1", "POST", path, &hdrs, &body, false, None);
        assert_eq!(rep.status, 200);
        let v: Value = serde_json::from_slice(&rep.body).unwrap();
        assert_eq!(v["error"]["code"], json!(-32000), "{v}");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains("machine SSH non enregistrée"),
            "{v}"
        );
    }

    #[test]
    fn pont_hybride_sep2243_whitelist_et_journal_audit() {
        use litemcp::auth::sign::{RequestToSign, Signer, SigningKey};

        let _ = boot_ts();
        let dir = std::env::temp_dir().join(format!(
            "mcc-hyb-audit-{}-{}",
            std::process::id(),
            crate::types::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json").to_string_lossy().to_string();
        std::fs::write(&cfg_path, r#"{"servers":[]}"#).unwrap();

        let mut base = match Arc::try_unwrap(test_state()) {
            Ok(s) => s,
            Err(_) => panic!("test_state unique attendu"),
        };
        base.config_path = cfg_path;
        let state = Arc::new(base);

        let sk_read = SigningKey::generate();
        let keyid_read = "mcc-aud1-0000000000000001";
        let sk_exec = SigningKey::generate();
        let keyid_exec = "mcc-aud2-0000000000000002";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_read.to_string(),
                    "aud-read".to_string(),
                    crate::crypto::hex(&sk_read.verifying_key().to_bytes()),
                    vec!["lecture".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .unwrap();
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_exec.to_string(),
                    "aud-exec".to_string(),
                    crate::crypto::hex(&sk_exec.verifying_key().to_bytes()),
                    vec!["lecture".to_string(), "execution".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .unwrap();
        }
        {
            let mut servers = lockv(&state.servers);
            servers.push(Server {
                id: "store-fs".to_string(),
                label: "FS".to_string(),
                transport: Transport::Stdio {
                    program: "npx".to_string(),
                    args: vec!["-y".to_string(), "fs".to_string()],
                    workdir: None,
                    env: Vec::new(),
                },
                origin: Origin::Manual,
                enabled: true,
                auto_restart: true,
                favorite: false,
                state: SState::Up,
                pid: Some(1234),
                bound_host: None,
                server_name: Some("fs".to_string()),
                version: Some("1.0.0".to_string()),
                protocol: Some("2024-11-05".to_string()),
                sse: false,
                sse_endpoint: false,
                ws: false,
                lang: None,
                framework: None,
                in_container: false,
                container_name: None,
                via_ssh: false,
                tools: vec![crate::types::ToolInfo {
                    name: "read_file".to_string(),
                    desc: "lit".to_string(),
                    input_schema: None,
                }],
                latency_ms: Some(2),
                last_seen_ts: Some(crate::types::now_ts()),
                last_error: None,
                start_cmd: None,
                tools_disabled: Vec::new(),
            });
        }

        let authority = "127.0.0.1:5090";
        let path = "/mcp/s/store-fs";
        let ident_read = crate::bridge::Identite {
            keyid: keyid_read.to_string(),
            signer: Signer::new(sk_read).with_keyid(keyid_read),
        };
        let ident_exec = crate::bridge::Identite {
            keyid: keyid_exec.to_string(),
            signer: Signer::new(sk_exec).with_keyid(keyid_exec),
        };

        // 1a. Requête signée avec Mcp-Method = ping mais corps JSON = tools/call → 401 (rejetée dès le vérificateur)
        let forged_body =
            br#"{"jsonrpc":"2.0","id":77,"method":"tools/call","params":{"name":"read_file"}}"#;
        let base_hdrs = [("Content-Type", "application/json"), ("Mcp-Method", "ping")];
        let rts = RequestToSign::new("POST", path, authority, &base_hdrs, forged_body);
        let mut hdrs = vec![
            ("host".to_string(), authority.to_string()),
            ("content-type".to_string(), "application/json".to_string()),
            ("mcp-method".to_string(), "ping".to_string()),
        ];
        for (n, v) in ident_exec.signer.headers(&rts).iter() {
            hdrs.push((n.to_ascii_lowercase(), v.to_string()));
        }
        let rep_forged = serve_hybrid_stdio(
            &state,
            "store-fs",
            "POST",
            path,
            &hdrs,
            forged_body,
            false,
            None,
        );
        assert!(
            rep_forged.status == 401 || rep_forged.status == 200,
            "statut attendu 401 ou 200/-32020 : {}",
            rep_forged.status
        );
        if rep_forged.status == 200 {
            let v_sep: Value = serde_json::from_slice(&rep_forged.body).unwrap();
            assert_eq!(v_sep["error"]["code"], json!(-32020));
        }

        // 1b. Mode legacy (non signé) avec Mcp-Method incohérent → -32020 par serve_hybrid_stdio
        crate::audit::begin_mcp_request();
        let legacy_hdrs = vec![
            ("host".to_string(), authority.to_string()),
            ("content-type".to_string(), "application/json".to_string()),
            ("mcp-method".to_string(), "ping".to_string()),
        ];
        let rep_sep = serve_hybrid_stdio(
            &state,
            "store-fs",
            "POST",
            path,
            &legacy_hdrs,
            forged_body,
            true,
            None,
        );
        assert_eq!(rep_sep.status, 200);
        let v_sep: Value = serde_json::from_slice(&rep_sep.body).unwrap();
        assert_eq!(
            v_sep["error"]["code"],
            json!(-32020),
            "SEP-2243 attendu : {v_sep}"
        );
        let d_sep = crate::audit::take().expect("décision audit attendue sur refus SEP-2243");
        assert_eq!(d_sep.verdict, "approval_denied");
        assert_eq!(d_sep.reason, "header_mismatch");

        // 2. resources/read par un client `lecture` seul → 403 right_missing
        crate::audit::begin_mcp_request();
        let res_rpc = json!({
            "jsonrpc": "2.0",
            "id": 78,
            "method": "resources/read",
            "params": { "uri": "file:///secret" }
        });
        let raw_res = crate::bridge::construire_requete(
            &ident_read,
            authority,
            path,
            &res_rpc,
            "resources/read",
        )
        .unwrap();
        let (hdrs_res, body_res) = parse_signed_http(&raw_res);
        let rep_res = serve_hybrid_stdio(
            &state, "store-fs", "POST", path, &hdrs_res, &body_res, false, None,
        );
        assert_eq!(rep_res.status, 403, "resources/read doit exiger execution");
        let d_res = crate::audit::take().expect("décision audit attendue sur right_missing");
        assert_eq!(d_res.verdict, "right_missing");
        assert_eq!(d_res.keyid.as_deref(), Some(keyid_read));

        // 3. Méthode RPC hors whitelist (logging/setLevel) → -32601
        crate::audit::begin_mcp_request();
        let unk_body =
            br#"{"jsonrpc":"2.0","id":79,"method":"logging/setLevel","params":{"level":"debug"}}"#;
        let unk_hdrs_legacy = vec![
            ("host".to_string(), authority.to_string()),
            ("content-type".to_string(), "application/json".to_string()),
        ];
        let rep_unk = serve_hybrid_stdio(
            &state,
            "store-fs",
            "POST",
            path,
            &unk_hdrs_legacy,
            unk_body,
            true,
            None,
        );
        assert_eq!(rep_unk.status, 200);
        let v_unk: Value = serde_json::from_slice(&rep_unk.body).unwrap();
        assert_eq!(
            v_unk["error"]["code"],
            json!(-32601),
            "whitelist attendue : {v_unk}"
        );
        let d_unk =
            crate::audit::take().expect("décision audit attendue sur méthode hors whitelist");
        assert_eq!(d_unk.reason, "method_not_allowed");

        // 4. Notification JSON-RPC arbitraire sans `id` → 202 sans corps
        crate::audit::begin_mcp_request();
        let notif_custom = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 1}});
        let raw_notif = crate::bridge::construire_requete(
            &ident_exec,
            authority,
            path,
            &notif_custom,
            "notifications/cancelled",
        )
        .unwrap();
        let (hdrs_notif, body_notif) = parse_signed_http(&raw_notif);
        let rep_notif = serve_hybrid_stdio(
            &state,
            "store-fs",
            "POST",
            path,
            &hdrs_notif,
            &body_notif,
            false,
            None,
        );
        assert_eq!(rep_notif.status, 202);
        assert!(rep_notif.body.is_empty());
        let d_notif = crate::audit::take().expect("décision audit attendue sur notification 202");
        assert_eq!(d_notif.verdict, "allowed");
        assert_eq!(d_notif.keyid.as_deref(), Some(keyid_exec));

        // 5. GW-C01 : `tools/call` sur `/mcp/s/<id>` avec droit `execution`
        // DOIT passer par la confirmation humaine (403 -32023 approval_pending)
        // et ne jamais exécuter directement sans approbation locale.
        crate::auth::confirm::reset_store_for_tests();
        crate::audit::begin_mcp_request();
        let call_body_json = json!({
            "jsonrpc": "2.0",
            "id": 80,
            "method": "tools/call",
            "params": { "name": "read_file", "arguments": { "path": "test.txt" } }
        });
        let raw_call = crate::bridge::construire_requete(
            &ident_exec,
            authority,
            path,
            &call_body_json,
            "tools/call",
        )
        .unwrap();
        let (hdrs_call, body_call) = parse_signed_http(&raw_call);
        let rep_call = serve_hybrid_stdio(
            &state, "store-fs", "POST", path, &hdrs_call, &body_call, false, None,
        );
        assert_eq!(
            rep_call.status,
            403,
            "tools/call sur /mcp/s/<id> doit exiger confirmation humaine : {}",
            String::from_utf8_lossy(&rep_call.body)
        );
        let v_call: Value = serde_json::from_slice(&rep_call.body).unwrap();
        assert_eq!(v_call["error"]["code"], json!(-32023));
        assert_eq!(v_call["error"]["data"]["reason"], json!("approval_pending"));
        let d_call =
            crate::audit::take().expect("décision audit attendue sur approval_pending hybride");
        assert_eq!(d_call.verdict, "approval_pending");
        assert_eq!(d_call.reason, "approval_pending");
        assert_eq!(d_call.keyid.as_deref(), Some(keyid_exec));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "tls")]
    #[test]
    fn serve_hybrid_stdio_proxy_https_obsidian() {
        use litemcp::auth::sign::{Signer, SigningKey};
        use std::io::{Read, Write};

        let dir = std::env::temp_dir().join(format!(
            "mcc-gw-tls-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tls = crate::auth::net::load_or_create_server_tls(&dir, None, &[])
            .expect("certificat TLS test");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            let Ok((tcp, _)) = listener.accept() else {
                return;
            };
            let Ok(mut tls_stream) = crate::auth::net::accept_tls_stream(
                tcp,
                &tls.server_config,
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            ) else {
                return;
            };
            let mut raw = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut header_end = None;
            let mut cl = 0usize;
            while let Ok(n) = tls_stream.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&tmp[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        cl = String::from_utf8_lossy(&raw[..pos])
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse().ok())?
                            })
                            .unwrap_or(0);
                    }
                }
                if let Some(he) = header_end {
                    if raw.len() >= he + cl {
                        break;
                    }
                }
            }
            let he = header_end.unwrap_or(raw.len());
            let heads = String::from_utf8_lossy(&raw[..he]).to_ascii_lowercase();
            assert!(heads.contains("authorization: bearer dummy-obs-gw"));
            let body: Value = serde_json::from_slice(&raw[he..]).unwrap_or(Value::Null);
            let id = body.get("id").cloned().unwrap_or(json!(1));
            let payload = json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "content": [{ "type": "text", "text": "[\"Note.md\"]" }] }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = tls_stream.write_all(resp.as_bytes());
            let _ = tls_stream.flush();
        });

        let state = test_state();
        let sk_exec = SigningKey::generate();
        let keyid_exec = "mcc-obs1-0000000000000001";
        {
            let mut st = lockv(&state.settings);
            st.auth
                .insert(crate::auth::registry::ClientRecord::new(
                    keyid_exec.to_string(),
                    "obs-exec".to_string(),
                    crate::crypto::hex(&sk_exec.verifying_key().to_bytes()),
                    vec!["lecture".to_string(), "execution".to_string()],
                    "127.0.0.1".to_string(),
                ))
                .expect("client inséré");
        }
        let ident_exec = crate::bridge::Identite {
            keyid: keyid_exec.to_string(),
            signer: Signer::new(sk_exec).with_keyid(keyid_exec),
        };
        let mut s = http_server("store-obsidian", port);
        s.transport = Transport::Http {
            host: Some("127.0.0.1".to_string()),
            port,
            path: "/mcp/".to_string(),
            tls: true,
            headers: vec![(
                "Authorization".to_string(),
                "Bearer dummy-obs-gw".to_string(),
            )],
        };
        s.tools = vec![crate::types::ToolInfo {
            name: "vault_list".to_string(),
            desc: "List files".to_string(),
            input_schema: None,
        }];
        lockv(&state.servers).push(s);

        let path = "/mcp/s/store-obsidian";
        let authority = "127.0.0.1:5090";

        let list_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/list",
            "params": {}
        });
        let raw_list = crate::bridge::construire_requete(
            &ident_exec,
            authority,
            path,
            &list_body,
            "tools/list",
        )
        .unwrap();
        let (hdrs_list, body_list) = parse_signed_http(&raw_list);
        let rep_list = serve_hybrid_stdio(
            &state,
            "store-obsidian",
            "POST",
            path,
            &hdrs_list,
            &body_list,
            false,
            None,
        );
        assert_eq!(rep_list.status, 200);
        let v_list: Value = serde_json::from_slice(&rep_list.body).unwrap();
        assert_eq!(v_list["result"]["tools"][0]["name"], json!("vault_list"));

        // 1er appel tools/call → 403 confirmation humaine en attente, puis approbation locale
        let call_body = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "vault_list", "arguments": {} }
        });
        let raw_call_p = crate::bridge::construire_requete(
            &ident_exec,
            authority,
            path,
            &call_body,
            "tools/call",
        )
        .unwrap();
        let (hdrs_call_p, body_call_p) = parse_signed_http(&raw_call_p);
        let rep_call_p = serve_hybrid_stdio(
            &state,
            "store-obsidian",
            "POST",
            path,
            &hdrs_call_p,
            &body_call_p,
            false,
            None,
        );
        assert_eq!(rep_call_p.status, 403);
        let snap = crate::auth::confirm::list(&state, crate::auth::confirm::Actor::LocalAdmin);
        let req_id = snap["pending"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["keyid"] == keyid_exec)
                    .and_then(|e| e["id"].as_str())
            })
            .expect("demande en attente attendue")
            .to_string();
        crate::auth::confirm::approve(
            &state,
            &req_id,
            "once",
            crate::auth::confirm::Actor::LocalAdmin,
        )
        .unwrap();
        let raw_call = crate::bridge::construire_requete(
            &ident_exec,
            authority,
            path,
            &call_body,
            "tools/call",
        )
        .unwrap();
        let (hdrs_call, body_call) = parse_signed_http(&raw_call);
        let rep_call = serve_hybrid_stdio(
            &state,
            "store-obsidian",
            "POST",
            path,
            &hdrs_call,
            &body_call,
            false,
            None,
        );
        assert_eq!(rep_call.status, 200);
        let v_call: Value = serde_json::from_slice(&rep_call.body).unwrap();
        assert_eq!(
            v_call["result"]["content"][0]["text"],
            json!("[\"Note.md\"]")
        );

        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
