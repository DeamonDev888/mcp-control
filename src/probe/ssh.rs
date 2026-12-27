//! Transport SSH : arguments, exécution bornée, santé et ports distants.

use super::*;

// ---------- découverte SSH d'une machine distante ----------

/// Sanitize d'un hôte/utilisateur pour la ligne de commande ssh (anti-injection :
/// ces valeurs arrivent de l'UI). Hôte : lettres/chiffres/point/tiret/deux-points
/// (IPv6) ; utilisateur : lettres/chiffres/point/tiret/underscore.
pub(crate) fn ssh_safe(s: &str) -> Option<String> {
    let ok = !s.is_empty()
        && s.len() <= 253
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    if ok {
        Some(s.to_string())
    } else {
        None
    }
}

/// Ports système écartés de la découverte (écouteurs Windows/Linux sans MCP).
pub(super) const SSH_PORTS_EXCLUDES: &[u16] = &[
    22, 53, 88, 135, 139, 389, 445, 464, 636, 2179, 3268, 3269, 3389, 5040, 5353, 5355, 5357, 5985,
    47001,
];

/// Parse la sortie `netstat -ano | findstr LISTENING` (Windows) ou `ss -tln` /
/// `netstat -tln` (Linux) en liste de ports en écoute, ports système écartés.
pub fn parse_listening_ports(text: &str) -> Vec<u16> {
    let mut ports = std::collections::BTreeSet::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        // Windows : "TCP    0.0.0.0:8080    0.0.0.0:0    LISTENING    1234"
        if toks.len() >= 4 && toks.contains(&"LISTENING") {
            if let Some(p) = toks[1]
                .rsplit(':')
                .next()
                .and_then(|x| x.parse::<u16>().ok())
            {
                ports.insert(p);
            }
            continue;
        }
        // Linux (ss / netstat -tln) : "LISTEN 0 128 0.0.0.0:8080 ..."
        //  — séparateur ':' ;
        // BSD/macOS (netstat -an -p tcp) : "tcp4 0 0 127.0.0.1.8080 *.* LISTEN"
        //  — séparateur '.', y compris l'IPv6 imprimée "::1.8080" (zone "%lo0"
        //  possible avant le point).
        if toks.contains(&"LISTEN") {
            for t in &toks {
                if let Some((addr, port)) = t.rsplit_once(':') {
                    if (addr.contains('.')
                        || addr == "*"
                        || addr.starts_with('[')
                        || addr.contains(':'))
                        && port.parse::<u16>().map(|p| p > 0).unwrap_or(false)
                    {
                        ports.insert(port.parse::<u16>().unwrap_or(0));
                        break;
                    }
                }
                // forme BSD : le port suit le DERNIER point, l'adresse avant
                // ("127.0.0.1.8080", "*.8080", "::1.8080", "fe80::1%lo0.22")
                if let Some((addr, port)) = t.rsplit_once('.') {
                    if (addr.contains('.') || addr.contains('*') || addr.contains(':'))
                        && port.parse::<u16>().map(|p| p > 0).unwrap_or(false)
                    {
                        ports.insert(port.parse::<u16>().unwrap_or(0));
                        break;
                    }
                }
            }
        }
    }
    ports
        .into_iter()
        .filter(|p| !SSH_PORTS_EXCLUDES.contains(p))
        .collect()
}

/// CREATE_NO_WINDOW pour tout process utilitaire (ssh, powershell…) : aucune
/// console ne doit s'ouvrir depuis une app GUI.
pub fn probe_hidden_cmd(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Indice diagnostic sur une erreur `ssh` (pur, testable).
/// NB : « connect to host … port 22: Permission denied » (blocage socket/pare-feu
/// local) doit être classé comme machine injoignable AVANT le test « permission
/// denied » d'un refus d'authentification par clé publique.
pub(super) fn ssh_error_hint(stderr: &str) -> &'static str {
    let low = stderr.to_lowercase();
    if low.contains("could not resolve")
        || low.contains("timed out")
        || low.contains("connection refused")
        || low.contains("no route to host")
        || low.contains("network is unreachable")
        || low.contains("connect to host")
    {
        " — machine injoignable (LAN coupé / VPN actif, ou machine éteinte)"
    } else if low.contains("permission denied") || low.contains("publickey") {
        " — clé SSH refusée (ajoute ta clé publique dans authorized_keys de la machine ; \
le mot de passe n'est pas possible en non-interactif)"
    } else {
        ""
    }
}

