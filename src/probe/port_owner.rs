//! Propriétaire d'un port local (`docker ps`, table des sockets), mis en cache par cycle.

use super::*;

pub(super) fn resolve_container_cli(name: &str) -> Option<std::path::PathBuf> {
    let cwd = std::env::current_dir().ok();
    let is_cwd = |dir: &std::path::Path| -> bool {
        let Some(ref c) = cwd else {
            return false;
        };
        #[cfg(windows)]
        {
            dir.to_string_lossy()
                .eq_ignore_ascii_case(&c.to_string_lossy())
        }
        #[cfg(not(windows))]
        {
            dir == c
        }
    };
    #[cfg(windows)]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        for env_key in ["ProgramFiles", "ProgramW6432"] {
            if let Ok(pf) = std::env::var(env_key) {
                if name == "docker" {
                    candidates.push(
                        std::path::Path::new(&pf)
                            .join("Docker")
                            .join("Docker")
                            .join("resources")
                            .join("bin")
                            .join("docker.exe"),
                    );
                } else if name == "podman" {
                    candidates.push(
                        std::path::Path::new(&pf)
                            .join("RedHat")
                            .join("Podman")
                            .join("podman.exe"),
                    );
                }
            }
        }
        if name == "docker" {
            if let Ok(local_app) = std::env::var("LocalAppData") {
                candidates.push(
                    std::path::Path::new(&local_app)
                        .join("Programs")
                        .join("Docker")
                        .join("Docker")
                        .join("resources")
                        .join("bin")
                        .join("docker.exe"),
                );
            }
        }
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
        let path_var = std::env::var("PATH").unwrap_or_default();
        for raw_dir in path_var.split(';') {
            let dir = raw_dir.trim().trim_matches('"').trim();
            if dir.is_empty() {
                continue;
            }
            let dir_path = std::path::Path::new(dir);
            if !dir_path.is_absolute() || is_cwd(dir_path) {
                continue;
            }
            let cand = dir_path.join(format!("{name}.exe"));
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        for prefix in ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
            let cand = std::path::Path::new(prefix).join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
        let path_var = std::env::var("PATH").unwrap_or_default();
        for raw_dir in path_var.split(':') {
            let dir = raw_dir.trim();
            if dir.is_empty() {
                continue;
            }
            let dir_path = std::path::Path::new(dir);
            if !dir_path.is_absolute() || is_cwd(dir_path) {
                continue;
            }
            let cand = dir_path.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }
}

pub(super) fn run_docker_ps_ports() -> Option<std::collections::HashMap<u16, String>> {
    const MAX_DOCKER_PS_BYTES: usize = 256 * 1024;
    for cli in ["docker", "podman"] {
        let Some(bin) = resolve_container_cli(cli) else {
            continue;
        };
        let mut cmd = Command::new(&bin);
        cmd.args(["ps", "--format", "{{.Names}}|{{.Ports}}"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        probe_hidden_cmd(&mut cmd);
        let Ok(mut child) = cmd.spawn() else {
            continue;
        };
        let out_reader = child
            .stdout
            .take()
            .map(|sout| std::thread::spawn(move || read_bounded_pipe(sout, MAX_DOCKER_PS_BYTES)));
        let deadline = Instant::now() + Duration::from_millis(1500);
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break None,
            }
        };
        let bytes = out_reader.and_then(|h| h.join().ok()).unwrap_or_default();
        if timed_out || !status.is_some_and(|s| s.success()) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        return Some(parse_docker_ps_ports(&text));
    }
    None
}

/// Génération du cycle de sondage pour mutualiser la table port → process
/// (P-3 : une seule construction `netstat` + `tasklist` + `docker ps` par cycle,
/// partagée par tous les workers sans tempête de spawns concurrents).
pub(super) static PORT_OWNER_CYCLE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

/// Démarre un nouveau cycle de sondage : invalide la table port → process
/// construite au cycle précédent (appelé au début de `poll_all`).
pub fn begin_port_owner_cycle() {
    PORT_OWNER_CYCLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub(super) struct PortOwnerCache {
    cycle: u64,
    built_at: Instant,
    owners: std::collections::HashMap<u16, Vec<(Option<u32>, String)>>,
    docker_ports: std::collections::HashMap<u16, String>,
    docker_retry_after: Option<Instant>,
}

pub(super) fn with_port_owner_cache<F, R>(f: F) -> R
where
    F: FnOnce(&PortOwnerCache) -> R,
{
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<PortOwnerCache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        Mutex::new(PortOwnerCache {
            cycle: 0,
            built_at: Instant::now() - Duration::from_secs(60),
            owners: HashMap::new(),
            docker_ports: HashMap::new(),
            docker_retry_after: None,
        })
    });
    let cur_cycle = PORT_OWNER_CYCLE.load(Ordering::Relaxed);
    let mut g = cache.lock().unwrap_or_else(|p| p.into_inner());
    let fresh = g.cycle == cur_cycle && g.built_at.elapsed() < Duration::from_secs(10);
    if !fresh {
        g.owners = build_port_owner_map();
        let can_docker = g
            .docker_retry_after
            .is_none_or(|until| Instant::now() >= until);
        if can_docker {
            match run_docker_ps_ports() {
                Some(dp) => {
                    g.docker_ports = dp;
                    g.docker_retry_after = None;
                }
                None => {
                    g.docker_ports.clear();
                    g.docker_retry_after = Some(Instant::now() + Duration::from_secs(60));
                }
            }
        }
        g.cycle = cur_cycle;
        g.built_at = Instant::now();
    }
    f(&g)
}

