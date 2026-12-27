//! Identité, arbre, ports et lancement des process locaux.

use super::*;

// ---------- identité d'un process (lot S4, point 1) ----------

/// Date de création d'un process (ticks FILETIME Windows, 100 ns depuis 1601).
/// Sert d'identité : un PID recyclé par l'OS n'a pas la même date de création,
/// donc un arrêt ne peut plus viser un process différent de celui lancé.
/// `None` = process inexistant ou information indisponible (hors Windows).
#[cfg(windows)]
pub fn process_creation(pid: u32) -> Option<u64> {
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn GetProcessTimes(
            handle: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    // PROCESS_QUERY_LIMITED_INFORMATION : suffit pour GetProcessTimes, et
    // n'exige pas plus de droits que l'affichage de l'état du process.
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return None;
        }
        let mut creation = FileTime { low: 0, high: 0 };
        let mut exit = FileTime { low: 0, high: 0 };
        let mut kernel = FileTime { low: 0, high: 0 };
        let mut user = FileTime { low: 0, high: 0 };
        let ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        Some(((creation.high as u64) << 32) | creation.low as u64)
    }
}

#[cfg(not(windows))]
pub fn process_creation(_pid: u32) -> Option<u64> {
    None
}

/// Indique si le processus `pid` est encore vivant (non terminé et non zombie).
/// Retourne `false` pour `pid == 0`, pour un PID inexistant, ou (sous Windows)
/// lorsque le handle est encore tenu mais que `GetExitCodeProcess` ne vaut plus
/// `STILL_ACTIVE` (259).
#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn GetExitCodeProcess(handle: isize, exit_code: *mut u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: i32 = 5;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return std::io::Error::last_os_error().raw_os_error() == Some(ERROR_ACCESS_DENIED);
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE
    }
}

/// Hors Windows : sonde par `kill(pid, 0)` (borné à `i32::MAX` pour éviter tout
/// débordement négatif) et écarte les états zombie/mort (`Z`, `X`, `x`) dans
/// `/proc/{pid}/stat` lorsqu'il est disponible.
#[cfg(not(windows))]
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let rc = unsafe { kill(pid as i32, 0) };
    if rc == 0 {
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some((_, rest)) = stat.rsplit_once(')') {
                if let Some(state) = rest.trim_start().chars().next() {
                    if matches!(state, 'Z' | 'X' | 'x') {
                        return false;
                    }
                }
            }
        }
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