/// Cible SSH complète (hôte, utilisateur, port optionnel, clé privée optionnelle).
#[derive(Clone, Copy, Debug)]
pub struct SshTarget<'a> {
    pub host: &'a str,
    pub user: &'a str,
    pub port: Option<u16>,
    pub identity_file: Option<&'a str>,
}

impl<'a> SshTarget<'a> {
    pub fn simple(host: &'a str, user: &'a str) -> Self {
        Self {
            host,
            user,
            port: None,
            identity_file: None,
        }
    }

    pub fn from_host(h: &'a crate::types::SshHost) -> Self {
        Self {
            host: &h.ip,
            user: &h.user,
            port: h.port,
            identity_file: h.identity_file.as_deref(),
        }
    }
}

/// Sanitize un chemin local passé à `ssh -i` (non vide, <= 512, aucun caractère
/// de contrôle, `-` en tête ni préfixe UNC/périphérique Win32 même à slashs mixtes, MC-C12).
pub fn ssh_path_safe(s: &str) -> Option<String> {
    let t = s.trim();
    let norm = t.replace('/', "\\");
    if t.is_empty()
        || t.len() > 512
        || t.starts_with('-')
        || norm.starts_with("\\\\")
        || norm.starts_with("\\??\\")
        || t.chars().any(|c| c.is_control() || c == '\0')
    {
        return None;
    }
    Some(t.to_string())
}

/// Échappe une chaîne quelconque pour un shell POSIX (`'...'` avec `'\''`).
/// Refuse `\0`, `\r`, `\n`.
pub fn posix_shell_quote(s: &str) -> Result<String, String> {
    if s.chars().any(|c| matches!(c, '\0' | '\r' | '\n')) {
        return Err("caractère de contrôle interdit dans un argument shell".to_string());
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    Ok(out)
}

pub(super) fn env_key_safe(k: &str) -> bool {
    let mut chars = k.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    k.len() <= 128
        && (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn ps_quote(s: &str) -> Result<String, String> {
    if s.chars().any(|c| matches!(c, '\0' | '\r' | '\n')) {
        return Err("caractère de contrôle interdit dans un argument PowerShell".to_string());
    }
    Ok(format!("'{}'", s.replace('\'', "''")))
}

/// Vrai pour une adresse IPv4 privée/LAN ou loopback (`127.*`, `10.*`,
/// `192.168.*`, `172.16–31.*`, `::1`, `localhost`) — permet d'appliquer un
/// `ConnectTimeout` court (3 s max) au lieu d'attendre 8–15 s si la machine est
/// éteinte.
pub(super) fn is_lan_or_loopback_host(host: &str) -> bool {
    let h = host.trim();
    if h.eq_ignore_ascii_case("localhost") || h == "::1" {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local();
    }
    false
}

// TODO(russh): Point d'intégration principal pour le pool de sessions SSH
// persistantes (`russh::client::Handle` par `(host, port, user, identity_file)`).
// Quand `russh` sera intégré :
//   1. Créer un module `src/ssh_pool.rs` gérant un `HashMap<SshPoolKey, Arc<russh::client::Handle>>`
//      avec reconnexion automatique + keepalive (`KeepaliveInterval = 15s`).
//   2. `ssh_exec_stdin` (ci-dessous) ouvrira simplement un canal `handle.channel_open_session().await`
//      + `channel.exec(true, remote_cmd).await` en quelques millisecondes, SANS spawner `ssh.exe`
//      ni créer 3 threads OS par appel, et SANS saturer `MaxStartups` côté `sshd`.
//   3. Garder `build_ssh_args` + `ssh.exe` en fallback uniquement si l'auth requiert un
//      ProxyJump / agent SSH système non supporté par `russh`.
pub(crate) fn build_ssh_args(
    target: &SshTarget<'_>,
    remote_cmd: &str,
    connect_timeout: u64,
) -> Result<Vec<String>, String> {
    let host = ssh_safe(target.host).ok_or_else(|| "hôte invalide".to_string())?;
    let user = ssh_safe(target.user).ok_or_else(|| "utilisateur SSH invalide".to_string())?;
    let eff_timeout = if is_lan_or_loopback_host(&host) {
        connect_timeout.clamp(2, 3)
    } else {
        connect_timeout.clamp(2, 15)
    };
    let mut args = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
        "-o".to_string(),
        format!("ConnectTimeout={eff_timeout}"),
        "-o".to_string(),
        "ServerAliveInterval=5".to_string(),
        "-o".to_string(),
        "ServerAliveCountMax=2".to_string(),
    ];
    if let Some(port) = target.port {
        if port == 0 {
            return Err("port SSH invalide".to_string());
        }
        if port != 22 {
            args.push("-p".to_string());
            args.push(port.to_string());
        }
    }
    if let Some(raw_key) = target
        .identity_file
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let key = ssh_path_safe(raw_key).ok_or_else(|| "chemin de clé SSH invalide".to_string())?;
        args.push("-i".to_string());
        args.push(key);
    }
    args.push("--".to_string());
    args.push(format!("{user}@{host}"));
    args.push(remote_cmd.to_string());
    Ok(args)
}

/// Exécute une commande sur la machine distante via le client ssh système
/// (aucune dépendance : ssh.exe/OpenSSH livré avec Windows). Auth par clé
/// obligatoire : BatchMode interdit toute invite. Routée via [`ssh_exec_stdin`]
/// pour garantir une lecture bornée (4 Mio) et une échéance globale `[H-11]`.
pub(super) fn ssh_exec_target(
    target: &SshTarget<'_>,
    remote_cmd: &str,
    connect_timeout: u64,
) -> Result<String, String> {
    let io_timeout = connect_timeout.saturating_add(12).clamp(15, 60);
    ssh_exec_stdin(target, remote_cmd, b"", connect_timeout, io_timeout)
}

#[allow(dead_code)]
pub(super) fn ssh_exec(
    host: &str,
    user: &str,
    remote_cmd: &str,
    connect_timeout: u64,
) -> Result<String, String> {
    ssh_exec_target(&SshTarget::simple(host, user), remote_cmd, connect_timeout)
}

pub(super) fn read_bounded_pipe<R: Read>(mut r: R, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    while out.len() < max_bytes {
        match r.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let take = n.min(max_bytes - out.len());
                out.extend_from_slice(&buf[..take]);
            }
        }
    }
    out
}

