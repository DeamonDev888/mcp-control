//! Inférence du langage et détection de conteneur (fonctions pures).

use super::*;

/// Langage inféré d'un serveur stdio depuis sa commande de lancement.
/// (La spec MCP n'expose pas le langage : serverInfo = name/title/version only.)
pub fn detect_lang_stdio(program: &str, args: &[String]) -> Option<String> {
    let p = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_lowercase();
    let p = p
        .trim_end_matches(".exe")
        .trim_end_matches(".cmd")
        .trim_end_matches(".bat");
    let lang = match p {
        "node" | "npx" | "bun" | "deno" | "tsx" | "ts-node" => "node",
        "python" | "python3" | "py" | "uv" | "uvx" | "pipx" | "poetry" | "pdm" => "python",
        "cargo" | "rustc" => "rust",
        "go" => "go",
        "java" | "javaw" | "mvn" | "gradle" => "java",
        "dotnet" => "dotnet",
        "ruby" | "bundle" => "ruby",
        "php" => "php",
        _ => {
            // binaire inconnu : indices dans les args (script .py/.js/.ts)
            let joined = args.join(" ").to_lowercase();
            if joined.contains(".py") {
                "python"
            } else if joined.contains(".js") || joined.contains(".ts") || joined.contains(".mjs") {
                "node"
            } else {
                return None;
            }
        }
    };
    Some(lang.to_string())
}

/// Langage inféré d'un serveur HTTP depuis les en-têtes de réponse
/// (Server / X-Powered-By) ou, à défaut, le nom du serveur MCP.
pub fn detect_lang_http(head: &RespHead, name: Option<&str>) -> Option<String> {
    let h = format!("{} {}", head.server, head.powered_by).to_lowercase();
    let lang = if [
        "uvicorn",
        "hypercorn",
        "gunicorn",
        "werkzeug",
        "aiohttp",
        "starlette",
        "fastapi",
        "quart",
    ]
    .iter()
    .any(|k| h.contains(k))
    {
        "python"
    } else if ["express", "next.js", "fastify", "node"]
        .iter()
        .any(|k| h.contains(k))
    {
        "node"
    } else if ["hyper", "axum", "actix", "rocket", "warp", "salvo"]
        .iter()
        .any(|k| h.contains(k))
    {
        "rust"
    } else if ["kestrel", "asp.net"].iter().any(|k| h.contains(k)) {
        "dotnet"
    } else if ["jetty", "tomcat", "undertow", "netty"]
        .iter()
        .any(|k| h.contains(k))
    {
        "java"
    } else if ["net/http", "gofiber", "fasthttp"]
        .iter()
        .any(|k| h.contains(k))
    {
        "go"
    } else {
        // pas d'en-tête exploitable : indices dans le nom du serveur
        let n = name.unwrap_or("").to_lowercase();
        if n.contains("rust") {
            "rust"
        } else if n.contains("python") {
            "python"
        } else {
            return None;
        }
    };
    Some(lang.to_string())
}

/// Normalise un nom d'exécutable (dernier segment, minuscules, sans .exe/.cmd/.bat).
pub(super) fn command_stem(program: &str) -> String {
    let p = program
        .trim()
        .trim_matches('"')
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    p.trim_end_matches(".exe")
        .trim_end_matches(".cmd")
        .trim_end_matches(".bat")
        .to_string()
}

pub(super) fn is_direct_container_cli(stem: &str) -> bool {
    matches!(
        stem,
        "docker" | "docker-compose" | "podman" | "podman-compose" | "nerdctl"
    )
}

pub(super) fn is_valid_env_assignment(tok: &str) -> bool {
    let Some((k, _)) = tok.split_once('=') else {
        return false;
    };
    let mut chars = k.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn split_shell_words_simple(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_tok = false;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
        } else if in_double {
            if c == '"' {
                in_double = false;
            } else if c == '\\' && matches!(chars.peek(), Some('"' | '\\')) {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            } else {
                cur.push(c);
            }
        } else if c.is_whitespace() {
            if has_tok {
                out.push(std::mem::take(&mut cur));
                has_tok = false;
            }
        } else if c == '\'' {
            in_single = true;
            has_tok = true;
        } else if c == '"' {
            in_double = true;
            has_tok = true;
        } else {
            cur.push(c);
            has_tok = true;
        }
    }
    if has_tok {
        out.push(cur);
    }
    let mut i = 0usize;
    while i < out.len() {
        if out[i] == "env" || out[i] == "/usr/bin/env" {
            i += 1;
            while i < out.len() && (out[i].starts_with('-') || is_valid_env_assignment(&out[i])) {
                i += 1;
            }
            continue;
        }
        if is_valid_env_assignment(&out[i]) {
            i += 1;
            continue;
        }
        break;
    }
    if i > 0 {
        out.drain(..i);
    }
    out
}

