use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Époque Unix → "YYYY-MM-DD HH:MM:SS" UTC (sans dépendance chrono ;
/// algorithme civil_from_days de H. Hinnant — testé contre des dates connues).
/// Sert au journal disque : la partie HTTP tourne parfois sans aucune console.
pub fn iso_utc(ts: u64) -> String {
    let days = (ts / 86_400) as i64;
    let secs = ts % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let (h, mi, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, h, mi, s)
}

pub fn lockv<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Clone, Debug)]
pub enum Transport {
    /// host: None = localhost (sonde ::1 puis 127.0.0.1) ; Some(ip) = hôte du réseau local
    Http {
        host: Option<String>,
        port: u16,
        path: String,
        tls: bool,
        /// En-têtes HTTP additionnels (ex. Authorization: Bearer ...).
        /// Valeurs jamais exposées par /api/state, /api/detail, le gateway ni le journal.
        headers: Vec<(String, String)>,
    },
    Stdio {
        program: String,
        args: Vec<String>,
        workdir: Option<String>,
        /// Variables d'environnement additionnelles du process lancé (clé, valeur),
        /// importées du bloc mcpServers (`"env": {"CLÉ": "valeur"}`). Les VALEURS
        /// ne sortent jamais par /api/state, /api/detail, le gateway ni le journal
        /// — seulement les noms (voir `env_names`).
        env: Vec<(String, String)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Seed,
    Manual,
    Discovered,
}

impl Origin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Origin::Seed => "seed",
            Origin::Manual => "manual",
            Origin::Discovered => "discovered",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SState {
    Down,
    PortOnly,
    Up,
    Disabled,
}

impl SState {
    pub fn as_str(&self) -> &'static str {
        match self {
            SState::Down => "DOWN",
            SState::PortOnly => "PORT-ONLY",
            SState::Up => "UP",
            SState::Disabled => "DISABLED",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolInfo {
    pub name: String,
    pub desc: String,
    pub input_schema: Option<serde_json::Value>,
}

#[derive(Clone, Debug)]
pub struct StartCmd {
    pub program: String,
    pub args: Vec<String>,
    pub workdir: Option<String>,
    /// Variables d'environnement passées au process lancé (clé, valeur) —
    /// provient de l'import mcpServers (`"env"`). Valeurs jamais exposées
    /// par l'API ni journalisées (noms seulement via `env_names`).
    pub env: Vec<(String, String)>,
}

/// Noms des variables d'environnement (JAMAIS les valeurs) — la surface
/// API/journal ne montre que ces noms (lot 3, audit 03 constat 5).
pub fn env_names(env: &[(String, String)]) -> Vec<String> {
    env.iter().map(|(k, _)| k.clone()).collect()
}

/// Noms des en-têtes HTTP additionnels (JAMAIS les valeurs) — la surface
/// API/journal ne montre que ces noms (ex. Authorization).
pub fn header_names(headers: &[(String, String)]) -> Vec<String> {
    headers.iter().map(|(k, _)| k.clone()).collect()
}

#[derive(Clone, Debug)]
pub struct Server {
    pub id: String,
    pub label: String,
    pub transport: Transport,
    pub origin: Origin,
    pub enabled: bool,
    pub state: SState,
    pub pid: Option<u32>,
    pub bound_host: Option<String>,
    pub server_name: Option<String>,
    pub version: Option<String>,
    pub protocol: Option<String>,
    /// Réponses initialize encodées SSE (Content-Type: text/event-stream).
    /// Ne qualifie PAS le transport : FastMCP httpStream répond ainsi par défaut.
    pub sse: bool,
    /// Endpoint SSE legacy (/sse → event:) co-servi (FastMCP httpStream le fait).
    pub sse_endpoint: bool,
    /// Le serveur accepte une upgrade WebSocket (réponse 101 à un GET avec
    /// `Upgrade: websocket`) — mode de transport « ws » de l'UI. Détection
    /// seulement : aucun trafic WS n'est émis au-delà du handshake.
    pub ws: bool,
    /// Langage inféré (stdio: commande ; HTTP: en-têtes Server/X-Powered-By)
    pub lang: Option<String>,
    /// Framework détecté par fingerprint ("litemcp" : réponse initialize en
    /// 2026-07-28 sans négociation + sonde GET /health « ok »). Détecté au
    /// probe, jamais persisté dans config.json.
    pub framework: Option<String>,
    /// Serveur exécuté dans un conteneur (Docker/Podman/containerd), détecté
    /// dynamiquement via commande, `docker ps` / proxy port ou cgroup (jamais
    /// persisté dans config.json, mis en cache dans state-cache.json).
    pub in_container: bool,
    /// Nom du conteneur si identifiable (`docker ps`, `--name`, `docker exec <nom>`).
    pub container_name: Option<String>,
    /// Serveur sondé À TRAVERS la connexion SSH de sa machine (curl interne sur
    /// 127.0.0.1) — nécessaire quand le port est bindé localhost ou filtré ufw.
    /// L'utilisateur SSH vient de settings.ssh_hosts (clé = host du transport).
    pub via_ssh: bool,
    pub tools: Vec<ToolInfo>,
    pub latency_ms: Option<u64>,
    pub last_seen_ts: Option<u64>,
    pub last_error: Option<String>,
    pub start_cmd: Option<StartCmd>,
    pub auto_restart: bool,
    /// Favori (⭐ de l'UI) : la ligne est épinglée en haut de sa section,
    /// quel que soit le mode de tri. Persisté dans config.json.
    pub favorite: bool,
    /// Tools désactivés individuellement pour ce serveur
    pub tools_disabled: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub ts: u64,
    pub level: String,
    pub msg: String,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub refresh_secs: u64,
    pub scan_from: u16,
    pub scan_to: u16,
    pub ui_port: u16,
    /// Port demandé par la configuration quand le moteur a dû se replier
    /// (`+1..+9`) : c'est lui qu'on réenregistre, jamais le repli.
    pub ui_port_configure: Option<u16>,
    /// "127.0.0.1" (défaut) = UI locale seulement ; "0.0.0.0" = accessible du LAN
    /// (requis pour la détection de pairs) — un code d'accès API est alors généré et exigé.
    pub ui_bind: String,
    pub network_enabled: bool,
    pub network_ports: Vec<u16>,
    /// Découverte locale : ne sonder QUE ces ports (vide = tous les ports en
    /// écoute de la machine). Réglage de `config.json` (`settings.discovery_ports_only`).
    pub discovery_ports_only: Vec<u16>,
    /// Découverte locale : ports JAMAIS sondés — prioritaire sur
    /// `discovery_ports_only`. Réglage de `config.json`
    /// (`settings.discovery_ports_excluded`).
    pub discovery_ports_excluded: Vec<u16>,
    /// Code d'accès API exigé sur /api/* quand le bind n'est pas loopback.
    /// Sources : env MCC_API_TOKEN, sinon config, sinon généré au boot (persisté).
    /// Pour les pairs, mettre la MÊME valeur des deux côtés.
    pub api_access: Option<String>,
    /// Origines HTTP supplémentaires autorisées (ex. "http://mon-host.local:5090").
    pub allowed_origins: Vec<String>,
    /// Seeds retirés durablement (« Retirer durablement ») : réinjectés au boot
    /// par défaut, ceux-ci sont filtrés au chargement de la config.
    pub removed_seeds: Vec<String>,
    /// Machines distantes enregistrées pour la découverte SSH (ip + utilisateur).
    pub ssh_hosts: Vec<SshHost>,
    /// Ordre d'affichage et de priorité de sondage des serveurs (ids ; les ids
    /// absents passent en dernier, ordre relatif conservé). Réordonné par
    /// glisser-déposer dans l'explorateur.
    pub server_order: Vec<String>,
    /// Lancer l'app au démarrage de l'OS (bouton de la barre de titre —
    /// appliqué au boot : registre Run sur Windows, autostart XDG / LaunchAgent
    /// ailleurs).
    pub autostart: bool,
    /// Notifications (desktop + webhook) sur incident serveur.
    pub notify: crate::notify::NotifyConfig,
    /// Authentification forte (lot M1) : identité publique du serveur, registre
    /// des clients (`auth.clients[]`) et demandes d'appairage en cours. Persisté
    /// dans `config.json` sous la clé `auth` — aucune clé privée n'y figure.
    pub auth: crate::auth::AuthState,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            refresh_secs: 15,
            scan_from: 3000,
            scan_to: 3200,
            ui_port: 5090,
            ui_port_configure: None,
            // SÉCURITÉ : loopback par défaut — l'ouverture LAN (0.0.0.0) est un choix
            // explicite de l'opérateur (config), protégé par le code d'accès API.
            ui_bind: "127.0.0.1".to_string(),
            network_enabled: true,
            network_ports: vec![5090, 5091],
            discovery_ports_only: vec![],
            discovery_ports_excluded: vec![],
            api_access: std::env::var("MCC_API_ACCESS")
                .ok()
                .filter(|v| !v.is_empty()),
            allowed_origins: vec![],
            removed_seeds: vec![],
            ssh_hosts: vec![],
            server_order: vec![],
            autostart: true,
            notify: crate::notify::NotifyConfig::default(),
            auth: crate::auth::AuthState::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Peer {
    pub ip: String,
    pub ui_port: u16,
    pub last_seen: u64,
    pub servers: Value,
    pub via_ssh: bool,
}

/// Machine distante connue pour la découverte SSH (auth par clé, BatchMode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshHost {
    pub ip: String,
    pub user: String,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub auto_install_cli: bool,
}

/// État runtime du bootstrap / CLI `mcp-control` sur une machine SSH distante.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SshHostStatus {
    pub os: Option<String>,
    pub arch: Option<String>,
    pub cli_installed: bool,
    pub cli_path: Option<String>,
    pub cli_version: Option<String>,
    pub cli_running: bool,
    pub cli_port: Option<u16>,
    pub last_check_ts: Option<u64>,
    pub last_error: Option<String>,
    pub latency_ms: Option<u64>,
    pub mcp_proc_count: Option<u32>,
    pub swarm_proc_count: Option<u32>,
    pub systemd_active: Option<bool>,
}

pub struct AppState {
    pub servers: Mutex<Vec<Server>>,
    pub log: Mutex<VecDeque<LogEntry>>,
    pub settings: Mutex<Settings>,
    pub children: Mutex<HashMap<String, crate::probe::StdioHandle>>,
    pub config_path: String,
    /// Pairs MCP Control détectés sur le LAN (ip -> infos + serveurs /api/state)
    pub peers: Mutex<HashMap<String, Peer>>,
    /// Origines HTTP autorisées (reflétées en ACAO, exigées si Origin présent) — remplies au boot.
    pub allowed_origins: Mutex<Vec<String>>,
    /// Hosts autorisés dans le header Host (anti DNS-rebinding) — remplis au boot.
    pub allowed_hosts: Mutex<Vec<String>>,
    /// Échecs consécutifs de spawn auto par id — ≥ 3 → auto_restart désactivé.
    pub spawn_fails: Mutex<HashMap<String, u32>>,
    /// Pilotage runtime : backoff d'autoboot, historique des crashs et
    /// redémarrages (persisté dans config.json — survit au redémarrage).
    pub runtime: Mutex<crate::runtime::RuntimeLog>,
    /// Ids en cours de spawn (garde : le poller et une action API ne doublonnent pas)
    pub spawning: Mutex<HashSet<String>>,
    /// Dernière version publiée sur GitHub, SI PLUS RÉCENTE que l'installée
    /// (badge « mise à jour disponible »). None = à jour ou vérification
    /// impossible (hors ligne, dépôt privé).
    pub update_latest: Mutex<Option<String>>,
    /// Le LAN est-il joignable ? Mesuré en pingant la passerelle par défaut.
    /// `None` = pas encore mesuré ; `Some(false)` = réseau local coupé (VPN
    /// actif le plus souvent) → les serveurs distants ne peuvent pas être
    /// sondés, l'UI l'explique au lieu de les afficher en panne.
    pub lan_ok: Mutex<Option<bool>>,
}

#[cfg(test)]
mod tests {
    use super::iso_utc;

    #[test]
    fn iso_utc_dates_connues() {
        assert_eq!(iso_utc(0), "1970-01-01 00:00:00");
        assert_eq!(iso_utc(1), "1970-01-01 00:00:01");
        assert_eq!(iso_utc(86_399), "1970-01-01 23:59:59");
        assert_eq!(iso_utc(1_700_000_000), "2023-11-14 22:13:20");
        // 29 février (bissextile) et passage de siècle
        assert_eq!(iso_utc(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(iso_utc(4_102_444_800), "2100-01-01 00:00:00");
    }
}