/// Exécute une commande SSH en poussant `stdin_bytes` puis en fermant stdin (EOF),
/// avec lecture bornée (4 Mio) et échéance globale.
///
/// Passe en priorité par le pool de sessions persistantes `russh` (`crate::ssh_pool`)
/// pour éviter de spawner `ssh.exe` + 3 threads OS à chaque appel, et bascule
/// automatiquement sur le client `ssh.exe` système si `PoolOutcome::Fallback` est
/// retourné (ex. clé protégée par passphrase / `ssh-agent` / `ProxyJump`).
pub(super) fn ssh_exec_stdin(
    target: &SshTarget<'_>,
    remote_cmd: &str,
    stdin_bytes: &[u8],
    connect_timeout: u64,
    io_timeout_secs: u64,
) -> Result<String, String> {
    const MAX_SSH_PIPE: usize = 4 * 1024 * 1024;
    let args = build_ssh_args(target, remote_cmd, connect_timeout)?;

    let eff_connect = if is_lan_or_loopback_host(target.host) {
        connect_timeout.clamp(2, 3)
    } else {
        connect_timeout.clamp(2, 15)
    };
    let pool_key = crate::ssh_pool::SshPoolKey::new(
        target.host,
        target.port,
        target.user,
        target.identity_file,
    );
    match crate::ssh_pool::try_exec(
        pool_key,
        remote_cmd,
        stdin_bytes,
        eff_connect,
        io_timeout_secs,
    ) {
        crate::ssh_pool::PoolOutcome::Ok(out) => return Ok(out),
        crate::ssh_pool::PoolOutcome::Err(e) => return Err(e),
        crate::ssh_pool::PoolOutcome::Fallback => {}
    }

    let mut cmd = system_command("ssh");
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    probe_hidden_cmd(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("client ssh introuvable ou injoignable : {e}"))?;

    let payload = stdin_bytes.to_vec();
    let writer = child.stdin.take().map(|mut sin| {
        std::thread::spawn(move || {
            let _ = sin.write_all(&payload);
            let _ = sin.flush();
            // sin est droppé ici → EOF côté distant
        })
    });
    let out_reader = child
        .stdout
        .take()
        .map(|sout| std::thread::spawn(move || read_bounded_pipe(sout, MAX_SSH_PIPE)));
    let err_reader = child
        .stderr
        .take()
        .map(|serr| std::thread::spawn(move || read_bounded_pipe(serr, MAX_SSH_PIPE)));

    let deadline = Instant::now() + Duration::from_secs(io_timeout_secs.clamp(2, 60));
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
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break None,
        }
    };
    if let Some(w) = writer {
        let _ = w.join();
    }
    let stdout_bytes = out_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr_bytes = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
    let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();

    if timed_out {
        return Err(format!(
            "ssh {}@{} : délai d'exécution dépassé ({} s)",
            target.user, target.host, io_timeout_secs
        ));
    }
    let ok = status.is_some_and(|s| s.success());
    if !ok && stdout.trim().is_empty() {
        let hint = ssh_error_hint(&stderr);
        return Err(format!(
            "ssh {}@{} : {}{}",
            target.user,
            target.host,
            stderr.trim(),
            hint
        ));
    }
    Ok(stdout)
}

