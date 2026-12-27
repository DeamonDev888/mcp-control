use super::*;

pub(super) fn req_str<'a>(req: &'a Value, key: &str) -> Option<&'a str> {
    req.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Runners natifs de swarm-control : les seuls qui ont un profil d'agent
/// (`create_agent`, résidence, pairs injectés).
pub(crate) const NATIVE_RUNNERS: &[&str] = &[
    "claude",
    "hermes",
    "antigravity",
    "autoclaw",
    "opencode",
    "grokbot",
];

/// Règle de nom d'un runner de `run_agent` (swarm-control 0.4.0, docs/RUNNERS.md) :
/// `[a-z0-9][a-z0-9_-]*`. Refuse donc la chaîne vide, les majuscules, `/`, `\` et `..`
/// (le nom d'un runner du workspace devient un nom de fichier `runners/<nom>.json`).
/// L'existence du runner n'est pas vérifiée ici : c'est l'instance qui tranche, et
/// son erreur est relayée telle quelle (instance 0.2.x / 0.3.0 comprise).
pub(crate) fn validate_runner_name(runner: &str) -> Result<(), String> {
    let mut chars = runner.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest_ok =
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(format!(
            "runner invalide « {runner} » : attendu [a-z0-9][a-z0-9_-]* (ex. claude, gemini, faux)"
        ))
    }
}

pub(super) fn server_url_str(transport: &Transport, bound_host: Option<&str>) -> Option<String> {
    match transport {
        Transport::Http {
            host,
            port,
            path,
            tls,
            ..
        } => {
            let h = bound_host.or(host.as_deref()).unwrap_or("127.0.0.1");
            let p = if path.starts_with('/') {
                path.as_str()
            } else {
                "/mcp"
            };
            let scheme = if *tls { "https" } else { "http" };
            Some(format!("{scheme}://{h}:{port}{p}"))
        }
        Transport::Stdio { .. } => None,
    }
}

pub(super) fn parse_http_url_parts_tls(url: &str) -> Option<(Option<String>, u16, String, bool)> {
    let trimmed = url.trim();
    let (tls, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else {
        let r = trimmed.strip_prefix("http://")?;
        (false, r)
    };
    let (hostport, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/mcp"),
    };
    let (host, port_s) = hostport.rsplit_once(':')?;
    let port = port_s.parse::<u16>().ok()?;
    let h = if crate::is_loopback_bind(host) {
        None
    } else {
        Some(host.to_string())
    };
    Some((h, port, path.to_string(), tls))
}

pub(super) fn call_and_unwrap(
    state: &Arc<AppState>,
    server_id: &str,
    tool: &str,
    args: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    let (raw, elapsed_ms) = call_server_mcp(state, server_id, tool, args, timeout_ms)?;
    let data = unwrap_tool_json(&raw)?;
    Ok((data, elapsed_ms))
}

/// Applique la réponse de `agent_resident {action:"list"}` (swarm-control 0.3.0+,
/// `{count, residents:[{name, runner, class, instance, url}]}`) aux agents de
/// `list_agents {details:true}` : elle fait foi pour le champ `resident`
/// (`{instance, url}`, même forme que list_agents) d'un agent de même nom et runner.
/// Un agent absent de la liste n'est plus résident ; `class` ne comble qu'un manque.
pub(super) fn merge_resident_list(agents: &mut [Value], list: &Value) {
    let Some(residents) = list.get("residents").and_then(Value::as_array) else {
        return;
    };
    for agent in agents.iter_mut() {
        let Some(obj) = agent.as_object_mut() else {
            continue;
        };
        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
        let runner = obj.get("runner").and_then(Value::as_str);
        let hit = residents.iter().find(|r| {
            r.get("name").and_then(Value::as_str) == Some(name)
                && (runner.is_none() || r.get("runner").and_then(Value::as_str) == runner)
        });
        match hit {
            Some(r) => {
                obj.insert(
                    "resident".into(),
                    json!({
                        "instance": r.get("instance").cloned().unwrap_or(Value::Null),
                        "url": r.get("url").cloned().unwrap_or(Value::Null),
                    }),
                );
                let missing_class = obj
                    .get("class")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty);
                if missing_class {
                    if let Some(c) = r.get("class").and_then(Value::as_str) {
                        obj.insert("class".into(), json!(c));
                    }
                }
            }
            None => {
                obj.remove("resident");
            }
        }
    }
}
