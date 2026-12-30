//! Canal JSON-RPC vers un serveur MCP stdio et cycle de vie du process enfant.

use super::*;

/// Canal JSON-RPC 2.0 vivant vers un serveur MCP stdio déjà initialisé.
/// Permet au pont hybride Streamable HTTP (`POST /mcp/s/<id>`) et au testeur
/// d'outils de l'UI de relayer des requêtes sans relancer le process.
pub struct StdioRpc {
    pub(super) stdin: Box<dyn Write + Send>,
    pub(super) rx: std::sync::mpsc::Receiver<String>,
    pub(super) next_id: u64,
}

/// Compare un champ JSON-RPC `id` (entier ou chaîne numérique) à l'identifiant attendu.
pub(super) fn rpc_id_matches(v: Option<&Value>, expected: u64) -> bool {
    match v {
        Some(Value::Number(n)) => n.as_u64() == Some(expected),
        Some(Value::String(s)) => s.parse::<u64>().ok() == Some(expected),
        _ => false,
    }
}

#[cfg(test)]
pub(super) struct LineChannelWriter {
    pub(super) tx: std::sync::mpsc::Sender<String>,
    pub(super) buf: Vec<u8>,
}

#[cfg(test)]
impl Write for LineChannelWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&line).to_string();
            if self.tx.send(text).is_err() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "mock stdio receiver closed",
                ));
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Construit un [`StdioHandle`] de test purement en mémoire (sans spawn externe)
/// dont le canal JSON-RPC répond via la closure `responder`.
#[cfg(test)]
pub(crate) fn test_stdio_handle_with_mock<F>(mut responder: F) -> StdioHandle
where
    F: FnMut(Value) -> Option<Value> + Send + 'static,
{
    let (tx_in, rx_in) = std::sync::mpsc::channel::<String>();
    let (tx_out, rx_out) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in rx_in {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if let Some(resp) = responder(req) {
                if tx_out.send(resp.to_string()).is_err() {
                    break;
                }
            }
        }
    });
    StdioHandle {
        pid: 0,
        started: None,
        exit: std::sync::Arc::new(std::sync::Mutex::new(None)),
        rpc: Some(std::sync::Arc::new(std::sync::Mutex::new(StdioRpc {
            stdin: Box::new(LineChannelWriter {
                tx: tx_in,
                buf: Vec::new(),
            }),
            rx: rx_out,
            next_id: 100,
        }))),
    }
}

/// Handle d'un serveur lancé (mode "start"). Le process est surveillé par un
/// watcher — un thread dédié au wait() bloquant, hors du cycle de supervision :
/// `exit` passe à Some(code) dès que le process est sorti, déterministe sur
/// tous les OS (pas de course WNOHANG, pas de sémantique ECHILD divergente
/// entre Windows, Linux et macOS — cf. Release #36, échec CI du lot 2).
pub struct StdioHandle {
    /// PID du process lancé (kill_tree, affichage).
    pub pid: u32,
    /// Date de création du process au moment du spawn (identité : un PID
    /// recyclé n'a jamais la même date). `None` si l'API n'a pas répondu.
    pub started: Option<u64>,
    /// Code de sortie ; None tant que le process est en cours. Récolté par le
    /// watcher (signal non exprimable → -1).
    pub exit: std::sync::Arc<std::sync::Mutex<Option<i32>>>,
    /// Canal JSON-RPC stdio persistant (pont hybride HTTP + `call_tool`).
    pub rpc: Option<std::sync::Arc<std::sync::Mutex<StdioRpc>>>,
}

