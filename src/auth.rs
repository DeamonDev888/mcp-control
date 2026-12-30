//! Authentification forte — **identités, registre des clients, appairage**.
//!
//! Spécifié par `docs/auth.md` §3 et §9. Il apporte :
//!
//! - l'identité Ed25519 du serveur (`mcc-server`), clé privée au trousseau du
//!   système et **jamais** dans `config.json` (§9) ;
//! - le registre des clients (`auth.clients[]`, 10 champs du §3.2) et son
//!   implémentation de [`litemcp::auth::sign::KeyStore`] ;
//! - le protocole d'appairage en 5 messages (§3.4), non authentifié mais borné
//!   par adresse, 16 demandes en attente, expiration 2 minutes ;
//! - les actions locales `admin` (jamais exposées au gateway) et la ligne de
//!   commande `mcp-control auth ...`.
//!
//! Règles de la maison, appliquées ici : aucun secret dans un journal, une
//! réponse HTTP ou `config.json` ; comparaisons de secrets en temps constant
//! ([`crate::crypto::ct_eq`]) ; aléa = celui du système (`lib::random_hex`) ;
//! aucune primitive cryptographique écrite à la main (Ed25519 vient de la lib).

pub mod cli;
pub mod confirm;
pub mod net;
pub mod pair;
pub mod registry;
pub mod rotate;
pub mod secret;
pub mod session;
pub mod throttle;
pub mod tofu;

#[cfg(test)]
mod tests;

pub use registry::{
    is_grantable, valid_keyid, AuthState, ClientRecord, RegistryStore, ServerIdentity, ALL_RIGHTS,
    RIGHT_ADMIN, RIGHT_EXECUTION, RIGHT_LECTURE, RIGHT_PILOTAGE, SERVER_KEYID,
};

/// Actions locales réservées au droit `admin` (docs/auth.md §4) : elles
/// n'existent QUE sur l'API locale du moteur — jamais sur `/mcp`, jamais
/// depuis le LAN. Leur présence ici est la liste de référence du dispatcher, du
/// test d'exclusion du gateway et du contrôle d'origine de `route_peer`.
///
/// Lot M3 : `access_list` (état de l'écran « Accès »), `confirm_approve`,
/// `confirm_deny` et `grant_revoke` (décisions de confirmation, §5) rejoignent
/// les sept actions d'appairage et de registre du lot M1.
/// Lot M4 : `server_pair` (appairage sortant de MCP Control avec un serveur
/// LiteMCP verrouillé, point 5).
pub const ADMIN_ACTIONS: [&str; 66] = [
    "pair_list",
    "pair_approve",
    "pair_reject",
    "local_client_pair",
    "client_list",
    "client_set_scopes",
    "client_revoke",
    "client_rotate",
    "access_list",
    "confirm_approve",
    "confirm_deny",
    "grant_revoke",
    "server_pair",
    "server_unpair",
    "server_auth_env",
    "install_update",
    "call_tool",
    "ssh_bootstrap",
    "ssh_test",
    "ssh_cli_control",
    "ssh_config_hosts",
    "open_path",
    "stop_server_force",
    "set_settings",
    "set_notify",
    "test_notify",
    "set_autostart",
    "reset_state",
    "reset_runtime",
    "uninstall_store",
    "update_store",
    "open_release_page",
    "download_update",
    "litemcp_announcements",
    "import_peer",
    "set_favorite",
    "swarm_overview",
    "swarm_refresh_antigravity",
    "swarm_create_agent",
    "swarm_delete_agent",
    "swarm_get_configs",
    "swarm_update_config",
    "swarm_agent_start",
    "swarm_agent_stop",
    "swarm_resident_status",
    "swarm_resident_stop",
    "swarm_resident_ask",
    "swarm_run_agent",
    "swarm_run_parallel",
    "swarm_agent_control",
    "swarm_bridge_action",
    "swarm_job_status",
    "swarm_sync_logos",
    "swarm_autoclaw",
    "swarm_harness_action",
    "swarm_resident_history",
    "swarm_resident_logs",
    "swarm_resident_session",
    "swarm_resident_config",
    "swarm_set_agent_class",
    "swarm_list_templates",
    "swarm_resident_memory_search",
    "swarm_resident_memory_store",
    "swarm_resident_memory_forget",
    "swarm_resident_reload",
    "swarm_rebuild_agent",
];

/// Cette action est-elle réservée à la session locale (`admin`) ?
pub fn action_reservee_admin(nom: &str) -> bool {
    ADMIN_ACTIONS.contains(&nom)
}