/// Nom d'image d'un PID (`tasklist` sous Windows, `ps` ailleurs) — pour NOMMER
/// le process qui tient un port dans un refus, jamais pour l'exécuter.
pub fn process_image_name(pid: u32) -> Option<String> {
    #[cfg(windows)]
    {
        let mut c = system_command("tasklist");
        let out = hidden(&mut c)
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let first = text.lines().next()?.trim();
        if !first.starts_with('"') {
            return None;
        }
        Some(first.split('"').nth(1)?.to_string())
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("ps");
        let out = c
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .output()
            .ok()?;
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

/// `true` si un process d'image `image` tourne (insensible à la casse) :
/// `tasklist` sous Windows, `pgrep -x` ailleurs. Lecture seule, sans fenêtre.
pub fn process_running(image: &str) -> bool {
    #[cfg(windows)]
    {
        let mut c = system_command("tasklist");
        let Ok(out) = hidden(&mut c)
            .args(["/FI", &format!("IMAGENAME eq {image}"), "/FO", "CSV", "/NH"])
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&out.stdout).lines().any(|l| {
            l.trim_start().starts_with('"') && l.to_lowercase().contains(&image.to_lowercase())
        })
    }
    #[cfg(not(windows))]
    {
        Command::new("pgrep")
            .args(["-x", image])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// Tue une liste de PID (taskkill /F sous Windows, kill -9 ailleurs).
pub fn kill_pids(pids: &[u32]) {
    for pid in pids {
        kill_tree(*pid);
    }
}

// ---------- SID utilisateur / propriétaire d'un fichier (points 2 et 4) ----------

/// SID du compte qui exécute l'application (`S-1-5-21-…`). Sert à écrire des
/// ACL indépendantes de la langue du système (`Administrateurs` /
/// `Administrators`).
#[cfg(windows)]
pub fn current_user_sid() -> Option<String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(
            token: isize,
            class: u32,
            info: *mut u8,
            len: u32,
            ret: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TOKEN_QUERY: u32 = 0x0008;
    // TOKEN_USER = 1 : SID_AND_ATTRIBUTES, le SID commence au premier champ.
    const TOKEN_USER_CLASS: u32 = 1;
    unsafe {
        let mut token: isize = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut len: u32 = 0;
        GetTokenInformation(token, TOKEN_USER_CLASS, std::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u8; len.max(64) as usize];
        let ok = GetTokenInformation(
            token,
            TOKEN_USER_CLASS,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let sid = std::ptr::read_unaligned(buf.as_ptr() as *const *mut u8);
        sid_to_string(sid)
    }
}

#[cfg(windows)]
pub(super) unsafe fn sid_to_string(sid: *mut u8) -> Option<String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn ConvertSidToStringSidW(sid: *mut u8, out: *mut *mut u16) -> i32;
        fn LocalFree(mem: isize) -> isize;
    }
    if sid.is_null() {
        return None;
    }
    let mut wide: *mut u16 = std::ptr::null_mut();
    if ConvertSidToStringSidW(sid, &mut wide) == 0 || wide.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *wide.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(wide, len));
    LocalFree(wide as isize);
    Some(s)
}

#[cfg(not(windows))]
pub fn current_user_sid() -> Option<String> {
    extern "C" {
        fn geteuid() -> u32;
    }
    Some(unsafe { geteuid() }.to_string())
}

/// SID du PROPRIÉTAIRE d'un fichier. `None` = illisible ou non pris en charge
/// (hors Windows) — l'appelant refuse alors par prudence.
#[cfg(windows)]
pub fn file_owner_sid(path: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "advapi32")]
    extern "system" {
        fn GetNamedSecurityInfoW(
            object: *const u16,
            object_type: u32,
            security_info: u32,
            owner: *mut *mut u8,
            group: *mut *mut u8,
            dacl: *mut *mut u8,
            sacl: *mut *mut u8,
            descriptor: *mut *mut u8,
        ) -> u32;
        fn LocalFree(mem: isize) -> isize;
    }
    const SE_FILE_OBJECT: u32 = 1;
    const OWNER_SECURITY_INFORMATION: u32 = 1;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut owner: *mut u8 = std::ptr::null_mut();
        let mut descriptor: *mut u8 = std::ptr::null_mut();
        let rc = GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if rc != 0 {
            return None;
        }
        let sid = sid_to_string(owner);
        if !descriptor.is_null() {
            LocalFree(descriptor as isize);
        }
        sid
    }
}

/// Hors Windows : uid numérique du propriétaire du fichier (comparé à
/// `geteuid()` via [`current_user_sid`]).
#[cfg(not(windows))]
pub fn file_owner_sid(path: &std::path::Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let owner = std::fs::metadata(path).ok()?.uid();
    Some(owner.to_string())
}

/// Sous Windows, le jeton du processus courant est-il élevé (ex. Administrateur
/// / runner CI) ? Un processus élevé crée par défaut ses fichiers avec le
/// propriétaire NTFS `BUILTIN\Administrators` (`S-1-5-32-544`).
#[cfg(windows)]
pub(super) fn current_token_is_elevated() -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(
            token: isize,
            class: u32,
            info: *mut u8,
            len: u32,
            ret: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    unsafe {
        let mut token: isize = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevated: u32 = 0;
        let mut ret: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elevated as *mut u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
            &mut ret,
        );
        CloseHandle(token);
        ok != 0 && elevated != 0
    }
}

/// Le fichier appartient-il au compte courant ? `None` = impossible à établir.
pub fn file_owned_by_current_user(path: &std::path::Path) -> Option<bool> {
    let (file, me) = (file_owner_sid(path)?, current_user_sid()?);
    #[cfg(windows)]
    {
        if file == me {
            return Some(true);
        }
        if file == "S-1-5-32-544" && current_token_is_elevated() {
            return Some(true);
        }
        Some(false)
    }
    #[cfg(not(windows))]
    {
        Some(file == me)
    }
}