pub(super) fn valid_container_name(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 128 {
        None
    } else {
        Some(s.to_string())
    }
}

pub(super) fn extract_container_name(stem: &str, args: &[String]) -> Option<String> {
    let mut i = 0usize;
    if !matches!(stem, "docker-compose" | "podman-compose") {
        // Options globales docker/podman/nerdctl avant la sous-commande
        while i < args.len() {
            let a = args[i].as_str();
            if !a.starts_with('-') {
                break;
            }
            if matches!(
                a,
                "-H" | "--host"
                    | "-c"
                    | "--context"
                    | "--config"
                    | "-l"
                    | "--log-level"
                    | "--tlscacert"
                    | "--tlscert"
                    | "--tlskey"
            ) {
                i += 2;
            } else {
                i += 1;
            }
        }
    }
    let mut subcmd = args.get(i).map(|s| s.to_ascii_lowercase())?;
    i += 1;
    if subcmd == "compose" || matches!(stem, "docker-compose" | "podman-compose") {
        if subcmd != "compose" {
            // Pour docker-compose, le premier non-flag lu après options globales est déjà subcmd ;
            // on recule i d'un cran pour sauter d'éventuelles options compose (-f, -p, etc.)
            i -= 1;
        }
        while i < args.len() {
            let a = args[i].as_str();
            if !a.starts_with('-') {
                break;
            }
            if matches!(
                a,
                "-f" | "--file"
                    | "-p"
                    | "--project-name"
                    | "--env-file"
                    | "--profile"
                    | "--project-directory"
            ) {
                i += 2;
            } else {
                i += 1;
            }
        }
        subcmd = args.get(i).map(|s| s.to_ascii_lowercase())?;
        i += 1;
    }
    match subcmd.as_str() {
        "run" | "create" => {
            while i < args.len() {
                let a = args[i].as_str();
                if a == "--name" {
                    return args.get(i + 1).and_then(|v| valid_container_name(v));
                }
                if let Some(val) = a.strip_prefix("--name=") {
                    return valid_container_name(val);
                }
                if a == "--" || !a.starts_with('-') {
                    break;
                }
                if matches!(
                    a,
                    "-e" | "--env"
                        | "--env-file"
                        | "-p"
                        | "--publish"
                        | "-v"
                        | "--volume"
                        | "--mount"
                        | "-w"
                        | "--workdir"
                        | "-u"
                        | "--user"
                        | "--network"
                        | "--net"
                        | "--entrypoint"
                        | "--label"
                        | "-l"
                        | "-h"
                        | "--hostname"
                        | "--add-host"
                        | "--platform"
                        | "--cpus"
                        | "-m"
                        | "--memory"
                        | "--restart"
                        | "--pid"
                        | "--ipc"
                        | "--cap-add"
                        | "--cap-drop"
                        | "--device"
                        | "--dns"
                        | "--gpus"
                        | "--cidfile"
                        | "--cgroup-parent"
                        | "--expose"
                        | "--ip"
                        | "--log-driver"
                        | "--log-opt"
                        | "--pull"
                        | "--runtime"
                        | "--shm-size"
                        | "--tmpfs"
                        | "--ulimit"
                        | "--volumes-from"
                ) {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            None
        }
        "exec" => {
            while i < args.len() {
                let a = args[i].as_str();
                if a == "--" {
                    i += 1;
                    break;
                }
                if !a.starts_with('-') {
                    return valid_container_name(a);
                }
                if matches!(
                    a,
                    "-e" | "--env"
                        | "--env-file"
                        | "-u"
                        | "--user"
                        | "-w"
                        | "--workdir"
                        | "--detach-keys"
                        | "-l"
                        | "--label"
                        | "--index"
                ) {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            args.get(i)
                .filter(|s| !s.starts_with('-'))
                .and_then(|v| valid_container_name(v))
        }
        _ => None,
    }
}

pub(super) fn detect_container_cmd_depth(
    program: &str,
    args: &[String],
    depth: u8,
) -> (bool, Option<String>) {
    if depth > 3 {
        return (false, None);
    }
    let stem = command_stem(program);
    if is_direct_container_cli(&stem) {
        return (true, extract_container_name(&stem, args));
    }
    if stem == "wsl" {
        let mut i = 0usize;
        while i < args.len() {
            let a = args[i].as_str();
            if matches!(a, "--" | "-e" | "--exec") {
                i += 1;
                break;
            }
            if matches!(
                a,
                "-d" | "--distribution" | "-u" | "--user" | "--cd" | "--shell-type"
            ) {
                i += 2;
                continue;
            }
            if a.starts_with('-') {
                i += 1;
                continue;
            }
            break;
        }
        if let Some(inner_prog) = args.get(i) {
            return detect_container_cmd_depth(inner_prog, &args[i + 1..], depth + 1);
        }
        return (false, None);
    }
    if stem == "cmd" {
        let mut i = 0usize;
        while i < args.len() {
            let low = args[i].to_ascii_lowercase();
            if matches!(low.as_str(), "/c" | "/k" | "-c" | "-k") {
                let rest = &args[i + 1..];
                if rest.len() == 1 {
                    let toks = split_shell_words_simple(&rest[0]);
                    if let Some(first) = toks.first() {
                        return detect_container_cmd_depth(first, &toks[1..], depth + 1);
                    }
                } else if let Some(first) = rest.first() {
                    if first.contains(char::is_whitespace) || first.starts_with('"') {
                        let toks = split_shell_words_simple(first);
                        if let Some(head) = toks.first() {
                            let mut combined = toks[1..].to_vec();
                            combined.extend_from_slice(&rest[1..]);
                            return detect_container_cmd_depth(head, &combined, depth + 1);
                        }
                    } else {
                        return detect_container_cmd_depth(first, &rest[1..], depth + 1);
                    }
                }
                return (false, None);
            }
            i += 1;
        }
        return (false, None);
    }
    if matches!(stem.as_str(), "sh" | "bash" | "zsh" | "ash" | "dash") {
        for (i, a) in args.iter().enumerate() {
            let is_c = a == "-c"
                || (a.starts_with('-')
                    && !a.starts_with("--")
                    && a.ends_with('c')
                    && a[1..].chars().all(|ch| ch.is_ascii_alphabetic()));
            if is_c {
                if let Some(script) = args.get(i + 1) {
                    let toks = split_shell_words_simple(script);
                    if let Some(first) = toks.first() {
                        return detect_container_cmd_depth(first, &toks[1..], depth + 1);
                    }
                }
                return (false, None);
            }
        }
        return (false, None);
    }
    if matches!(stem.as_str(), "powershell" | "pwsh") {
        for (i, a) in args.iter().enumerate() {
            let low = a.to_ascii_lowercase();
            if matches!(low.as_str(), "-c" | "-command" | "/c" | "/command") {
                let rest = &args[i + 1..];
                if rest.len() == 1 {
                    let mut toks = split_shell_words_simple(&rest[0]);
                    if toks.first().is_some_and(|t| t == "&") {
                        toks.remove(0);
                    }
                    if let Some(first) = toks.first() {
                        return detect_container_cmd_depth(first, &toks[1..], depth + 1);
                    }
                } else if !rest.is_empty() {
                    let start = usize::from(rest[0] == "&");
                    if let Some(first) = rest.get(start) {
                        return detect_container_cmd_depth(first, &rest[start + 1..], depth + 1);
                    }
                }
                return (false, None);
            }
        }
        return (false, None);
    }
    (false, None)
}

/// Détecte si une commande de lancement exécute le serveur MCP dans un conteneur
/// (`docker`, `docker-compose`, `podman`, `podman-compose`, `nerdctl`, ou via
/// `wsl`/`cmd`/`sh`/`bash`/`powershell`).
///
/// Ne déclenche PAS de faux positif sur `npx @modelcontextprotocol/server-docker`
/// ou `uvx docker-mcp` (qui pilotent Docker depuis l'hôte).
pub fn detect_container_cmd(program: &str, args: &[String]) -> (bool, Option<String>) {
    detect_container_cmd_depth(program, args, 0)
}

/// Détecte si un `Server` lance un conteneur via son transport stdio ou sa `start_cmd`.
pub fn server_cmd_in_container(s: &crate::types::Server) -> (bool, Option<String>) {
    if let crate::types::Transport::Stdio { program, args, .. } = &s.transport {
        let res = detect_container_cmd(program, args);
        if res.0 {
            return res;
        }
    }
    if let Some(ref cmd) = s.start_cmd {
        return detect_container_cmd(&cmd.program, &cmd.args);
    }
    (false, None)
}

/// Vrai si le nom d'image de processus qui écoute un port local correspond à un
/// proxy/runtime de conteneur (Docker Desktop, docker-proxy, Podman, containerd).
/// N'inclut PAS `wslrelay` seul (utilisé aussi par WSL2 hors conteneur).
pub fn is_container_proxy_image(image: &str) -> bool {
    let i = image.trim().to_ascii_lowercase();
    let i = i.trim_end_matches(".exe");
    matches!(
        i,
        "com.docker.backend"
            | "docker-proxy"
            | "vpnkit"
            | "com.docker.vpnkit"
            | "gvproxy"
            | "dockerd"
            | "podman"
            | "rootlesskit"
            | "slirp4netns"
            | "pasta"
            | "conmon"
            | "containerd-shim"
            | "containerd-shim-runc-v2"
            | "limactl"
            | "lima-guestagent"
    )
}

/// Vrai si le texte `/proc/<pid>/cgroup` indique un processus isolé dans un
/// conteneur (Docker, Kubernetes/containerd, CRI-O, Podman/libpod, LXC),
/// sans faux positif sur `docker.service` côté hôte.
pub fn is_cgroup_in_container(cgroup_text: &str) -> bool {
    for raw in cgroup_text.lines() {
        let low = raw.trim().to_ascii_lowercase();
        if low.is_empty() {
            continue;
        }
        if low.contains("/docker/")
            || (low.contains("/docker-") && low.contains(".scope"))
            || low.contains("/kubepods")
            || low.contains("/cri-containerd-")
            || low.contains("/containerd/")
            || low.contains("/crio-")
            || low.contains("/libpod-")
            || low.contains("/libpod/")
            || low.contains("/lxc/")
            || low.contains("/lxc.payload.")
        {
            return true;
        }
    }
    false
}

/// Parse la sortie de `docker ps --format '{{.Names}}|{{.Ports}}'` (ou Podman)
/// en table `port TCP hôte publié -> nom du conteneur`.
/// Ignore les ports exposés sans mapping hôte (sans `->`) et les ports UDP/SCTP.
pub fn parse_docker_ps_ports(output: &str) -> std::collections::HashMap<u16, String> {
    let mut map = std::collections::HashMap::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((raw_name, raw_rest)) = line.split_once('|').or_else(|| line.split_once('\t'))
        else {
            continue;
        };
        let raw_ports = raw_rest.split_once('|').map_or(raw_rest, |(p, _)| p);
        let name = raw_name.trim();
        if name.is_empty() || raw_ports.trim().is_empty() {
            continue;
        }
        for entry in raw_ports.split(',') {
            let entry = entry.trim();
            let Some((host_part, container_part)) = entry.split_once("->") else {
                continue;
            };
            let proto_low = container_part.trim().to_ascii_lowercase();
            if proto_low.ends_with("/udp") || proto_low.ends_with("/sctp") {
                continue;
            }
            let port_spec = host_part.rsplit(':').next().unwrap_or(host_part).trim();
            if let Some((a_s, b_s)) = port_spec.split_once('-') {
                if let (Ok(a), Ok(b)) = (a_s.trim().parse::<u16>(), b_s.trim().parse::<u16>()) {
                    if a > 0 && a <= b && (b - a) < 64 {
                        for p in a..=b {
                            map.entry(p).or_insert_with(|| name.to_string());
                        }
                    }
                }
            } else if let Ok(p) = port_spec.parse::<u16>() {
                if p > 0 {
                    map.entry(p).or_insert_with(|| name.to_string());
                }
            }
        }
    }
    map
}

/// Parse `ss -tlnp` en table `port -> Vec<(Option<pid>, nom_process)>`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_ss_port_owners(
    text: &str,
) -> std::collections::HashMap<u16, Vec<(Option<u32>, String)>> {
    let mut map: std::collections::HashMap<u16, Vec<(Option<u32>, String)>> =
        std::collections::HashMap::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        let Some(listen_idx) = toks.iter().position(|&t| t == "LISTEN") else {
            continue;
        };
        let Some(local_addr) = toks.get(listen_idx + 3) else {
            continue;
        };
        let Some(port) = local_addr
            .rsplit_once(':')
            .and_then(|(_, p)| p.parse::<u16>().ok())
        else {
            continue;
        };
        let Some(users_pos) = line.find("users:(") else {
            continue;
        };
        let mut rest = &line[users_pos + "users:(".len()..];
        while let Some(q_start) = rest.find("(\"") {
            let after_q = &rest[q_start + 2..];
            let Some(q_end) = after_q.find('"') else {
                break;
            };
            let comm = after_q[..q_end].trim().to_ascii_lowercase();
            let after_comm = &after_q[q_end + 1..];
            let seg_end = after_comm.find(')').unwrap_or(after_comm.len());
            let seg = &after_comm[..seg_end];
            let pid = seg.split(',').find_map(|part| {
                part.trim()
                    .strip_prefix("pid=")
                    .and_then(|v| v.parse::<u32>().ok())
            });
            if !comm.is_empty() {
                let entry = map.entry(port).or_default();
                if !entry.iter().any(|(ep, ec)| *ep == pid && ec == &comm) {
                    entry.push((pid, comm));
                }
            }
            rest = &after_comm[seg_end..];
        }
    }
    map
}

/// Analyse la sortie combinée `docker ps` + `ss -tlnp` + `/proc/<pid>/cgroup`
/// collectée lors d'une sonde SSH.
pub fn parse_ssh_container_probe(
    docker_out: &str,
    ss_out: &str,
    port: u16,
) -> (bool, Option<String>) {
    if let Some(name) = parse_docker_ps_ports(docker_out).get(&port) {
        return (true, Some(name.clone()));
    }
    let owners = parse_ss_port_owners(ss_out);
    if owners
        .get(&port)
        .is_some_and(|list| list.iter().any(|(_, img)| is_container_proxy_image(img)))
    {
        return (true, None);
    }
    if is_cgroup_in_container(ss_out) {
        return (true, None);
    }
    (false, None)
}

/// Extrait le langage inféré depuis l'image Docker d'un conteneur publiant `port`
/// (format `docker ps --format '{{.Names}}|{{.Ports}}|{{.Image}}'`).
pub fn parse_docker_ps_image_lang(output: &str, port: u16) -> Option<String> {
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let Some(name) = parts.next() else { continue };
        let Some(ports) = parts.next() else { continue };
        let Some(image) = parts.next() else { continue };
        let fake = format!("{}|{}", name.trim(), ports.trim());
        if !parse_docker_ps_ports(&fake).contains_key(&port) {
            continue;
        }
        let img = image.trim().to_ascii_lowercase();
        let lang = if img.contains("python")
            || img.contains("uvicorn")
            || img.contains("fastapi")
            || img.contains("fastmcp")
        {
            "python"
        } else if img.contains("node") || img.contains("deno") || img.contains("bun") {
            "node"
        } else if img.contains("rust") || img.contains("litemcp") {
            "rust"
        } else if img.contains("golang") || img.starts_with("go:") || img.contains("/go:") {
            "go"
        } else if img.contains("openjdk")
            || img.contains("temurin")
            || img.contains("corretto")
            || img.contains("java")
        {
            "java"
        } else if img.contains("dotnet") || img.contains("aspnet") {
            "dotnet"
        } else if img.contains("ruby") {
            "ruby"
        } else if img.contains("php") {
            "php"
        } else {
            continue;
        };
        return Some(lang.to_string());
    }
    None
}

