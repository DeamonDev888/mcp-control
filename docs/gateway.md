# Gateway MCP : référence

MCP Control expose un serveur MCP sur son propre port : `POST /mcp` (propulsé par [LiteMCP](https://github.com/DeamonDev888/litemcp), spec 2026-07-28). Cette page liste tout ce qu'un client y trouve. Pour la mise en route, voir le [README](../README.md#brancher-ton-assistant-ia).

```json
{
  "mcpServers": {
    "mcp-control": {
      "command": "mcp-control",
      "args": ["bridge", "--url", "http://127.0.0.1:5090"]
    }
  }
}
```

> **Appairage requis (0.8.0+)** : toute requête `/mcp` doit être signée Ed25519 (RFC 9421). Depuis la fenêtre MCP Control (**Tableau de bord** ou **Accès → Appairage**), cliquez sur **Appairer ce poste (1 clic)** (ou lancez `mcp-control auth pair http://127.0.0.1:5090` pour une machine distante). Le pont `mcp-control bridge` signe ensuite automatiquement chaque appel.

## Les outils

| Groupe | Outils |
|---|---|
| **Superviser** (lecture) | `list_servers`, `server_detail`, `list_server_tools`, `journal`, `runtime_history`, `list_peers`, `store_catalog`, `list_frameworks`, `get_settings`, `check_update` |
| **Agir** (les boutons de l'interface) | `refresh`, `scan_ports`, `scan_network`, `discover_peers`, `add_server`, `remove_server`, `toggle_server`, `start_server`, `stop_server`, `set_start_command`, `set_host`, `toggle_tool`, `set_auto_restart`, `reorder_servers`, `import_config`, `install_store_server`, `ssh_save`, `ssh_forget`, `ssh_discover` |
| **Relayer** | `call_server_tool(server, tool, arguments)` : appelle un outil de n'importe quel serveur HTTP détecté UP, en respectant l'interrupteur par outil de l'interface |

Les schémas sont stricts : un paramètre inconnu est refusé (`-32602`) avant tout effet.

## Paramètres à connaître

| Outil | Paramètre |
|---|---|
| `list_servers` | `state` : `up`, `down`, `port_only` ou `disabled` |
| `journal` | `limit` (1 à 500, 40 par défaut) |
| `store_catalog` | `query` : recherche plein texte dans le catalogue |
| `scan_ports`, `scan_network` | `from`, `to` (sinon les plages réglées dans l'app) |
| `add_server` | `transport` (`http` ou `stdio`), puis `port` / `host` / `path`, ou `program` / `args` / `workdir` |
| `remove_server` | `durable: true` : empêche aussi un serveur de base d'être réinjecté au démarrage |
| `set_start_command` | `program: null` : retire la commande de lancement (l'autoboot du serveur est désactivé, le process en cours n'est pas tué) |
| `install_store_server` | `args`, et `env` (`{"GITHUB_TOKEN": "…"}`) pour les serveurs de la boutique qui demandent un jeton |
| `ssh_discover` | `ip` (sans `ip` : toutes les machines enregistrées) |
| `call_server_tool` | `server`, `tool`, `arguments` |

## Les ressources

- `mcp-control://servers` : aperçu de tous les serveurs
- `mcp-control://server/<id>` : une ressource par serveur détecté, mise à jour à chaque changement
- `mcp-control://journal`
- `mcp-control://settings`

## Installer un serveur de la boutique avec un jeton

L'outil `install_store_server` et l'action locale `install_store` acceptent `env` à l'installation. Les valeurs n'atteignent que le process lancé : ni `/api/state`, ni `/api/detail`, ni la réponse, ni le journal ne les renvoient (seuls les noms sont visibles).

```bash
curl -X POST -H "Content-Type: application/json" \
  -d '{"action":"install_store","id":"github","env":{"GITHUB_TOKEN":"<ton jeton>"}}' \
  http://127.0.0.1:5090/api/action
```

## Accès et limites

- **Authentification signée Ed25519 (RFC 9421)** : depuis la 0.8.0, `/mcp` et `/mcp/s/<id>` refusent toute requête non signée (`401`). Appairez ce poste en 1 clic depuis l'interface (**Tableau de bord** ou **Accès → Appairage**), ou via `mcp-control auth pair <url>` depuis un poste du LAN (TLS 1.3 obligatoire hors loopback). Voir [docs/auth.md](auth.md) pour la spécification complète.
- **Droits granulaires et confirmation humaine** : les 30 outils sont répartis en `lecture` (10), `pilotage` (10) et `execution` (10). Tout outil `execution` (`add_server`, `start_server`, `call_server_tool`, `install_store_server`…) demande une confirmation explicite dans la fenêtre locale.
- Ne sont **pas** exposés sur `/mcp`, et restent des gestes de la fenêtre locale (`admin`) : `local_client_pair`, `pair_approve`, `server_pair`, `set_settings`, `set_autostart`, `set_notify`, `reset_state`, `reset_runtime`, `open_path`, `set_favorite`, `import_peer`, `test_notify`, `open_release_page`, `download_update`.
- `call_server_tool` ne couvre que les serveurs HTTP détectés UP. Les serveurs stdio, joints par SSH ou hors ligne sont refusés avec le motif exact.
- Transport : `Content-Type: application/json` exigé, notification → `202`, `GET` → `405`, réponse SSE à un seul événement si le client ne veut que ça, en-têtes `Mcp-Method` et `Mcp-Name` vérifiés contre le corps.
