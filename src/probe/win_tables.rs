//! Tables Windows lues directement (processus, ports TCP en écoute) : quelques
//! millisecondes, contre plus d'une seconde pour `tasklist` + `netstat`.

/// Un processus de l'instantané : PID, parent et nom d'image (`node.exe`).
pub(super) struct ProcessRow {
    pub pid: u32,
    pub parent: u32,
    pub image: String,
}

/// Tous les processus de la machine. Vide si l'instantané est refusé.
pub(super) fn process_snapshot() -> Vec<ProcessRow> {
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
        fn CloseHandle(handle: isize) -> i32;
    }
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: isize = -1;

    let mut rows = Vec::new();
    // SAFETY : la structure suit PROCESSENTRY32W, `dw_size` est renseigné comme
    // l'API l'exige, et le handle est fermé avant de sortir.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return rows;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            let len = entry
                .sz_exe_file
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.sz_exe_file.len());
            rows.push(ProcessRow {
                pid: entry.th32_process_id,
                parent: entry.th32_parent_process_id,
                image: String::from_utf16_lossy(&entry.sz_exe_file[..len]),
            });
            more = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    rows
}

/// `(port, PID)` des sockets TCP en écoute, IPv4 et IPv6.
pub(super) fn tcp_listeners() -> Vec<(u16, u32)> {
    const AF_INET: u32 = 2;
    const AF_INET6: u32 = 23;
    // MIB_TCPROW_OWNER_PID : 6 × u32, port local en 3e, PID en 6e.
    // MIB_TCP6ROW_OWNER_PID : 14 × u32, port local en 6e, PID en 14e.
    let mut out = listeners_of(AF_INET, 6, 2, 5);
    out.extend(listeners_of(AF_INET6, 14, 5, 13));
    out
}

fn listeners_of(family: u32, row_len: usize, port_at: usize, pid_at: usize) -> Vec<(u16, u32)> {
    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            table: *mut u32,
            size: *mut u32,
            order: i32,
            family: u32,
            class: u32,
            reserved: u32,
        ) -> u32;
    }
    const TCP_TABLE_OWNER_PID_LISTENER: u32 = 3;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    let mut buf: Vec<u32> = vec![0; 4096];
    // La table peut grossir entre deux appels : quelques essais suffisent.
    for _ in 0..5 {
        let mut size = (buf.len() * 4) as u32;
        // SAFETY : `size` annonce la taille exacte de `buf`, aligné sur 4 octets
        // comme les lignes ; l'API n'écrit jamais au-delà.
        let code = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr(),
                &mut size,
                0,
                family,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match code {
            0 => {
                let n = buf[0] as usize;
                return buf[1..]
                    .chunks_exact(row_len)
                    .take(n)
                    // port en ordre réseau dans les 16 bits bas
                    .map(|r| (u16::from_be(r[port_at] as u16), r[pid_at]))
                    .collect();
            }
            ERROR_INSUFFICIENT_BUFFER => buf = vec![0; size as usize / 4 + 1024],
            _ => break,
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrouve_ses_propres_ecoutes_et_son_image() {
        let v4 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port4 = v4.local_addr().unwrap().port();
        let me = std::process::id();
        let table = tcp_listeners();
        assert!(table.contains(&(port4, me)), "écoute IPv4 introuvable");
        // IPv6 peut être désactivé sur la machine : on ne teste que s'il existe.
        if let Ok(v6) = std::net::TcpListener::bind("[::1]:0") {
            let port6 = v6.local_addr().unwrap().port();
            assert!(
                tcp_listeners().contains(&(port6, me)),
                "écoute IPv6 introuvable"
            );
        }
        drop(v4);
        assert!(!tcp_listeners().contains(&(port4, me)), "écoute fermée");

        let exe = std::env::current_exe().unwrap();
        let nom = exe.file_name().unwrap().to_string_lossy().to_string();
        let row = process_snapshot().into_iter().find(|p| p.pid == me);
        assert!(row.is_some_and(|p| p.image.eq_ignore_ascii_case(&nom) && p.parent != 0));
    }
}
