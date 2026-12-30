# Gateway MCP : référence

MCP Control expose un serveur MCP sur son propre port : `POST /mcp` (propulsé par [LiteMCP](https://github.com/DeamonDev888/litemcp), révision MCP `2025-11-25`). Un second point d'entrée, `POST /mcp/s/<id>`, parle à un seul serveur ([pont hybride](#pont-hybride-mcpsid)). Cette page liste tout ce qu'un client y trouve. Pour la mise en route, voir le [README](../README.md#brancher-ton-assistant-ia).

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

> **Appairage requis (0.8.0+)** : toute requête `/mcp` doit être signée Ed25519 (RFC 9421), y compris en local. Sur cette machine, clique sur **Appairer ce poste (1 clic)** (**Tableau de bord** ou **Accès → Appairage**). Depuis une autre machine : `mcp-control auth pair https://<ip-du-serveur>:5090`. Le pont `mcp-control bridge` signe ensuite chaque appel.

## Les outils

| Groupe | Outils |
|---|---|
| **Superviser** (lecture) | `list_servers`, `server_detail`, `list_server_tools`, `journal`, `runtime_history`, `list_peers`, `store_catalog`, `list_frameworks`, `get_settings`, `check_update` |
| **Agir** (les boutons de l'interface) | `refresh`, `scan_ports`, `scan_network`, `discover_peers`, `add_server`, `remove_server`, `toggle_server`, `start_server`, `stop_server`, `set_start_command`, `set_host`, `toggle_tool`, `set_auto_restart`, `reorder_servers`, `import_config`, `install_store_server`, `ssh_save`, `ssh_forget`, `ssh_discover` |
| **Relayer** | `call_server_tool(server, tool, arguments)` : appelle un outil d'un serveur UP (HTTP, stdio local, ou HTTP joint par SSH), en respectant l'interrupteur par outil de l'interface |

`tools/list` ne montre à un client que les outils couverts par ses [droits](#droits-et-confirmation-humaine). Les outils qui ont des paramètres ont un schéma strict : un paramètre inconnu est refusé (`-32602`) avant tout effet.

## Paramètres à connaître

| Outil | Paramètre |
|---|---|
| `list_servers` | `state` : `up`, `down`, `port_only` ou `disabled` |
| `journal` | `limit` (1 à 500, 40 par défaut) |
| `store_catalog` | `query` : recherche plein texte dans le catalogue |
| `scan_ports`, `scan_network` | `from`, `to` (sinon les plages réglées dans l'app) |
| `add_server` | `transport` (`http` ou `stdio`), `label`, puis `port` / `host` / `path` / `via_ssh`, ou `program` / `args` / `workdir` |
| `remove_server` | `durable: true` : empêche aussi un serveur de base d'être réinjecté au démarrage |
| `set_start_command` | `program: null` : retire la commande de lancement (l'autoboot du serveur est désactivé, le process en cours n'est pas tué) |
| `install_store_server` | `args`, et `env` (`{"GITHUB_PERSONAL_ACCESS_TOKEN": "…"}`) pour les serveurs de la boutique qui demandent un jeton |
| `ssh_save` | `ip`, `user`, et au besoin `port`, `identity_file`, `auto_install_cli` |
| `ssh_discover` | `ip` (sans `ip` : toutes les machines enregistrées) |
| `call_server_tool` | `server`, `tool`, `arguments` |

## Les ressources

- `mcp-control://servers` : aperçu de tous les serveurs
- `mcp-control://server/<id>` : une ressource par serveur suivi ; la liste est mise à jour à chaque changement
- `mcp-control://journal` : les 80 dernières entrées, en texte
- `mcp-control://settings` : réglages non sensibles
- `mcp-control://swarm` : instances Swarm Control, agents résidents et tâches récentes

Toutes demandent le droit `lecture`.

## Installer un serveur de la boutique avec un jeton

L'outil `install_store_server` accepte `env` à l'installation :

```json
{
  "name": "install_store_server",
  "arguments": { "id": "github", "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "<ton jeton>" } }
}
```

Les valeurs sont enregistrées dans `config.json` et transmises au process lancé. Ni `/api/state`, ni `/api/detail`, ni la réponse, ni le journal ne les renvoient : seuls les noms sont visibles.

`/api/action` n'est pas une porte d'entrée pour un script : elle exige la session de la fenêtre locale (`401` sinon).

## Droits et confirmation humaine

| Droit | Outils |
|---|---|
| `lecture` (10) | la ligne **Superviser** ci-dessus, plus les ressources |
| `pilotage` (10) | `refresh`, `scan_ports`, `scan_network`, `discover_peers`, `toggle_tool`, `reorder_servers`, `set_host`, `remove_server`, `ssh_forget`, `stop_server` |
| `execution` (10) | `add_server`, `start_server`, `toggle_server`, `set_start_command`, `set_auto_restart`, `install_store_server`, `import_config`, `call_server_tool`, `ssh_save`, `ssh_discover` |

Les droits ne s'incluent pas l'un l'autre : un client reçoit exactement ceux cochés à l'appairage.

Tout outil `execution` demande en plus une confirmation dans **Accès → Confirmations**. L'appel n'attend pas : il reçoit aussitôt un `403` (code `-32023`) avec `data.reason` :

- `approval_pending` : demande affichée dans la fenêtre. Refaire le même appel, avec les mêmes arguments, après l'accord ;
- `approval_denied` : refusé dans la fenêtre ;
- `right_missing` : le client n'a pas le droit exigé.

Restent des gestes de la fenêtre locale (`admin`), jamais exposés sur `/mcp` : appairage et clés (`local_client_pair`, `pair_approve`, `client_revoke`, `client_rotate`, `server_pair`), confirmations, réglages (`set_settings`, `set_autostart`, `set_notify`, `test_notify`, `set_favorite`), variables d'environnement et en-têtes d'un serveur (`set_env`, `set_http_config`), remises à zéro (`reset_state`, `reset_runtime`), mises à jour (`download_update`, `install_update`, `open_release_page`), désinstallation et mise à jour d'un serveur de la boutique (`uninstall_store`, `update_store`), `stop_server_force`, `import_peer`, `open_path` et toutes les actions `swarm_*`.

## Pont hybride `/mcp/s/<id>`

`POST /mcp/s/<id>` présente un serveur suivi comme s'il était seul : ses outils gardent leur nom, sans passer par `call_server_tool`. Il est ouvert aux serveurs stdio, joints par SSH, ou HTTP protégés (TLS ou en-têtes configurés). Un serveur HTTP local ordinaire est refusé (`400`) : il s'appelle directement.

```bash
mcp-control bridge --url http://127.0.0.1:5090/mcp/s/<id>
```

| Méthodes | Droit | Serveurs |
|---|---|---|
| `initialize`, `ping`, `tools/list` | `lecture`, `pilotage` ou `execution` | tous |
| `tools/call` | `execution` + confirmation | tous |
| `resources/list`, `resources/templates/list`, `prompts/list`, `completion/complete` | `lecture`, `pilotage` ou `execution` | stdio seulement |
| `resources/read`, `prompts/get` | `execution` + confirmation | stdio seulement |

- Un serveur stdio annonce à `initialize` les ressources et les prompts qu'il propose vraiment ; les autres n'annoncent que des outils.
- Un outil coupé dans l'interface disparaît de `tools/list` et son appel est refusé (`-32023`).
- Un serveur inconnu répond `404`. Appeler un serveur en pause rend `-32023`, un serveur hors ligne `-32000`.
- Un droit manquant rend `403` et `-32023`, sans `data.reason`.
- Les notifications reçoivent `202` et ne sont pas transmises au serveur.

## Limites

- `call_server_tool` refuse, avec le motif exact, un serveur en pause ou qui n'est pas UP, un serveur verrouillé pas encore appairé, et un serveur stdio distant. Un serveur joint par SSH demande une machine enregistrée (`ssh_save`). Un appel est abandonné après 20 s.
- Sur `/mcp/s/<id>`, ce délai est de 60 s pour les serveurs stdio et SSH, 20 s pour les serveurs HTTP.

## Transport

- **Signature** : une requête non signée, mal signée, rejouée ou d'un client inconnu reçoit `401`. Trop d'échecs : `429` avec `Retry-After`. Hors loopback, TLS 1.3 est obligatoire. Spécification complète : [docs/auth.md](auth.md).
- **Code hérité** (`X-MCC-Access`) : `lecture` seule pendant 0.8.x ; `?access=` n'existe plus.
- **Forme** : `Content-Type: application/json` exigé (`415`), corps de 2 Mio au plus (`413`), `GET` → `405`, notification → `202` sans corps, réponse SSE à un seul événement si le client n'accepte que `text/event-stream`.
- **En-têtes `Mcp-Method` et `Mcp-Name`** : `Mcp-Method` est exigé sur toute requête signée. `Mcp-Name` (nom de l'outil ou du prompt, URI de la ressource) l'est aussi sur `/mcp/s/<id>` pour `tools/call`, `prompts/get` et `resources/read`. Tout en-tête présent doit correspondre au corps (`-32020` sinon).
- **Connexion** : fermée après chaque réponse, sauf pour un client signé qui envoie `Connection: keep-alive`. Elle est alors gardée 60 s au repos, dans la limite de 8 par adresse et 16 au total ; au-delà, le moteur répond `Connection: close`. Chaque requête reste signée et vérifiée séparément.
- **Pont `mcp-control bridge`** : il réutilise ses connexions et relaie jusqu'à 8 requêtes à la fois. Les réponses sortent dans l'ordre où elles arrivent : les relier par leur `id`. Si la connexion casse après l'envoi d'une requête, il rend une erreur et ne la renvoie pas, car elle a pu être exécutée.