/// Sous Windows, termine récursivement tous les descendants de `root_pid` puis
/// `root_pid` lui-même via l'API Win32 (`CreateToolhelp32Snapshot` +
/// `TerminateProcess`), sans dépendre de `taskkill.exe` (lent et bloqué dans
/// certains bacs à sable restreints). Repli `taskkill /F /T` uniquement si le
/// process survit encore.
#[cfg(windows)]
pub(super) fn kill_tree_windows(root_pid: u32) {
    if root_pid == 0 || root_pid == std::process::id() {
        return;
    }
    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn TerminateProcess(handle: isize, exit_code: u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: isize = -1;
    const PROCESS_TERMINATE: u32 = 0x0001;

    let mut children_of: std::collections::HashMap<u32, Vec<u32>> =
        std::collections::HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE && snap != 0 {
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    if entry.th32_process_id != 0 {
                        children_of
                            .entry(entry.th32_parent_process_id)
                            .or_default()
                            .push(entry.th32_process_id);
                    }
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    // Collecte BFS de l'arbre complet (avec garde anti-cycle) puis terminaison
    // des feuilles vers la racine.
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(root_pid);
    seen.insert(root_pid);
    while let Some(cur) = queue.pop_front() {
        order.push(cur);
        if let Some(kids) = children_of.get(&cur) {
            for &k in kids {
                if k != std::process::id() && seen.insert(k) {
                    queue.push_back(k);
                }
            }
        }
    }
    let self_pid = std::process::id();
    for &pid in order.iter().rev() {
        if pid == 0 || pid == self_pid {
            continue;
        }
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h != 0 {
                let _ = TerminateProcess(h, 1);
                CloseHandle(h);
            }
        }
    }
}

/// Tue l'arbre complet d'un PID (cmd.exe → node.exe). `Child::kill()` ne tue que
/// le lanceur .cmd : les serveurs détachés survivent et gardent leur console.
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        kill_tree_windows(pid);
    }
    #[cfg(not(windows))]
    {
        kill_pid_unix(pid);
    }
}

/// Tue le process qui ÉCOUTE réellement sur un port local (méthode du launcher
/// MCP MONITOR v7.3) : `child.kill()` ne tue que le lanceur, pas le serveur
/// détaché qu'il a spawné. netstat -ano → PIDs LISTENING → taskkill /F /PID.
/// PIDs écoutant EXACTEMENT sur `port` (parse par colonne : ":3141" ne matche plus
/// ":31410"), en excluant notre propre PID (on ne se suicide pas si l'id vise notre port).
pub fn pids_listening_on(netstat_text: &str, port: u16) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for line in netstat_text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 5 || !toks.contains(&"LISTENING") {
            continue;
        }
        let Some(addr) = toks.get(1) else { continue };
        if addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) != Some(port) {
            continue;
        }
        if let Some(pid) = toks.last().and_then(|t| t.parse::<u32>().ok()) {
            if pid != std::process::id() && !out.contains(&pid) {
                out.push(pid);
            }
        }
    }
    out
}