/// Sous Windows, associe un sous-processus au Job Object partagé configuré avec
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` : si MCP Control meurt brutalement,
/// Windows termine automatiquement tous ses sous-processus sans laisser
/// d'orphelins. Best-effort (silencieux si un Job parent interdit l'imbrication).
#[cfg(windows)]
pub(super) fn assign_child_to_job(pid: u32) {
    use std::sync::OnceLock;
    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }
    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }
    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attrs: *const std::ffi::c_void, name: *const u16) -> isize;
        fn SetInformationJobObject(
            job: isize,
            class: u32,
            info: *const std::ffi::c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(handle: isize) -> i32;
    }
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_TERMINATE: u32 = 0x0001;

    static JOB: OnceLock<isize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h == 0 {
            return 0;
        }
        let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
        info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            h,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
            (&info as *const JobObjectExtendedLimitInformation).cast(),
            std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
        );
        if ok == 0 {
            CloseHandle(h);
            return 0;
        }
        h
    });
    if job == 0 || pid == 0 {
        return;
    }
    unsafe {
        let proc_h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
        if proc_h != 0 {
            let _ = AssignProcessToJobObject(job, proc_h);
            CloseHandle(proc_h);
        }
    }
}

/// Construit le handle et démarre le watcher qui récolte la sortie du process.
pub(super) fn handle_de_child(mut child: Child, rpc: Option<StdioRpc>) -> StdioHandle {
    let pid = child.id();
    #[cfg(windows)]
    assign_child_to_job(pid);
    let started = process_creation(pid);
    let exit = std::sync::Arc::new(std::sync::Mutex::new(None));
    let slot = std::sync::Arc::clone(&exit);
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|st| st.code()).unwrap_or(-1);
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(code);
        }
    });
    StdioHandle {
        pid,
        started,
        exit,
        rpc: rpc.map(|r| std::sync::Arc::new(std::sync::Mutex::new(r))),
    }
}

/// Capacités que la passerelle peut annoncer pour un serveur stdio : les outils, plus
/// les ressources et les prompts **s'il y répond**. Le serveur est interrogé sur place :
/// la sonde de démarrage ne garde pas ses capacités. Canal occupé par un autre appel →
/// outils seuls, sans attendre la fin de cet appel.
pub fn stdio_capabilities(rpc: &std::sync::Arc<std::sync::Mutex<StdioRpc>>) -> Value {
    let mut caps = json!({ "tools": { "listChanged": false } });
    for (name, method) in [("resources", "resources/list"), ("prompts", "prompts/list")] {
        if matches!(rpc.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
            break;
        }
        if call_stdio_rpc(rpc, method, json!({}), 2_000).is_ok() {
            caps[name] = json!({});
        }
    }
    caps
}

/// Exécute une requête JSON-RPC 2.0 synchrone sur un canal stdio vivant.
pub fn call_stdio_rpc(
    rpc: &std::sync::Arc<std::sync::Mutex<StdioRpc>>,
    method: &str,
    params: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    let t0 = Instant::now();
    let mut guard = rpc.lock().unwrap_or_else(|p| p.into_inner());
    let req_id = guard.next_id;
    guard.next_id = guard.next_id.saturating_add(1);
    let payload = json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": method,
        "params": params,
    });
    writeln!(guard.stdin, "{}", payload).map_err(|e| format!("écriture stdio : {e}"))?;
    guard
        .stdin
        .flush()
        .map_err(|e| format!("flush stdio : {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(format!("timeout stdio sur {method} ({timeout_ms} ms)"));
        }
        match guard.rx.recv_timeout(deadline - now) {
            Ok(line) => {
                let t = line.trim().trim_start_matches('\u{feff}');
                if !t.starts_with('{') {
                    continue;
                }
                let Ok(v) = serde_json::from_str::<Value>(t) else {
                    continue;
                };
                if v.get("method").is_some() || !rpc_id_matches(v.get("id"), req_id) {
                    continue;
                }
                if let Some(err) = v.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or("erreur JSON-RPC");
                    let code = err.get("code").and_then(|x| x.as_i64()).unwrap_or(-32000);
                    return Err(format!("erreur MCP ({code}) : {msg}"));
                }
                let res = v.get("result").cloned().unwrap_or(Value::Null);
                return Ok((res, t0.elapsed().as_millis() as u64));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!("timeout stdio sur {method} ({timeout_ms} ms)"));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("process stdio terminé (stdout fermé)".to_string());
            }
        }
    }
}

/// Appelle un outil MCP (`tools/call`) sur un canal stdio vivant.
pub fn call_stdio_tool(
    rpc: &std::sync::Arc<std::sync::Mutex<StdioRpc>>,
    tool: &str,
    arguments: Value,
    timeout_ms: u64,
) -> Result<(Value, u64), String> {
    call_stdio_rpc(
        rpc,
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
        timeout_ms,
    )
}

/// Interroge `tools/list` (avec pagination `nextCursor`) sur un canal stdio vivant.
pub fn list_stdio_tools(
    rpc: &std::sync::Arc<std::sync::Mutex<StdioRpc>>,
    timeout_ms: u64,
) -> Result<(Vec<ToolInfo>, u64), String> {
    let t0 = Instant::now();
    let mut tools = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let (res, _) = call_stdio_rpc(rpc, "tools/list", params, timeout_ms)?;
        if let Some(arr) = res.get("tools").and_then(|x| x.as_array()) {
            for t in arr {
                tools.push(parse_tool_info(t));
            }
        }
        cursor = res
            .get("nextCursor")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if cursor.is_none() {
            break;
        }
    }
    Ok((tools, t0.elapsed().as_millis() as u64))
}