/// Parse un bloc d'en-têtes HTTP brut (issu de `curl -D`) en `(status_code, RespHead, www_authenticate)`.
/// En cas de blocs multiples (ex. `100 Continue` puis `200 OK`), conserve le dernier bloc HTTP.
pub fn parse_http_head_and_status(raw_headers: &str) -> (u16, RespHead, String) {
    let mut status_code: u16 = 0;
    let mut head = RespHead::default();
    let mut www_auth = String::new();
    for line in raw_headers.lines() {
        let l = line.trim_end_matches('\r');
        let low = l.to_ascii_lowercase();
        if low.starts_with("http/") {
            status_code = l
                .split_whitespace()
                .nth(1)
                .and_then(|c| c.parse::<u16>().ok())
                .unwrap_or(0);
            head = RespHead::default();
            www_auth.clear();
            continue;
        }
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        let k_low = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match k_low.as_str() {
            "content-type" => head.content_type = val.to_ascii_lowercase(),
            "server" => head.server = val.to_string(),
            "x-powered-by" => head.powered_by = val.to_string(),
            "mcp-session-id" => head.session_id = val.to_string(),
            "www-authenticate" => www_auth = val.to_string(),
            _ => {}
        }
    }
    (status_code, head, www_auth)
}

/// Infère le langage depuis la sortie `/proc/<pid>/cmdline`, `/proc/<pid>/exe` et marqueurs ELF
/// collectée lors d'une sonde SSH.
pub fn detect_lang_from_proc_text(proc_out: &str) -> Option<String> {
    for raw_line in proc_out.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "__MCC_ELF_RUST__" {
            return Some("rust".to_string());
        }
        if line == "__MCC_ELF_GO__" {
            return Some("go".to_string());
        }
        let toks: Vec<String> = line.split_whitespace().map(String::from).collect();
        if let Some((prog, args)) = toks.split_first() {
            if let Some(lang) = detect_lang_stdio(prog, args) {
                return Some(lang);
            }
        }
        let low = line.to_ascii_lowercase();
        if low.contains("uvicorn")
            || low.contains("gunicorn")
            || low.contains("hypercorn")
            || low.contains("fastmcp")
            || low.contains("fastapi")
            || low.contains("starlette")
            || low.contains("/.venv/")
            || low.contains("/venv/")
            || low.contains("site-packages")
        {
            return Some("python".to_string());
        }
        if low.contains("node_modules") || low.contains("tsx") || low.contains("ts-node") {
            return Some("node".to_string());
        }
        if low.contains(".jar") {
            return Some("java".to_string());
        }
        if low.contains(".rb") {
            return Some("ruby".to_string());
        }
        if low.contains(".php") {
            return Some("php".to_string());
        }
        if low.contains("/.cargo/")
            || low.contains("/target/release/")
            || low.contains("/target/debug/")
        {
            return Some("rust".to_string());
        }
    }
    None
}