#[cfg(windows)]
pub fn kill_port(port: u16) {
    let mut c = Command::new(system_tool("netstat"));
    if let Ok(out) = hidden(&mut c).args(["-ano"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for pid in pids_listening_on(&text, port) {
            kill_tree_windows(pid);
        }
    }
}

/// PIDs qui écoutent sur `port` (notre propre PID exclu) + nom d'image.
pub fn port_listeners(port: u16) -> Vec<(u32, String)> {
    #[cfg(windows)]
    let pids = {
        let mut c = system_command("netstat");
        match hidden(&mut c).args(["-ano"]).output() {
            Ok(out) => pids_listening_on(&String::from_utf8_lossy(&out.stdout), port),
            Err(_) => Vec::new(),
        }
    };
    #[cfg(not(windows))]
    let pids = listening_pids_unix(port);
    pids.into_iter()
        .map(|pid| {
            let image = process_image_name(pid).unwrap_or_else(|| "process".to_string());
            (pid, image)
        })
        .collect()
}

#[cfg(not(windows))]
pub(super) fn listening_pids_unix(port: u16) -> Vec<u32> {
    let mut c = Command::new("ss");
    probe_hidden_cmd(&mut c);
    if let Ok(out) = c.args(["-tlnp"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let pids = pids_listening_on_ss(&text, port);
        if !pids.is_empty() {
            return pids;
        }
    }
    let mut out = Vec::new();
    let mut c = Command::new("lsof");
    probe_hidden_cmd(&mut c);
    if let Ok(o) = c
        .args(["-ti", &format!(":{}", port), "-sTCP:LISTEN"])
        .output()
    {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            if let Ok(pid) = line.trim().parse::<u32>() {
                if pid != std::process::id() && !out.contains(&pid) {
                    out.push(pid);
                }
            }
        }
    }
    out
}

/// Parse la sortie `ss -tlnp` : PIDs (notre propre PID exclu) des listeners sur
/// `port` EXACT (colonne d'adresse locale uniquement, MC-C08).
/// Format : `LISTEN 0 128 0.0.0.0:8080 0.0.0.0:* users:(("node",pid=1234,fd=20))`
pub fn pids_listening_on_ss(text: &str, port: u16) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if !toks.contains(&"LISTEN") {
            continue;
        }
        // Colonne d'adresse locale : index 3 (`LISTEN 0 128 <local> <peer>`),
        // ou index 4 si colonne Netid (`tcp LISTEN 0 128 <local> <peer>`).
        let local_idx = if toks.first().copied() == Some("LISTEN") {
            3
        } else {
            4
        };
        let on_port = toks
            .get(local_idx)
            .and_then(|t| t.rsplit_once(':'))
            .is_some_and(|(_, p)| p.parse::<u16>() == Ok(port));
        if !on_port {
            continue;
        }
        for tok in toks {
            for seg in tok.split(',') {
                if let Some(pid) = seg.strip_prefix("pid=") {
                    if let Ok(pid) = pid.trim_end_matches(')').parse::<u32>() {
                        if pid != std::process::id() && !out.contains(&pid) {
                            out.push(pid);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Unix : tue le process qui ÉCOUTE réellement sur un port (parité Windows).
///
/// 1) `ss -tlnp` (iproute2) — sans privilèges, seuls les process de
///    l'utilisateur sont visibles ;
/// 2) repli `lsof -ti :PORT -sTCP:LISTEN` (macOS).
#[cfg(not(windows))]
pub fn kill_port(port: u16) {
    let mut c = Command::new("ss");
    probe_hidden_cmd(&mut c);
    if let Ok(out) = c.args(["-tlnp"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let pids = pids_listening_on_ss(&text, port);
        if !pids.is_empty() {
            for pid in pids {
                kill_pid_unix(pid);
            }
            return;
        }
    }
    let mut c = Command::new("lsof");
    probe_hidden_cmd(&mut c);
    if let Ok(out) = c
        .args(["-ti", &format!(":{}", port), "-sTCP:LISTEN"])
        .output()
    {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Ok(pid) = line.trim().parse::<u32>() {
                    if pid != std::process::id() {
                        kill_pid_unix(pid);
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub(super) fn kill_pid_unix(pid: u32) {
    if pid == 0 || pid == std::process::id() || pid > i32::MAX as u32 {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    unsafe {
        // Tue le groupe de processus (-pid) s'il a été lancé avec process_group(0),
        // puis le PID directement par sécurité.
        let _ = kill(-(pid as i32), SIGKILL);
        let _ = kill(pid as i32, SIGKILL);
    }
}

/// Spawn un process serveur (HTTP/HTTPS lancé par MCP Control) sans handshake
/// JSON-RPC : le probe HTTP classique fera le handshake. stdout/stderr nullés
/// (pas de pipe = pas de risque de blocage buffer plein).
/// Message d'un échec de `spawn`, enrichi quand la cause est identifiable :
///
/// - Windows refuse le fichier pour « virus ou logiciel potentiellement indésirable »
///   (`os error 225` / `226`, `ERROR_VIRUS_INFECTED` / `ERROR_VIRUS_DELETED`) : l'antivirus a
///   bloqué ou mis en quarantaine le binaire — faux positif classique sur un exécutable non
///   signé (cf. swarm-control 0.4.0 classé `Trojan:Win32/Bearfoos.A!ml`) ;
/// - le chemin absolu du programme n'existe plus (supprimé entre-temps, souvent par l'antivirus).
///
/// Les autres erreurs sont rendues telles quelles (`spawn <program>: <erreur>`).
pub fn spawn_error_msg(program: &str, e: &std::io::Error) -> String {
    const ANTIVIRUS_HINT: &str = " — bloqué ou supprimé par l'antivirus Windows (Sécurité Windows → Protection contre les virus → Historique de protection) ; faux positif probable sur un binaire non signé";
    let base = format!("spawn {program}: {e}");
    if matches!(e.raw_os_error(), Some(225) | Some(226)) {
        return format!("{base}{ANTIVIRUS_HINT}");
    }
    let path = std::path::Path::new(program);
    if e.kind() == std::io::ErrorKind::NotFound && path.is_absolute() && !path.exists() {
        return format!("{base}{ANTIVIRUS_HINT}");
    }
    base
}

pub fn spawn_process(
    program: &str,
    args: &[String],
    workdir: Option<&str>,
    env: &[(String, String)],
) -> Result<StdioHandle, String> {
    let program = resolve_windows_cmd(program);
    let mut cmd = Command::new(&program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // env additionnel de la commande de lancement (import mcpServers, lot 3) :
    // les valeurs ne vivent que dans le process enfant — jamais journalisées.
    cmd.envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP : aucune console visible
        // (contrairement à DETACHED_PROCESS qui fait ignorer CREATE_NO_WINDOW par
        // Win32 et échoue dans un JobObject sans breakaway) tout en isolant Ctrl+C.
        cmd.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    if let Some(wd) = workdir {
        cmd.current_dir(wd);
    }
    let child = cmd.spawn().map_err(|e| spawn_error_msg(&program, &e))?;
    Ok(handle_de_child(child, None))
}