/// Health-check SSH : la machine est-elle joignable et l'authentification par
/// clé fonctionne-t-elle ? Vrai contrôle en une commande (pas de scan) —
/// à appeler AVANT toute découverte pour éviter un scan de 30 s sur une
/// machine injoignable, et pour distinguer "machine éteinte" de "clé absente".
pub fn ssh_health_target(target: &SshTarget<'_>, timeout_secs: u64) -> Result<(), String> {
    let out = ssh_exec_target(target, "echo __MCC_OK__", timeout_secs)?;
    if out.contains("__MCC_OK__") {
        Ok(())
    } else {
        Err(format!(
            "ssh {}@{} : connexion établie mais la commande distante n'a pas répondu",
            target.user, target.host
        ))
    }
}

pub fn ssh_health(host: &str, user: &str, timeout_secs: u64) -> Result<(), String> {
    ssh_health_target(&SshTarget::simple(host, user), timeout_secs)
}

/// Liste les ports en écoute d'une machine distante (netstat/ss exécutés sur place).
pub fn ssh_netstat_target(target: &SshTarget<'_>, timeout_secs: u64) -> Result<Vec<u16>, String> {
    let stdout = ssh_exec_target(
        target,
        "netstat -ano | findstr LISTENING || ss -tln || netstat -an -p tcp",
        timeout_secs,
    )?;
    Ok(parse_listening_ports(&stdout))
}

pub fn ssh_netstat(host: &str, user: &str, timeout_secs: u64) -> Result<Vec<u16>, String> {
    ssh_netstat_target(&SshTarget::simple(host, user), timeout_secs)
}

/// Ports TCP en écoute SUR CETTE machine (toutes interfaces), ports système
/// écartés — la source de la découverte locale : l'OS sait déjà ce qui écoute,
/// le scan au boot n'a plus à deviner une plage (un serveur sur 8787 restait
/// invisible avec scan_from/scan_to = 3000-3200).
pub fn local_listening_ports() -> Vec<u16> {
    let out = if cfg!(windows) {
        let mut c = Command::new(system_tool("netstat"));
        hidden(&mut c).args(["-ano"]).output()
    } else if cfg!(target_os = "macos") {
        // BSD netstat : ni `ss` ni `-tln` — `-an -p tcp` liste les sockets TCP
        // et le parseur filtre sur l'état LISTEN (format à séparateur '.').
        let mut c = Command::new(system_tool("netstat"));
        probe_hidden_cmd(&mut c);
        c.args(["-an", "-p", "tcp"]).output()
    } else {
        // ss (iproute2) d'abord, netstat -tln en repli (même format addr:port)
        let mut c = Command::new("ss");
        probe_hidden_cmd(&mut c);
        match c.args(["-tln"]).output() {
            Ok(o) if o.status.success() => Ok(o),
            _ => {
                let mut c2 = Command::new(system_tool("netstat"));
                probe_hidden_cmd(&mut c2);
                c2.args(["-tln"]).output()
            }
        }
    };
    match out {
        Ok(o) => parse_listening_ports(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => Vec::new(),
    }
}
