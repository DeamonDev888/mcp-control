use super::*;

/// (date de compilation en secondes Unix, ligne `--version`) d'un binaire d'agent.
pub(super) type BinInfo = crate::probe::BinaryInfo;

/// Durée de vie du cache des sondes de binaires (un exec SSH par instance au plus).
pub(super) const BINARY_INFO_TTL: std::time::Duration = std::time::Duration::from_secs(120);

/// Cache par instance : instant de la sonde, chemins demandés, résultats.
pub(super) type BinCache = HashMap<String, (Instant, Vec<String>, HashMap<String, BinInfo>)>;

pub(super) fn binary_info_cache() -> &'static Mutex<BinCache> {
    static C: OnceLock<Mutex<BinCache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Oublie la sonde d'une instance (après un rebuild : la date doit suivre).
pub(super) fn invalidate_binary_info(inst_id: &str) {
    if let Ok(mut c) = binary_info_cache().lock() {
        c.remove(inst_id);
    }
}

/// Date de compilation et version des binaires dédiés des agents d'une instance
/// (`executable` de `list_agents`), sur la machine de l'instance : fichiers locaux,
/// ou un seul exec SSH pour tous les chemins. Mis en cache [`BINARY_INFO_TTL`].
pub(super) fn agent_binaries_info(
    state: &Arc<AppState>,
    inst_id: &str,
    via_ssh: bool,
    mut paths: Vec<String>,
) -> HashMap<String, BinInfo> {
    paths.sort();
    paths.dedup();
    if let Ok(c) = binary_info_cache().lock() {
        if let Some((at, p, map)) = c.get(inst_id) {
            if at.elapsed() < BINARY_INFO_TTL && *p == paths {
                return map.clone();
            }
        }
    }
    let map: HashMap<String, BinInfo> = if via_ssh {
        match manage::ssh_server_context(state, inst_id) {
            Some((sh, _, _, os)) => crate::probe::ssh_binaries_info(
                &crate::probe::SshTarget::from_host(&sh),
                os.as_deref(),
                &paths,
            )
            .unwrap_or_default(),
            None => HashMap::new(),
        }
    } else {
        paths
            .iter()
            .filter_map(|p| crate::probe::local_binary_info(p).map(|i| (p.clone(), i)))
            .collect()
    };
    if let Ok(mut c) = binary_info_cache().lock() {
        c.insert(inst_id.to_string(), (Instant::now(), paths, map.clone()));
    }
    map
}

/// Ajoute `binary_built_at` / `binary_version` aux agents compilés d'une instance.
pub(super) fn enrich_agents_binaries(
    state: &Arc<AppState>,
    inst_id: &str,
    via_ssh: bool,
    agents: &mut Value,
) {
    let Some(arr) = agents.as_array_mut() else {
        return;
    };
    let paths: Vec<String> = arr
        .iter()
        .filter_map(|a| a.get("executable").and_then(Value::as_str))
        .filter(|p| !p.trim().is_empty())
        .map(String::from)
        .collect();
    if paths.is_empty() {
        return;
    }
    let info = agent_binaries_info(state, inst_id, via_ssh, paths);
    for a in arr {
        let Some(p) = a
            .get("executable")
            .and_then(Value::as_str)
            .map(String::from)
        else {
            continue;
        };
        if let (Some((mtime, ver)), Some(obj)) = (info.get(&p), a.as_object_mut()) {
            obj.insert("binary_built_at".into(), json!(mtime));
            obj.insert("binary_version".into(), json!(ver));
        }
    }
}

/// Nom d'agent sûr pour une ligne de commande (`[A-Za-z0-9_-]`, 1..=64).
pub(super) fn agent_name_safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Workspace passé à une commande swarm-control (`-w X`, `--workspace X`, `--workspace=X`).
pub(super) fn workspace_from_args(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-w" || a == "--workspace" {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix("--workspace=") {
            return Some(v.to_string());
        }
    }
    None
}