/// Extrait `(pid, lang)` d'un serveur distant depuis `ss -tlnp`, `/proc/<pid>/*` et `docker ps`.
pub fn parse_ssh_proc_lang_and_pid(
    ss_out: &str,
    proc_out: &str,
    docker_out: &str,
    port: u16,
) -> (Option<u32>, Option<String>) {
    let owners = parse_ss_port_owners(ss_out);
    let list = owners.get(&port);
    let pid = list.and_then(|v| v.iter().find_map(|(p, _)| *p));
    let lang = list
        .and_then(|v| {
            v.iter().find_map(|(_, comm)| {
                detect_lang_from_image(comm).or_else(|| {
                    let c = comm.to_ascii_lowercase();
                    if matches!(c.as_str(), "uvicorn" | "gunicorn" | "hypercorn" | "fastmcp") {
                        Some("python".to_string())
                    } else if matches!(c.as_str(), "tsx" | "ts-node") {
                        Some("node".to_string())
                    } else {
                        None
                    }
                })
            })
        })
        .or_else(|| detect_lang_from_proc_text(proc_out))
        .or_else(|| parse_docker_ps_image_lang(docker_out, port));
    (pid, lang)
}

/// Détecte si la réponse `curl -s -i` à `GET /sse` correspond à un endpoint SSE legacy.
pub fn parse_ssh_sse_endpoint(sse_out: &str) -> bool {
    let trimmed = sse_out.trim_start();
    let low = trimmed.to_ascii_lowercase();
    let status_ok = low.starts_with("http/1.1 2")
        || low.starts_with("http/1.0 2")
        || low.starts_with("http/2 2");
    status_ok && (low.contains("event:") || low.contains("text/event-stream"))
}

/// Détecte si la réponse `curl -s -i` à une requête WebSocket upgrade renvoie `101 Switching Protocols`.
pub fn parse_ssh_ws_upgrade(ws_out: &str) -> bool {
    let low = ws_out.trim_start().to_ascii_lowercase();
    low.starts_with("http/1.1 101") || low.starts_with("http/1.0 101")
}
