//! Résultat d'une sonde MCP : `McpProbe`, `RespHead`, `ProbeHint`.

use super::*;

/// En-têtes utiles d'une réponse HTTP (inférence du langage serveur + session MCP).
#[derive(Default, Clone)]
pub struct RespHead {
    pub content_type: String,
    pub server: String,
    pub powered_by: String,
    pub session_id: String,
}

impl RespHead {
    pub fn sse(&self) -> bool {
        self.content_type.contains("text/event-stream")
    }
}

pub struct McpProbe {
    pub mcp_up: bool,
    #[allow(dead_code)] // réservé : distinguer port fermé vs MCP muet côté UI
    pub port_open: bool,
    /// Serveur LiteMCP verrouillé (a répondu 401 + `WWW-Authenticate` de la lib,
    /// ou est sondé avec une identité cliente signée — badge cadenas sur UP/DOWN).
    pub locked: bool,
    pub pid: Option<u32>,
    pub host: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub protocol: Option<String>,
    /// Réponses JSON-RPC encodées SSE (Content-Type: text/event-stream sur
    /// l'initialize). NE suffit PAS à qualifier un transport SSE : FastMCP
    /// httpStream répond par défaut ainsi (enableJsonResponse=false) tout en
    /// restant du streamable HTTP.
    pub sse: bool,
    /// Endpoint SSE legacy co-servé (GET /sse → 200 + `event:`). Vrai sur un
    /// FastMCP httpStream (compat 2024-11-05) ET sur un vrai serveur SSE.
    pub sse_endpoint: bool,
    /// Le serveur accepte une upgrade WebSocket (101 à un GET avec
    /// `Upgrade: websocket`) — badge de transport « WS » dans l'UI.
    pub ws: bool,
    /// Langage inféré (stdio : la commande ; HTTP : en-têtes Server/X-Powered-By).
    /// La spec MCP n'expose PAS le langage dans serverInfo.
    pub lang: Option<String>,
    /// Framework détecté par fingerprint — "litemcp" si le serveur répond
    /// initialize avec la version 2026-07-28 SANS négocier (le probe demande
    /// 2024-11-05, litemcp ignore la version demandée) ET que sa sonde
    /// GET /health répond 200 « ok » (deux signatures documentées de litemcp).
    pub framework: Option<String>,
    /// Vrai si le serveur tourne dans un conteneur (Docker/Podman/containerd).
    pub in_container: bool,
    /// Nom du conteneur si détecté (`docker ps`, `--name`, `docker exec`).
    pub container_name: Option<String>,
    pub tools: Vec<ToolInfo>,
    /// Vrai quand une sonde légère sur serveur déjà UP (nom + version inchangés)
    /// a sauté `tools/list` et les sondes annexes (`/sse`, WS, `/health`).
    /// L'appelant conserve alors les métadonnées/outils en cache.
    pub metadata_reused: bool,
    pub latency_ms: u64,
    pub error: Option<String>,
}

/// Indice de sonde légère pour un serveur déjà UP (P1 rang 2) : si `initialize`
/// renvoie les mêmes `name` et `version`, la sonde saute `tools/list` et les
/// vérifications annexes (`/sse`, WS, `/health`, `port_owner_lang`).
#[derive(Clone, Copy, Debug, Default)]
pub struct ProbeHint<'a> {
    pub reuse_metadata_if_unchanged: bool,
    pub prev_name: Option<&'a str>,
    pub prev_version: Option<&'a str>,
    pub prev_protocol: Option<&'a str>,
}

impl McpProbe {
    pub fn fail(err: String, port_open: bool) -> McpProbe {
        McpProbe {
            mcp_up: false,
            port_open,
            locked: false,
            pid: None,
            host: None,
            name: None,
            version: None,
            protocol: None,
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: None,
            framework: None,
            in_container: false,
            container_name: None,
            tools: vec![],
            metadata_reused: false,
            latency_ms: 0,
            error: Some(err),
        }
    }

    /// Serveur LiteMCP joignable mais verrouillé (`401` + `WWW-Authenticate`
    /// `Signature realm="litemcp", tag="litemcp-auth-v1"`, lot M4 point 4).
    pub fn locked_litemcp(host: String, health: bool, latency_ms: u64) -> McpProbe {
        let fw = crate::frameworks::detect(
            None,
            Some(crate::LITEMCP_PROTOCOL),
            health,
            false,
            false,
            Some("rust"),
        )
        .or_else(|| crate::frameworks::by_id("litemcp"));
        McpProbe {
            mcp_up: false,
            port_open: true,
            locked: true,
            pid: None,
            host: Some(host),
            name: None,
            version: None,
            protocol: Some(crate::LITEMCP_PROTOCOL.to_string()),
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: Some("rust".to_string()),
            framework: fw.map(|f| f.id.to_string()),
            in_container: false,
            container_name: None,
            tools: vec![],
            metadata_reused: false,
            latency_ms,
            error: Some(crate::auth::net::LOCKED_SERVER_MSG.to_string()),
        }
    }

    /// Résultat d'une sonde vers un serveur MCP protégé par jeton Bearer (`401`
    /// + `WWW-Authenticate: Bearer` + corps JSON-RPC `-32600`).
    pub fn locked_bearer(host: String, health: bool, latency_ms: u64) -> McpProbe {
        let fw = if health {
            crate::frameworks::detect(
                None,
                Some(crate::LITEMCP_PROTOCOL),
                true,
                false,
                false,
                Some("rust"),
            )
            .or_else(|| crate::frameworks::by_id("litemcp"))
        } else {
            None
        };
        McpProbe {
            mcp_up: false,
            port_open: true,
            locked: true,
            pid: None,
            host: Some(host),
            name: None,
            version: None,
            protocol: health.then(|| crate::LITEMCP_PROTOCOL.to_string()),
            sse: false,
            sse_endpoint: false,
            ws: false,
            lang: fw.map(|f| f.lang.to_string()),
            framework: fw.map(|f| f.id.to_string()),
            in_container: false,
            container_name: None,
            tools: vec![],
            metadata_reused: false,
            latency_ms,
            error: Some(crate::auth::net::BEARER_LOCKED_MSG.to_string()),
        }
    }
}