/// Arguments de `swarm-control [-w WS] build AGENT`.
pub(super) fn build_args(workspace: Option<&str>, agent: &str) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|w| !w.is_empty()) {
        args.push("--workspace".to_string());
        args.push(ws.to_string());
    }
    args.push("build".to_string());
    args.push(agent.to_string());
    args
}

/// Déduit le workspace depuis le chemin d'un binaire compilé (`<ws>/bin/<agent>`).
pub(super) fn workspace_from_executable(exe: Option<&str>) -> Option<String> {
    let raw = exe?.trim();
    if raw.is_empty() {
        return None;
    }
    let sep = if raw.contains('\\') && !raw.contains('/') {
        '\\'
    } else {
        '/'
    };
    let trimmed = raw.trim_end_matches(['/', '\\']);
    let (dir, _) = trimmed.rsplit_once(sep)?;
    let (ws, bin_dir) = dir.rsplit_once(sep)?;
    if bin_dir.eq_ignore_ascii_case("bin") && !ws.is_empty() {
        Some(ws.to_string())
    } else {
        None
    }
}

/// Chemin du journal de compilation `logs/build-<agent>.log`.
pub(super) fn build_log_path(workspace: Option<&str>, agent: &str, is_win: bool) -> String {
    if let Some(ws) = workspace.map(str::trim).filter(|w| !w.is_empty()) {
        let sep = if is_win || (ws.contains('\\') && !ws.contains('/')) {
            '\\'
        } else {
            '/'
        };
        let base = ws.trim_end_matches(['/', '\\']);
        format!("{base}{sep}logs{sep}build-{agent}.log")
    } else if is_win {
        format!("logs\\build-{agent}.log")
    } else {
        format!("/tmp/mcc-build-{agent}.log")
    }
}

/// Script POSIX de rebuild distant : expose `~/.cargo/bin` (absent du PATH SSH
/// non-interactif), capture stdout/stderr dans le journal, renomme l'ancien
/// binaire (`.old`) pour éviter ETXTBSY et le restaure en cas d'échec.
pub(super) const UNIX_REBUILD_SCRIPT: &str = "\
bin=\"$1\"; shift; log=\"$1\"; shift; exe=\"$1\"; shift; \
export PATH=\"$HOME/.cargo/bin:$HOME/.local/bin:/usr/local/cargo/bin:/usr/local/bin:$PATH\"; \
[ -f \"$HOME/.cargo/env\" ] && . \"$HOME/.cargo/env\"; \
mkdir -p \"$(dirname \"$log\")\" 2>/dev/null || true; \
{ echo \"=== [$(date -Iseconds 2>/dev/null || date)] rebuild: $exe $* ===\"; \
  [ -n \"$bin\" ] && [ -f \"$bin\" ] && mv -f \"$bin\" \"$bin.old\"; \
  if \"$exe\" \"$@\"; then \
    [ -n \"$bin\" ] && rm -f \"$bin.old\"; \
    echo \"=== BUILD OK ===\"; \
  else \
    rc=$?; \
    [ -n \"$bin\" ] && [ ! -f \"$bin\" ] && [ -f \"$bin.old\" ] && mv -f \"$bin.old\" \"$bin\"; \
    echo \"=== BUILD FAILED (exit $rc) ===\"; \
    exit $rc; \
  fi; \
} >>\"$log\" 2>&1";