/// Langage inféré du process qui écoute réellement un port local
/// (Windows : netstat -ano → PID → tasklist → image ; Linux : ss -tlnp).
/// Mutualisé par cycle de sondage (verrou unique : 12 workers parallèles ne
/// déclenchent qu'UN SEUL `netstat` + `tasklist`, plus repli TTL 10 s hors cycle).
pub fn port_owner_lang(port: u16) -> Option<String> {
    with_port_owner_cache(|g| {
        g.owners
            .get(&port)
            .and_then(|list| list.iter().find_map(|(_, img)| detect_lang_from_image(img)))
    })
}

/// Détecte si un port TCP local est servi par un conteneur (Docker/Podman/containerd).
/// Sources : `docker ps` / `podman ps`, nom d'image proxy de conteneur, et sous
/// Linux `/proc/<pid>/cgroup`.
pub fn port_owner_container(port: u16) -> (bool, Option<String>) {
    with_port_owner_cache(|g| {
        if let Some(name) = g.docker_ports.get(&port) {
            return (true, Some(name.clone()));
        }
        if let Some(list) = g.owners.get(&port) {
            if list.iter().any(|(_, img)| is_container_proxy_image(img)) {
                return (true, None);
            }
            #[cfg(target_os = "linux")]
            for (pid_opt, _) in list {
                if let Some(pid) = pid_opt {
                    if let Ok(cg) = std::fs::read_to_string(format!("/proc/{pid}/cgroup")) {
                        if is_cgroup_in_container(&cg) {
                            return (true, None);
                        }
                    }
                }
            }
        }
        (false, None)
    })
}

/// port → liste des `(pid, nom d'image)` des process propriétaires (Windows).
#[cfg(windows)]
pub(super) fn build_port_owner_map() -> std::collections::HashMap<u16, Vec<(Option<u32>, String)>> {
    use std::collections::HashMap;
    let mut ports: Vec<(u16, u32)> = Vec::new();
    let mut c = Command::new(system_tool("netstat"));
    if let Ok(out) = hidden(&mut c).args(["-ano"]).output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() >= 5 && toks.contains(&"LISTENING") {
                if let (Some(addr), Some(pid)) = (toks.get(1), toks.last()) {
                    if let (Some(p), Ok(pid)) = (
                        addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()),
                        pid.parse::<u32>(),
                    ) {
                        ports.push((p, pid));
                    }
                }
            }
        }
    }
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut t = Command::new(system_tool("tasklist"));
    if let Ok(out) = hidden(&mut t).args(["/FO", "CSV", "/NH"]).output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let cols: Vec<&str> = line.split("\",\"").collect();
            if cols.len() > 1 {
                let name = cols[0].trim_matches('"').to_lowercase();
                if let Ok(pid) = cols[1].trim_matches('"').parse::<u32>() {
                    names.insert(pid, name);
                }
            }
        }
    }
    let mut map: HashMap<u16, Vec<(Option<u32>, String)>> = HashMap::new();
    for (p, pid) in ports {
        if let Some(n) = names.get(&pid) {
            let entry = map.entry(p).or_default();
            if !entry.iter().any(|(ep, en)| *ep == Some(pid) && en == n) {
                entry.push((Some(pid), n.clone()));
            }
        }
    }
    map
}

#[cfg(target_os = "linux")]
pub(super) fn build_port_owner_map() -> std::collections::HashMap<u16, Vec<(Option<u32>, String)>> {
    let mut c = Command::new("ss");
    probe_hidden_cmd(&mut c);
    match c.args(["-tlnp"]).output() {
        Ok(out) => parse_ss_port_owners(&String::from_utf8_lossy(&out.stdout)),
        Err(_) => std::collections::HashMap::new(),
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub(super) fn build_port_owner_map() -> std::collections::HashMap<u16, Vec<(Option<u32>, String)>> {
    std::collections::HashMap::new()
}

/// Image de process → langage (node.exe, python.exe, java.exe…).
pub fn detect_lang_from_image(image: &str) -> Option<String> {
    let i = image.to_lowercase();
    let i = i.trim_end_matches(".exe");
    let lang = if ["node", "deno", "bun"].contains(&i) {
        "node"
    } else if i.starts_with("python") {
        "python"
    } else if ["java", "javaw"].contains(&i) {
        "java"
    } else if i == "dotnet" {
        "dotnet"
    } else if i == "ruby" {
        "ruby"
    } else if i == "php" {
        "php"
    } else {
        return None;
    };
    Some(lang.to_string())
}