/// Lance en arrière-plan `swarm-control build <agent>` sur la machine de l'instance
/// (régénère le crate à la version de l'instance puis recompile le binaire dédié ;
/// journal dans `<ws>/logs/build-<agent>.log`). Sous Linux, l'ancien binaire est
/// d'abord renommé (`.old`) : un binaire en cours d'exécution ne peut pas être écrasé
/// (ETXTBSY), et il est restauré si la compilation échoue.
pub(super) fn rebuild_agent(
    state: &Arc<AppState>,
    inst_id: &str,
    agent: &str,
) -> Result<Value, String> {
    if !agent_name_safe(agent) {
        return Err(format!("nom d'agent invalide : {agent}"));
    }
    let (via_ssh, start_cmd, detected_ws) = {
        let servers = lockv(&state.servers);
        let s = servers
            .iter()
            .find(|s| s.id == inst_id)
            .ok_or_else(|| "instance Swarm-control inconnue".to_string())?;
        let ws = detect_server(s).and_then(|m| m.workspace);
        (s.via_ssh, s.start_cmd.clone(), ws)
    };
    // Chemin du binaire de l'agent, connu par le dernier list_agents de l'instance.
    let agent_exe: Option<String> = last_agents_cache().lock().ok().and_then(|c| {
        c.get(inst_id).and_then(|arr| {
            arr.iter()
                .find(|a| a.get("name").and_then(Value::as_str) == Some(agent))
                .and_then(|a| a.get("executable").and_then(Value::as_str))
                .map(String::from)
        })
    });
    let inferred_ws = workspace_from_executable(agent_exe.as_deref());
    if via_ssh {
        let (sh, port, _, os) = manage::ssh_server_context(state, inst_id)
            .ok_or("machine SSH non enregistrée — réenregistre-la dans Machines")?;
        let target = crate::probe::SshTarget::from_host(&sh);
        let proc_info = crate::probe::ssh_inspect_port_process(&target, os.as_deref(), port)?;
        let workspace = workspace_from_args(&proc_info.args)
            .or(detected_ws)
            .or(inferred_ws);
        let args = build_args(workspace.as_deref(), agent);
        let is_win = os
            .as_deref()
            .is_some_and(|o| o.to_ascii_lowercase().contains("win"));
        let log_path = build_log_path(workspace.as_deref(), agent, is_win);
        let cmd = if is_win {
            crate::types::StartCmd {
                program: proc_info.exe.clone(),
                args,
                workdir: proc_info.cwd.clone(),
                env: Vec::new(),
            }
        } else {
            // sh -c '...' : chemins passés en arguments positionnels, jamais
            // interpolés dans le script.
            let mut sh_args = vec![
                "-c".to_string(),
                UNIX_REBUILD_SCRIPT.to_string(),
                "mcc-rebuild".to_string(),
                agent_exe.clone().unwrap_or_default(),
                log_path.clone(),
                proc_info.exe.clone(),
            ];
            sh_args.extend(args);
            crate::types::StartCmd {
                program: "sh".to_string(),
                args: sh_args,
                workdir: proc_info.cwd.clone(),
                env: Vec::new(),
            }
        };
        let pid = crate::probe::ssh_spawn_remote(&target, os.as_deref(), &cmd)?;
        invalidate_binary_info(inst_id);
        manage::add_log(
            state,
            "info",
            &format!(
                "[swarm] rebuild '{agent}' lancé sur {} ({}, log: {log_path})",
                sh.ip, proc_info.exe
            ),
        );
        return Ok(json!({
            "ok": true,
            "pid": pid,
            "host": sh.ip,
            "workspace": workspace,
            "log_path": log_path
        }));
    }
    let sc = start_cmd.ok_or(
        "instance locale non lancée par MCP Control : lancez `swarm-control build <agent>` à la main",
    )?;
    let workspace = workspace_from_args(&sc.args)
        .or(detected_ws)
        .or(inferred_ws);
    let args = build_args(workspace.as_deref(), agent);
    let log_path = build_log_path(workspace.as_deref(), agent, cfg!(windows));
    crate::probe::spawn_process(&sc.program, &args, sc.workdir.as_deref(), &sc.env)?;
    invalidate_binary_info(inst_id);
    manage::add_log(
        state,
        "info",
        &format!("[swarm] rebuild '{agent}' lancé en local ({})", sc.program),
    );
    Ok(json!({"ok": true, "workspace": workspace, "log_path": log_path}))
}
