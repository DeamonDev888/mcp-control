use super::*;
use std::thread;

/// `spawn_error_msg` explique un blocage antivirus (os error 225/226) et un chemin absolu
/// disparu, mais laisse intacte l'erreur d'une simple commande absente du PATH.
#[test]
fn spawn_error_msg_explique_blocage_antivirus_et_fichier_disparu() {
    let bloque = super::spawn_error_msg(
        "C:\\x\\swarm-control.exe",
        &std::io::Error::from_raw_os_error(225),
    );
    assert!(bloque.starts_with("spawn C:\\x\\swarm-control.exe: "));
    assert!(bloque.contains("antivirus"));
    assert!(
        super::spawn_error_msg("a.exe", &std::io::Error::from_raw_os_error(226))
            .contains("antivirus")
    );
    let absent = std::env::temp_dir()
        .join("definitivement-absent")
        .join("x.exe");
    let disparu = super::spawn_error_msg(
        &absent.to_string_lossy(),
        &std::io::Error::from_raw_os_error(2),
    );
    assert!(disparu.contains("antivirus"));
    let ordinaire = super::spawn_error_msg("npx", &std::io::Error::from_raw_os_error(2));
    assert!(ordinaire.starts_with("spawn npx: "));
    assert!(!ordinaire.contains("antivirus"));
}

/// Un serveur stdio qui meurt au démarrage (ex. server-gdrive sans
/// identifiants) doit remonter son stderr et son code de sortie, vite,
/// au lieu d'un faux « timeout … 45000 ms ».
#[cfg(windows)]
#[test]
fn probe_stdio_mort_au_demarrage_remonte_stderr_et_code() {
    let args: Vec<String> = [
            "/c",
            "echo npm warn bruit 1>&2 & echo Credentials not found. Please run with 'auth' argument first. 1>&2 & exit 3",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let t0 = Instant::now();
    let err = probe_stdio("cmd", &args, None, 20_000, false, &[])
        .err()
        .expect("doit échouer");
    assert!(
        t0.elapsed() < Duration::from_secs(10),
        "pas d'attente du timeout"
    );
    assert!(err.contains("s'est arrêté (code 3)"), "{err}");
    assert!(err.contains("Credentials not found"), "{err}");
    assert!(!err.contains("npm warn"), "{err}");
    assert!(!err.contains("timeout"), "{err}");
}

#[test]
fn stderr_summary_garde_les_deux_dernieres_lignes_utiles() {
    let t: std::collections::VecDeque<String> = ["a", "npm warn x", "b", "c", "npm notice y"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(stderr_summary(&t), "b | c");
    let crash: std::collections::VecDeque<String> = [
        "Error: Cannot find package 'playwright-core'",
        "    at legacyMainResolve (node:internal)",
        "}",
        "Node.js v26.12.1",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        stderr_summary(&crash),
        "Error: Cannot find package 'playwright-core'"
    );
}

/// Lit la requête HTTP COMPLÈTE (en-têtes + corps annoncé par
/// `Content-Length`) au lieu d'un `read` unique. Sous charge, un seul
/// `read` peut ne rendre que les en-têtes : la fixture qui décide sur
/// `req.contains("method")` répond alors à côté, et fermer une socket
/// avec un corps non lu envoie un RST au client (sonde en erreur). C'est
/// la cause des flakes entre tests `probe_http_*` parallèles (audit 01
/// constat 7, lot F point 6) — PAS une collision de ports.
fn lire_requete(s: &mut std::net::TcpStream) -> String {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(p) = find_sub(&buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
            let mut cl = 0usize;
            for line in head.lines().skip(1) {
                if let Some(v) = line.trim().strip_prefix("content-length:") {
                    cl = v.trim().parse().unwrap_or(0);
                    break;
                }
            }
            if buf.len() >= p + 4 + cl {
                break;
            }
        }
        if buf.len() > MAX_PROBE_READ * 2 {
            break;
        }
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).to_string()
}

/// RÉGRESSION faux positifs : un port HTTP qui répond du JSON-RPC SANS
/// serverInfo (`{"result":{}}`) ne doit JAMAIS être découvert comme
/// serveur MCP — ni par `initialize`, ni par le repli `server/discover`
/// (stateless 2026-07-28). Avant la validation stricte, ce port était
/// accepté et le scan réseau inventait un serveur « port-XXXX ».
#[test]
fn port_non_mcp_avec_result_vide_est_rejete() {
    // RÉGRESSION faux positifs : un port HTTP qui répond du JSON-RPC SANS
    // serverInfo ne doit JAMAIS être découvert comme serveur MCP — ni par
    // initialize, ni par le repli server/discover (stateless 2026-07-28).
    // Avant la validation stricte, ce port était accepté et le scan réseau
    // inventait un serveur « port-XXXX ».
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { continue };
            let req = lire_requete(&mut s);
            // ne répondre qu'aux vraies requêtes JSON-RPC : sinon cette
            // fixture empoisonne les sondes /health, /sse et WS des autres
            // tests parallèles (tests flaky).
            if !req.contains("\"method\"") {
                continue;
            }
            use std::io::Write;
            let body = r#"{"jsonrpc":"2.0","id":1,"result":{}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
            let _ = s.flush();
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    // aucune des trois routes ne doit produire un serveur MCP
    assert!(
        probe_mcp_any_path(port, 2500).is_none(),
        "un port non-MCP ne doit jamais être découvert (faux positif)"
    );
    // et la sonde directe doit échouer aussi
    let p = probe_http(port, "/mcp", 2500);
    assert!(!p.mcp_up, "probe_http doit refuser un result vide");
}

#[test]
fn find_sub_trouve_et_pas_trouve() {
    assert_eq!(find_sub(b"hello\r\n\r\nworld", b"\r\n\r\n"), Some(5));
    assert_eq!(find_sub(b"abc", b"xyz"), None);
    assert_eq!(find_sub(b"ab", b"abcdef"), None);
    assert_eq!(find_sub(b"", b"a"), None);
}

#[test]
fn dechunk_simple_et_multiple() {
    let data = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
    assert_eq!(dechunk(data), b"hello world".to_vec());
}

#[test]
fn dechunk_avec_extension_et_tronque() {
    let data = b"4;foo=bar\r\nabcd\r\n0\r\n\r\n";
    assert_eq!(dechunk(data), b"abcd".to_vec());
    // chunk complet puis chunk tronqué : les données complètes survivent
    let tronque = b"5\r\nhello\r\nff\r\ncourt";
    assert_eq!(dechunk(tronque), b"hello".to_vec());
    // premier chunk déjà tronqué : rien de récupérable
    assert_eq!(dechunk(b"ff\r\ncourt"), Vec::<u8>::new());
}

#[test]
fn dechunk_responses_hostiles_ne_paniquent_pas() {
    // Régression audit 2026-10-25 : deux panics dans dechunk() —
    //  (1) slice `&data[i..]` hors bornes quand i dépasse len ;
    //  (2) `start + size` en overflow usize sur une taille hexa absurde.
    // Un chunked tronqué suffisait à TUER le thread du poller en silence.
    // Aucune de ces entrées ne doit paniquer.
    let hostiles: Vec<&[u8]> = vec![
        b"5\r\nhello",           // chunk tronqué (pas de CRLF final)
        b"5\r\nhello\r\n",       // chunk complet, CRLF final absent
        b"3\r\nab",              // taille > contenu
        b"ffffffffffffffff\r\n", // taille hexa absurde → overflow
        b"ffffffff\r\nx\r\n",    // absurdité suivie d'un chunk
        b"0\r\n\r\n",            // fin normale
        b"\r\n",                 // ligne vide
        b"zz\r\nabc",            // taille non hexa
    ];
    for h in hostiles {
        let out = dechunk(h);
        // on vérifie surtout l'absence de panic (le test échoue si ça panic)
        assert!(
            out.len() <= h.len(),
            "dechunk ne doit jamais produire plus que l'entrée"
        );
    }
    // un chunked valide reste correctement décodé
    assert_eq!(
        dechunk(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"),
        b"hello world".to_vec()
    );
}

#[test]
fn extract_json_depuis_sse() {
    let body = b": keepalive\n\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"ok\":true}}\n\n";
    let v = extract_json(body).expect("SSE doit etre parse");
    assert_eq!(v["result"]["ok"], serde_json::json!(true));
}

#[test]
fn ws_upgrade_detecte_101_et_rejette_le_reste() {
    // 1) serveur qui accepte l'upgrade WebSocket → 101 → true
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { return };
            let req = lire_requete(&mut s);
            let resp = if req.contains("Upgrade: websocket") {
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n"
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
            };
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        ws_upgrade_host("127.0.0.1", port, "/mcp", 1500),
        "un serveur qui répond 101 doit être détecté comme WS"
    );

    // 2) serveur HTTP ordinaire → 200 → false (pas de faux badge WS)
    let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = l2.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l2.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    assert!(
        !ws_upgrade_host("127.0.0.1", port2, "/mcp", 1500),
        "un serveur HTTP qui ne fait pas d'upgrade ne doit pas être marqué WS"
    );

    // 3) port fermé → false, jamais de panic. Le port rendu par bind(:0)
    //    puis RELÂCHÉ peut être repris par un test parallèle entre le drop
    //    et la sonde (collision de ports éphémères) : on retire un port
    //    tant que celui qu'on vient de relâcher répond encore.
    let mut ferme_verifie = false;
    for _ in 0..8 {
        let l3 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port3 = l3.local_addr().unwrap().port();
        drop(l3);
        let repris = std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port3)),
            std::time::Duration::from_millis(200),
        )
        .is_ok();
        if repris {
            continue;
        }
        assert!(!ws_upgrade_host("127.0.0.1", port3, "/mcp", 600));
        ferme_verifie = true;
        break;
    }
    assert!(
        ferme_verifie,
        "aucun port resté fermé après 8 tirages (machine anormalement chargée)"
    );
}

#[test]
fn sse_get_detecte_un_flux_event_stream_et_rejette_l_encodage_sse_du_streamable() {
    // 1. endpoint SSE legacy : 200 + "event:" dans le flux → true
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = l.accept() {
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: endpoint\ndata: /messages?sessionId=abc\n\n";
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        sse_get(port, "/sse", 2000),
        "un endpoint SSE legacy doit etre detecte"
    );

    // 2. FastMCP httpStream : Content-Type text/event-stream MAIS corps JSON
    //    (réponses encodées, aucun "event:") → false. C'est la confusion
    //    exacte qui faisait badge tous les serveurs FastMCP en "SSE".
    let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = l2.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = l2.accept() {
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let body = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}";
            let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                    body.len(),
                    body
                );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        !sse_get(port2, "/sse", 2000),
        "du JSON encodé SSE (streamable httpStream) ne doit PAS passer pour un endpoint SSE"
    );
}

#[test]
fn extract_json_depuis_json_brut_et_texte_avant() {
    let v = extract_json(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}").unwrap();
    assert!(v.get("result").is_some());
    let v2 = extract_json(
        b"HTTP/1.1 200 OK\r\n\r\n{\"jsonrpc\":\"2.0\",\"id\":3,\"error\":{\"code\":-1}}",
    )
    .unwrap();
    assert!(v2.get("error").is_some());
}

#[test]
fn extract_json_rejete_du_bruit() {
    assert!(extract_json(b"Use /health").is_none());
    assert!(extract_json(b"").is_none());
    assert!(extract_json(b"{invalide").is_none());
}

fn spawn_fake_http(responses: Vec<String>) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let mut pending = responses.into_iter();
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(s) => s,
                Err(_) => return,
            };
            let req = lire_requete(&mut stream);
            // sonde de port (TCP nu, pas de JSON-RPC) : on ferme sans consommer de réponse
            if !req.contains("\"method\"") {
                continue;
            }
            let payload = match pending.next() {
                Some(r) => r,
                None => return,
            };
            let body = payload.into_bytes();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(format!("{:x}\r\n", body.len()).as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.write_all(b"\r\n0\r\n\r\n");
            let _ = stream.flush();
        }
    });
    port
}

#[test]
fn detect_framework_exige_les_deux_signatures() {
    // litemcp : protocol 2026-07-28 non négocié + /health « ok »
    assert_eq!(
        detect_framework(Some("2026-07-28"), true, false, false),
        Some("litemcp"),
        "les deux signatures = litemcp"
    );
    // un seul signal litemcp ne suffit pas (specs à jour ailleurs, /health génériques)
    assert_eq!(
        detect_framework(Some("2026-07-28"), false, false, false),
        None
    );
    // 2026-07-28 sans /health MAIS signature SSE+/sse complète → fastmcp
    assert_eq!(
        detect_framework(Some("2026-07-28"), false, true, true),
        Some("fastmcp-py")
    );
    assert_eq!(
        detect_framework(Some("2024-11-05"), true, false, false),
        None
    );
    assert_eq!(detect_framework(None, true, false, false), None);
    // fastmcp : réponses SSE + endpoint /sse legacy co-servi
    assert_eq!(
        detect_framework(Some("2024-11-05"), false, true, true),
        Some("fastmcp-py"),
        "SSE + /sse legacy = fastmcp"
    );
    // un seul des deux signaux fastmcp ne suffit pas
    assert_eq!(
        detect_framework(Some("2024-11-05"), false, true, false),
        None
    );
    assert_eq!(
        detect_framework(Some("2024-11-05"), false, false, true),
        None
    );
    // précédence : les deux fingerprints à la fois → litemcp (le plus spécifique)
    assert_eq!(
        detect_framework(Some("2026-07-28"), true, true, true),
        Some("litemcp")
    );
}

#[test]
fn probe_mcp_any_path_trouve_racine_et_rejete_non_mcp() {
    // serveur MCP monté à la RACINE (ne répond QUE sur "POST / ")
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { return };
            let req = lire_requete(&mut s);
            if !req.starts_with("POST / ") {
                let _ = s.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let body = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2024-11-05\",\"serverInfo\":{\"name\":\"racine\",\"version\":\"1.0\"}}}";
            let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    let found = probe_mcp_any_path(port, 4000);
    assert!(
        found.is_some(),
        "un serveur monté à la racine doit être découvert"
    );
    let (path, p) = found.unwrap();
    assert_eq!(path, "/");
    assert_eq!(p.name.as_deref(), Some("racine"));

    // non-MCP (404 sur tous les chemins) → None
    let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = l2.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l2.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 16384];
            let _ = s.read(&mut buf);
            let _ = s.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    assert!(probe_mcp_any_path(port2, 2000).is_none());
}

#[test]
fn parse_listening_ports_windows_linux_et_exclusions() {
    // Windows netstat
    let win = "\
  TCP    0.0.0.0:8080          0.0.0.0:0              LISTENING   1234\r\n\
  TCP    127.0.0.1:5091        0.0.0.0:0              LISTENING   5678\r\n\
  TCP    0.0.0.0:135           0.0.0.0:0              LISTENING   999\r\n\
  TCP    0.0.0.0:445           0.0.0.0:0              LISTENING   999\r\n\
  UDP    0.0.0.0:5353          *:*                                999\r\n";
    let mut p = parse_listening_ports(win);
    p.sort();
    assert_eq!(
        p,
        vec![5091, 8080],
        "ports MCP gardés, système (135/445/5353) écartés"
    );

    // Linux ss -tln
    let linux = "State  Recv-Q Send-Q Local Address:Port  Peer Address:Port\n\
LISTEN  0      128        0.0.0.0:3099       0.0.0.0:*\n\
LISTEN  0      128           [::]:22            [::]:*\n\
LISTEN  0      128              *:3141             *:*";
    let mut p2 = parse_listening_ports(linux);
    p2.sort();
    assert_eq!(
        p2,
        vec![3099, 3141],
        "port 22 système écarté, ports MCP gardés"
    );
}

#[test]
fn parse_listening_ports_bsd_macos() {
    // macOS/BSD `netstat -an -p tcp` : séparateur '.', IPv6 "::1.port",
    // zone "%lo0" possible avant le point ; ports système (22, 135) écartés
    let bsd = "\
Active Internet connections (including servers)\n\
Proto Recv-Q Send-Q  Local Address          Foreign Address        (state)\n\
tcp4       0      0  127.0.0.1.3166         *.*                    LISTEN\n\
tcp6       0      0  ::1.3167               *.*                    LISTEN\n\
tcp4       0      0  *.3168                 *.*                    LISTEN\n\
tcp6       0      0  fe80::1%lo0.3169       *.*                    LISTEN\n\
tcp4       0      0  127.0.0.1.22           *.*                    LISTEN\n\
tcp4       0      0  127.0.0.1.135          *.*                    LISTEN\n";
    let mut p = parse_listening_ports(bsd);
    p.sort();
    assert_eq!(
        p,
        vec![3166, 3167, 3168, 3169],
        "format BSD : ports MCP gardés, système écartés"
    );
}

#[test]
fn discover_stateless_remis_au_format_initialize() {
    let v = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "supportedVersions": ["2026-07-28"],
        "capabilities": {"tools": {}},
        "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "swarm-trade7", "version": "0.6.0"}}
    }});
    let init = discover_as_initialize(&v).expect("serverInfo sous _meta");
    assert!(crate::validate::is_mcp(&init));
    assert_eq!(init["result"]["serverInfo"]["name"], "swarm-trade7");
    assert_eq!(init["result"]["protocolVersion"], crate::LITEMCP_PROTOCOL);
    // pas de preuve MCP : refus (faux positif `{"result":{}}`)
    assert!(discover_as_initialize(&json!({"result": {}})).is_none());
    assert!(discover_as_initialize(&json!({"error": {"code": -32020}})).is_none());
    let vide = json!({"result": {"_meta": {"io.modelcontextprotocol/serverInfo": {"name": " "}}}});
    assert!(discover_as_initialize(&vide).is_none());
}

#[test]
fn health_ssh_et_signature_litemcp() {
    assert!(health_ok_body(
        "ok
"
    ));
    assert!(!health_ok_body(""));
    let fw = crate::frameworks::detect(
        Some("swarm-trade7"),
        Some(crate::LITEMCP_PROTOCOL),
        health_ok_body("ok"),
        false,
        false,
        None,
    )
    .expect("signature LiteMCP");
    assert_eq!(fw.id, "litemcp");
    assert_eq!(fw.lang, "rust");
}

#[test]
fn sonde_stateless_ssh_envoie_mcp_method_et_meta() {
    let c = mcp_remote_stateless_curl("${p}", "/mcp", "server/discover", 1, 4, false, &[]);
    assert!(c.contains("MCP-Protocol-Version: 2026-07-28"));
    assert!(c.contains("Mcp-Method: server/discover"));
    assert!(c.contains("io.modelcontextprotocol/clientInfo"));
    assert!(c.contains("http://127.0.0.1:${p}/mcp"));
}

#[test]
fn sortie_par_lot_decoupee_par_port_et_chemin() {
    let paths = vec!["/mcp".to_string(), "/rpc".to_string()];
    let out = format!(
        "{m}23085__0__
{{\"id\":1,\"error\":{{\"code\":-32020}}}}
{m}23086__1__

{m}23087__0__
{{\"id\":1,\"result\":{{}}}}
",
        m = MCC_PORT_MARKER
    );
    let parsed = parse_batch_output(&out, &paths);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].0, 23085);
    assert_eq!(parsed[0].1, "/mcp");
    assert_eq!(parsed[1].0, 23087);
}

#[test]
fn ssh_safe_rejete_les_injections() {
    assert_eq!(ssh_safe("192.168.1.42").as_deref(), Some("192.168.1.42"));
    assert_eq!(ssh_safe("mon-pc.local").as_deref(), Some("mon-pc.local"));
    assert_eq!(ssh_safe("Deamon_1").as_deref(), Some("Deamon_1"));
    assert_eq!(ssh_safe("::1").as_deref(), Some("::1"));
    // injection classique : tout caractère hors liste est rejeté
    assert_eq!(ssh_safe("x; rm -rf /"), None);
    assert_eq!(ssh_safe("a$(reboot)"), None);
    assert_eq!(ssh_safe("a b"), None);
    assert_eq!(ssh_safe(""), None);
    assert_eq!(ssh_safe("a\"b"), None);
}

#[test]
fn health_ok_detecte_la_sonde_litemcp_et_rejete_le_reste() {
    // 1. sonde litemcp : 200 + corps « ok » → true
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = l.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(health_ok_host("127.0.0.1", port, 2000));

    // 2. /health qui répond autre chose → false
    let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = l2.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = l2.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"status\":\"up\"}";
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        !health_ok_host("127.0.0.1", port2, 2000),
        "un /health JSON sans « ok » ne doit pas passer"
    );
}

#[test]
fn probe_http_fingerprint_litemcp() {
    // Faux serveur litemcp : initialize répondu en 2026-07-28 (sans négocier),
    // tools/list, et GET /health → 200 « ok ». Le probe doit poser
    // framework = "litemcp" et inférer le langage rust.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let init = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2026-07-28\",\"serverInfo\":{\"name\":\"hello\",\"version\":\"0.1.0\"}}}";
        let tools = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"hello\",\"description\":\"Dit bonjour\"}]}}";
        let mut pending: Vec<&str> = vec![init, tools];
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(s) => s,
                Err(_) => return,
            };
            let req = lire_requete(&mut stream);
            if req.starts_with("GET /health") {
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                let _ = stream.write_all(resp.as_bytes());
                continue;
            }
            let Some(payload) = pending.first().copied() else {
                return;
            };
            if req.contains("\"method\"") {
                pending.remove(0);
            }
            let body = payload.as_bytes();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ";
            let _ = stream.write_all(
                format!("{}{}\r\nConnection: close\r\n\r\n", head, body.len()).as_bytes(),
            );
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
    });
    let p = probe_http(port, "/mcp", 5000);
    assert!(p.mcp_up, "doit etre UP, erreur: {:?}", p.error);
    assert_eq!(
        p.framework.as_deref(),
        Some("litemcp"),
        "2026-07-28 non négocié + /health ok = litemcp"
    );
    assert_eq!(p.lang.as_deref(), Some("rust"), "litemcp = lib Rust");
    assert_eq!(p.protocol.as_deref(), Some("2026-07-28"));
}

#[test]
fn probe_http_sans_sonde_health_pas_de_fingerprint() {
    // protocol 2026-07-28 mais /health sans réponse (le faux serveur ignore
    // les GET sans "method") : un seul signal → PAS de fingerprint.
    let port = spawn_fake_http(vec![
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2026-07-28\",\"serverInfo\":{\"name\":\"x\",\"version\":\"1\"}}}"
                .to_string(),
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}".to_string(),
        ]);
    let p = probe_http(port, "/mcp", 5000);
    assert!(p.mcp_up);
    assert_eq!(
        p.framework, None,
        "sans /health « ok », pas de badge litemcp (un seul signal)"
    );
}

#[test]
fn probe_http_initialise_et_liste_les_tools() {
    let init = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2024-11-05\",\"serverInfo\":{\"name\":\"test-mcp\",\"version\":\"9.9.9\"}}}";
    let tools = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"tool_a\",\"description\":\"premiere\"},{\"name\":\"tool_b\",\"description\":\"deuxieme\"}]}}";
    let port = spawn_fake_http(vec![init.to_string(), tools.to_string()]);
    let p = probe_http(port, "/mcp", 5000);
    assert!(p.mcp_up, "doit etre UP, erreur: {:?}", p.error);
    assert_eq!(p.name.as_deref(), Some("test-mcp"));
    assert_eq!(p.version.as_deref(), Some("9.9.9"));
    assert_eq!(p.protocol.as_deref(), Some("2024-11-05"));
    assert_eq!(p.tools.len(), 2);
    assert_eq!(p.tools[0].name, "tool_a");
    assert_eq!(
        p.host.as_deref(),
        Some("127.0.0.1"),
        "fallback ::1 -> 127.0.0.1"
    );
    assert!(p.latency_ms < 5000);
}

#[test]
fn probe_http_rejete_un_port_non_mcp() {
    let port = spawn_fake_http(vec!["Use /health".to_string(), "Use /health".to_string()]);
    let p = probe_http(port, "/mcp", 3000);
    assert!(!p.mcp_up, "un serveur non-MCP ne doit pas etre UP");
    assert!(p.error.is_some());
}

#[test]
fn probe_peer_accepte_le_format_api_state() {
    // contrat (deux phases, audit 2026-10-24) : /api/hello donne un nonce,
    // puis /api/state (avec ou sans preuve selon le code disponible) répond
    // "servers" + "stats". Le nonce doit être UNIQUEMENT utilisé, jamais un secret.
    let corps = r#"{"servers":[{"id":"seed-overmind","label":"Overmind","transport":"http","transport_info":{"host":null,"port":3099,"path":"/mcp"},"enabled":true,"state":"UP","server_name":"OverMind-MCP","version":"3.10.5","tools_count":16}],"log":[],"stats":{"up":4,"total":7,"tools":59},"settings":{"refresh_secs":15}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let corps = corps.to_string();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let req = lire_requete(&mut s);
            let resp = if req.starts_with("GET /api/hello") {
                let body = r#"{"app":"mcp-control","version":"0.7.1","nonce":"aabbccdd00112233aabbccdd00112233aabbccdd00112233aabbccdd00112233"}"#;
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body)
            } else if req.starts_with("POST /api/state") {
                // aucun code en clair ne doit transiter : seulement nonce + preuve
                assert!(
                    !req.contains("X-MCC-Access:"),
                    "le code d'accès ne doit JAMAIS être envoyé au pair"
                );
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", corps.len(), corps)
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string()
            };
            let _ = s.write_all(resp.as_bytes());
        }
    });
    let pr = probe_peer("127.0.0.1", port, None);
    assert!(
        pr.alive,
        "un moteur MCP Control doit être détecté comme pair"
    );
    let servers = pr.servers.expect("servers doit être présent");
    assert_eq!(servers["stats"]["total"], serde_json::json!(7));
    assert_eq!(
        servers["servers"][0]["server_name"],
        serde_json::json!("OverMind-MCP")
    );
}

#[test]
fn probe_peer_rejete_un_serveur_qui_ne_est_pas_un_moteur_control() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let _ = lire_requete(&mut s);
            let body = b"Use /health";
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), String::from_utf8_lossy(body));
            let _ = s.write_all(resp.as_bytes());
        }
    });
    let pr = probe_peer("127.0.0.1", port, None);
    assert!(!pr.alive, "un service étranger ne doit pas être un pair");
    assert!(pr.servers.is_none());
}

#[test]
fn probe_http_port_ferme_est_down() {
    // Un port rendu par bind(:0) puis RELÂCHÉ peut être repris par un autre
    // test parallèle entre le drop et la sonde (collision de ports
    // éphémères, audit 01 constat 7) : on ne conclut que sur un port resté
    // fermé, en retirant un port si celui-ci a été repris.
    for _ in 0..8 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let p = probe_http(port, "/mcp", 800);
        if p.port_open {
            continue; // port repris par un test parallèle : on retire
        }
        assert!(!p.mcp_up, "un port fermé ne doit jamais être UP");
        return;
    }
    panic!("aucun port resté fermé après 8 tirages (machine anormalement chargée)");
}

#[test]
fn probe_http_reponse_courte_sans_separateur_ne_panique_pas() {
    // Régression audit 2026-10-25 : une réponse de 1-3 octets sans CRLFCRLF
    // faisait panicer sur `data[sep + 4..]` → le thread du POLLER mourait
    // en silence et la supervision des serveurs s'arrêtait définitivement.
    // Le probe doit renvoyer une erreur, jamais paniquer.
    for reponse in [
        b"X".to_vec(),
        b"OK".to_vec(),
        b"abc".to_vec(),
        b"\r\n".to_vec(),
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let value = reponse.clone();
        thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut s, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf);
                let _ = s.write_all(&value);
                let _ = s.flush();
            }
        });
        let p = probe_http(port, "/mcp", 2000);
        assert!(!p.mcp_up, "une réponse non-HTTP ne doit pas être UP");
        assert!(
            p.error.is_some(),
            "le probe doit signaler une erreur, pas paniquer (réponse {:?})",
            String::from_utf8_lossy(&reponse)
        );
    }
}

#[test]
fn pids_listening_on_ss_parse_par_colonne_exacte() {
    // Régression audit : kill_port était un no-op sur unix — parse ss -tlnp
    // par port exact, propre PID exclu .
    let own = std::process::id().to_string();
    let ss = format!(
            "State  Recv-Q Send-Q Local Address:Port Peer Address:Port Process\n\
             LISTEN 0      128          0.0.0.0:3141       0.0.0.0:*    users:((\"node\",pid=1111,fd=20))\n\
             LISTEN 0      128        [::]:3141            [::]:*       users:((\"python3\",pid=2222,fd=19))\n\
             LISTEN 0      128          0.0.0.0:31410      0.0.0.0:*    users:((\"node\",pid=3333,fd=18))\n\
             LISTEN 0      128        127.0.0.1:5090       0.0.0.0:*    users:((\"mcp-control\",pid={},fd=12))\n",
            own
        );
    let mut pids = pids_listening_on_ss(&ss, 3141);
    pids.sort();
    assert_eq!(
        pids,
        vec![1111, 2222],
        ":31410 ne doit pas matcher, notre propre PID exclu"
    );
    assert_eq!(pids_listening_on_ss(&ss, 31410), vec![3333]);
    assert!(
        pids_listening_on_ss(&ss, 5090).is_empty(),
        "notre propre PID est exclu (pas de suicide)"
    );
}

#[test]
fn control_ui_at_detecte_le_moteur_et_rejete_les_etrangers() {
    // un moteur MCP Control (hello avec app=mcp-control) → Some(url)
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let req = String::from_utf8_lossy(&buf).to_string();
            let body = if req.starts_with("GET /api/hello") {
                r#"{"app":"mcp-control","version":"0.7.2","nonce":"aa"}"#.to_string()
            } else {
                String::new()
            };
            let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        control_ui_at(port).is_some(),
        "un moteur MCP Control doit être détecté (reconnexion au lieu d'un second)"
    );

    // un occupant étranger (autre logiciel HTTP) → None
    let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = l2.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l2.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = "<html>une autre application</html>";
            let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    assert!(
        control_ui_at(port2).is_none(),
        "un service étranger ne doit pas être pris pour un moteur"
    );

    // rien n'écoute → None (rapide, sans panic)
    let l3 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port3 = l3.local_addr().unwrap().port();
    drop(l3);
    assert!(control_ui_at(port3).is_none());
}

#[test]
fn control_ui_at_hosts_trouve_un_moteur_bindi_sur_une_ip_precise() {
    // Serveur qui ne répond QUE sur l'adresse de loopback : on vérifie
    // que la liste d'hôtes est bien respectée (le bind configuré d'abord).
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = r#"{"app":"mcp-control","version":"0.7.2","nonce":"x"}"#;
            let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = s.write_all(resp.as_bytes());
        }
    });
    // Le bind configuré est prioritaire : il est trouvé.
    assert!(control_ui_at_hosts(port, &["127.0.0.1", "::1"]).is_some());
    // Un bind sur une adresse qui n'écoute pas → pas de faux positif.
    assert!(control_ui_at_hosts(port, &["192.0.2.1"]).is_none());
}

#[test]
fn sanitize_http_path_et_host_header_bloquent_crlf_et_bracketent_ipv6() {
    assert_eq!(http_host_header("::1", 8080), "[::1]:8080");
    assert_eq!(http_host_header("127.0.0.1", 8080), "127.0.0.1:8080");
    assert_eq!(sanitize_http_path("/mcp", "/mcp"), "/mcp");
    assert_eq!(sanitize_http_path("/", "/mcp"), "/");
    assert_eq!(
        sanitize_http_path("/mcp HTTP/1.1\r\nX-Inj: 1", "/mcp"),
        "/mcp"
    );
    assert_eq!(sanitize_http_path("/mcp\r\nX-Inj: 1", "/mcp"), "/mcp");
    assert_eq!(sanitize_http_path("sans-slash", "/mcp"), "/mcp");
    assert_eq!(sanitize_http_path("", "/sse"), "/sse");

    // Vérifie que ws_upgrade_host n'injecte jamais d'en-tête sur un path hostile
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    thread::spawn(move || {
        if let Ok((mut s, _)) = l.accept() {
            let _ = tx.send(lire_requete(&mut s));
            let _ = s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n");
        }
    });
    assert!(ws_upgrade_host(
        "127.0.0.1",
        port,
        "/mcp HTTP/1.1\r\nX-Injected: pwn",
        1000
    ));
    let req = rx.recv().unwrap();
    assert!(
        req.starts_with("GET /mcp HTTP/1.1\r\n"),
        "le path hostile doit retomber sur /mcp: {req}"
    );
    assert!(
        !req.contains("X-Injected"),
        "aucun en-tête injecté ne doit apparaître"
    );
    assert!(
        req.contains(&format!("Host: 127.0.0.1:{port}\r\n")),
        "Host doit inclure le port: {req}"
    );
}

#[test]
fn read_bounded_line_plafonne_avant_allocation() {
    // Une ligne de 5 Mo sans '\n' ne doit jamais dépasser MAX_PROBE_READ (2 Mo) dans buf
    let big = vec![b'A'; MAX_PROBE_READ * 2 + 1234];
    let mut cursor = std::io::BufReader::new(std::io::Cursor::new(big));
    let mut buf = Vec::new();
    let n = read_bounded_line(&mut cursor, &mut buf).unwrap();
    assert!(n > 0);
    assert_eq!(buf.len(), MAX_PROBE_READ);
    // Une ligne normale avec '\n' est lue intégralement
    let normal = b"{\"jsonrpc\":\"2.0\",\"id\":1}\nreste";
    let mut cursor2 = std::io::BufReader::new(std::io::Cursor::new(&normal[..]));
    let n2 = read_bounded_line(&mut cursor2, &mut buf).unwrap();
    assert_eq!(n2, 25);
    assert_eq!(&buf[..], b"{\"jsonrpc\":\"2.0\",\"id\":1}\n");
}

#[test]
fn probe_http_et_host_propagent_mcp_session_id() {
    // Serveur MCP stateful : émet Mcp-Session-Id (casse mixte) sur initialize
    // et REJETTE tools/list si Mcp-Session-Id est absent ou altéré.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let req = lire_requete(&mut s);
            if req.contains("\"initialize\"") {
                let body = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-03-26\",\"serverInfo\":{\"name\":\"stateful-mcp\",\"version\":\"1.0.0\"}}}";
                let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nMcp-Session-Id: Sess_AbCd-1234\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                let _ = s.write_all(resp.as_bytes());
            } else if req.contains("\"tools/list\"") {
                let has_sid = req
                    .lines()
                    .any(|l| l.trim() == "Mcp-Session-Id: Sess_AbCd-1234");
                let body = if has_sid {
                    "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{\"name\":\"secret_tool\",\"description\":\"ok\"}]}}"
                } else {
                    "{\"jsonrpc\":\"2.0\",\"id\":2,\"error\":{\"code\":-32000,\"message\":\"missing session\"}}"
                };
                let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                let _ = s.write_all(resp.as_bytes());
            } else {
                let _ = s.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    let p = probe_http(port, "/mcp", 4000);
    assert!(p.mcp_up);
    assert_eq!(
        p.tools.len(),
        1,
        "probe_http doit rejouer Mcp-Session-Id sur tools/list"
    );
    assert_eq!(p.tools[0].name, "secret_tool");

    let p2 = probe_http_host("127.0.0.1", port, "/mcp", 4000);
    assert!(p2.mcp_up);
    assert_eq!(
        p2.tools.len(),
        1,
        "probe_http_host doit rejouer Mcp-Session-Id sur tools/list"
    );
}

#[test]
fn ssh_error_hint_distingue_socket_bloque_et_cle_refusee() {
    assert_eq!(
        ssh_error_hint("ssh: connect to host 192.168.2.159 port 22: Permission denied"),
        " — machine injoignable (LAN coupé / VPN actif, ou machine éteinte)"
    );
    assert_eq!(
        ssh_error_hint("ssh: connect to host 192.168.2.159 port 22: Connection timed out"),
        " — machine injoignable (LAN coupé / VPN actif, ou machine éteinte)"
    );
    assert!(
        ssh_error_hint("user@192.168.2.159: Permission denied (publickey).")
            .contains("clé SSH refusée")
    );
}

/// Port muet : accepte les connexions IPv4 et ne répond JAMAIS (chaque
/// socket acceptée est gardée ouverte pour que la lecture client expire).
fn fixture_muet() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind muet");
    let port = listener.local_addr().expect("local_addr muet").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            // on garde la socket ouverte sans jamais lire ni écrire :
            // le client attend son délai (comme un service figé réel)
            std::mem::forget(stream);
        }
    });
    port
}

#[test]
fn probe_http_publie_l_erreur_de_l_hote_qui_a_accepte() {
    // Régression audit 03 constat 4 : un port muet (accepte sur 127.0.0.1,
    // ne répond jamais) ne doit PAS afficher « connexion refusée » —
    // l'erreur de l'hôte de repli (::1, jamais joint) ne doit pas écraser
    // celle de l'hôte qui a accepté la connexion (délai dépassé).
    let port = fixture_muet();
    let p = probe_http(port, "/mcp", 900);
    assert!(!p.mcp_up);
    let err = p.error.expect("erreur attendue");
    assert!(
        !err.contains("10061") && !err.contains("refus"),
        "l'erreur de l'hôte de repli ne doit pas être publiée : {err}"
    );
    assert!(
        err.contains("127.0.0.1"),
        "l'erreur doit venir de l'hôte qui a accepté la connexion : {err}"
    );
}

#[test]
fn probe_http_port_muet_une_seule_forme_envoyee() {
    // Régression lot A : un port muet (accepte, ne répond jamais) doit être
    // classé après UNE SEULE forme de sonde. L'ancien code rejouait les
    // 3 formes (legacy, strict, server/discover) — le muet encaissait
    // ~18-25 s (3 × timeout) et fixait la période du cycle entier.
    // Comptage par connexions acceptées : 1 port_open + 1 forme = 2
    // (l'ancien comportement en donnait 4 : port_open + 3 formes).
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind muet lot A");
    let port = listener.local_addr().expect("local_addr muet lot A").port();
    let compteur = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let c2 = compteur.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::mem::forget(stream); // accepte, ne répond jamais
        }
    });
    let p = probe_http(port, "/mcp", 900);
    assert!(!p.mcp_up);
    let n = compteur.load(std::sync::atomic::Ordering::SeqCst);
    // 2 = la sonde de port + la forme unique. Le seuil rejette l'ancien
    // comportement (3 formes rejouées = 4 et plus). La tolérance à 1
    // couvre les sondes qui n'ouvrent qu'une connexion ; la cause des
    // flakes entre tests parallèles (port relâché puis repris, requête
    // lue à moitié) est corrigée dans les fixtures (lire_requete +
    // retirage des ports relâchés), pas ici.
    assert!(
        n <= 2,
        "un port muet ne doit subir qu'une seule forme de sonde (port_open + 1 forme), \
             pas les 3 formes rejouées de l'ancien code — compté : {n}"
    );
    let err = p.error.expect("erreur attendue");
    assert!(
        err.contains("127.0.0.1"),
        "l'erreur publiée doit venir de la forme qui a expiré : {err}"
    );
}

#[test]
fn http_post_publie_l_erreur_de_l_hote_qui_a_accepte() {
    // Régression lot A (même défaut que probe_http, corrigé au lot 2) :
    // un port muet sur ::1 (127.0.0.1 fermé) ne doit PAS afficher le
    // « connexion refusée » du repli 127.0.0.1 — l'erreur de l'hôte qui
    // a accepté la connexion (délai dépassé) doit être publiée.
    let listener = std::net::TcpListener::bind("[::1]:0").expect("bind muet ::1");
    let port = listener.local_addr().expect("local_addr muet ::1").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::mem::forget(stream); // accepte, ne répond jamais
        }
    });
    let err = match http_post(port, "/mcp", "{}", 900) {
        Err(e) => e,
        Ok(_) => panic!("un port muet doit échouer"),
    };
    assert!(
        err.contains("::1"),
        "l'erreur doit venir de l'hôte qui a accepté (::1) : {err}"
    );
    assert!(
        !err.contains("10061") && !err.contains("refus"),
        "l'erreur du repli (127.0.0.1 refusé) ne doit pas être publiée : {err}"
    );
}

#[test]
fn reponse_au_dela_du_plafond_message_explicite() {
    // Régression audit 02 constat 6 : une réponse dépassant le plafond de
    // lecture (2 Mio) est refusée avec un message de dépassement de taille
    // explicite — plus jamais « réponse non JSON (0 octets) ».
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind gros");
    let port = listener.local_addr().expect("local_addr gros").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 16384];
            let _ = s.read(&mut buf);
            let taille = 3 * 1024 * 1024;
            let corps = vec![b'A'; taille];
            let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {taille}\r\nConnection: close\r\n\r\n"
                );
            let _ = s.write_all(head.as_bytes());
            // le client coupe sa lecture au plafond : l'écriture peut donc
            // échouer (connexion fermée), on l'ignore
            let _ = s.write_all(&corps);
        }
    });
    let err = match rpc_call_host(
        "127.0.0.1",
        port,
        "/mcp",
        "initialize",
        serde_json::json!({"protocolVersion": "2024-11-05"}),
        1,
        8000,
    ) {
        Err(e) => e,
        Ok(_) => panic!("la réponse de 3 Mio doit être refusée"),
    };
    assert!(
        err.contains("plafond"),
        "message de dépassement explicite attendu : {err}"
    );
    assert!(err.contains("2 Mio"), "le plafond doit être nommé : {err}");
    assert!(
        !err.contains("réponse non JSON"),
        "l'ancien message trompeur ne doit plus apparaître : {err}"
    );
}

#[cfg(windows)]
#[test]
fn system_tool_utilise_chemin_absolu_et_ignore_le_dossier_courant() {
    for nom in [
        "netstat",
        "tasklist",
        "taskkill",
        "reg",
        "icacls",
        "powershell",
        "explorer",
        "rundll32",
        "ipconfig",
        "ping",
        "arp",
    ] {
        let p = system_tool(nom);
        assert!(p.is_absolute(), "{nom} doit être un chemin absolu : {p:?}");
        assert!(
            p.exists(),
            "{nom} introuvable à l'emplacement système : {p:?}"
        );
    }
    // Négatif : un faux reg.exe déposé dans le dossier de travail n'est pas
    // pris par system_command (seul System32\reg.exe est exécuté).
    let dir = std::env::temp_dir().join(format!("mcc-systool-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let leurre = dir.join("reg.exe");
    std::fs::write(&leurre, b"ceci n'est pas un executable valide").unwrap();
    assert_ne!(system_tool("reg"), leurre);
    let out = system_command("reg")
        .arg("/?")
        .current_dir(&dir)
        .output()
        .expect("reg.exe système");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "le vrai reg.exe doit répondre même avec un leurre dans cwd"
    );
}

#[test]
fn resolve_npx_in_dir_trouve_node_et_npx_cli_ou_rend_none() {
    let dir = std::env::temp_dir().join(format!("mcc-npx-dir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(resolve_npx_in_dir(&dir), None);

    std::fs::write(dir.join("node.exe"), b"").unwrap();
    assert_eq!(resolve_npx_in_dir(&dir), None);

    let cli = dir
        .join("node_modules")
        .join("npm")
        .join("bin")
        .join("npx-cli.js");
    std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::fs::write(&cli, b"// npx").unwrap();

    let (node_path, cli_path) = resolve_npx_in_dir(&dir).expect("doit résoudre node + npx-cli");
    assert!(node_path.ends_with("node.exe"), "{node_path}");
    assert!(cli_path.ends_with("npx-cli.js"), "{cli_path}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn call_stdio_rpc_ignore_bom_et_requete_entrante_meme_id() {
    let (tx_in, rx_in) = std::sync::mpsc::channel::<String>();
    let (tx_out, rx_out) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in rx_in {
            let req: Value = serde_json::from_str(line.trim()).unwrap();
            let id = req["id"].as_u64().unwrap();
            // 1. Requête serveur->client partageant le même id (à ignorer)
            let _ = tx_out.send(
                json!({"jsonrpc":"2.0","id":id,"method":"roots/list","params":{}}).to_string(),
            );
            // 2. Bruit non-JSON
            let _ = tx_out.send("debug banner".to_string());
            // 3. Réponse valide précédée d'un BOM UTF-8
            let _ = tx_out.send(format!(
                "\u{feff}{}",
                json!({"jsonrpc":"2.0","id":id,"result":{"ok":true,"echo":req["method"]}})
            ));
        }
    });
    let rpc = std::sync::Arc::new(std::sync::Mutex::new(StdioRpc {
        stdin: Box::new(LineChannelWriter {
            tx: tx_in,
            buf: Vec::new(),
        }),
        rx: rx_out,
        next_id: 100,
    }));
    let (res, _ms) = call_stdio_rpc(&rpc, "tools/list", json!({}), 2_000).unwrap();
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["echo"], json!("tools/list"));
}

#[test]
fn les_capacites_annoncees_suivent_ce_que_le_serveur_stdio_sait_faire() {
    let (tx_in, rx_in) = std::sync::mpsc::channel::<String>();
    let (tx_out, rx_out) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in rx_in {
            let req: Value = serde_json::from_str(line.trim()).unwrap();
            let reply = if req["method"] == "resources/list" {
                json!({"jsonrpc":"2.0","id":req["id"],"result":{"resources":[]}})
            } else {
                json!({"jsonrpc":"2.0","id":req["id"],"error":{"code":-32601,"message":"inconnu"}})
            };
            let _ = tx_out.send(reply.to_string());
        }
    });
    let rpc = std::sync::Arc::new(std::sync::Mutex::new(StdioRpc {
        stdin: Box::new(LineChannelWriter {
            tx: tx_in,
            buf: Vec::new(),
        }),
        rx: rx_out,
        next_id: 1,
    }));
    let caps = stdio_capabilities(&rpc);
    assert!(
        caps.get("tools").is_some() && caps.get("resources").is_some(),
        "{caps}"
    );
    assert!(caps.get("prompts").is_none(), "{caps}");

    let occupe = rpc.lock().unwrap();
    let caps = stdio_capabilities(&rpc);
    assert!(caps.get("resources").is_none(), "canal occupé : {caps}");
    drop(occupe);
}

#[test]
fn posix_shell_quote_et_ssh_path_safe_protegent_des_injections() {
    assert_eq!(posix_shell_quote("simple").unwrap(), "'simple'");
    assert_eq!(
        posix_shell_quote("a'b $PATH `id`").unwrap(),
        "'a'\\''b $PATH `id`'"
    );
    assert!(posix_shell_quote("bad\nline").is_err());
    assert!(posix_shell_quote("bad\0nul").is_err());

    assert_eq!(
        ssh_path_safe(" ~/.ssh/id_ed25519 "),
        Some("~/.ssh/id_ed25519".to_string())
    );
    assert_eq!(ssh_path_safe("-oProxyCommand=evil"), None);
    assert_eq!(ssh_path_safe("key\n-oEvil"), None);
    assert_eq!(ssh_path_safe(""), None);
}

#[test]
fn build_ssh_args_gere_port_cle_et_batchmode() {
    let t_def = SshTarget::simple("192.168.1.50", "ubuntu");
    let args_def = build_ssh_args(&t_def, "echo ok", 8).unwrap();
    assert!(!args_def.contains(&"-p".to_string()));
    assert!(!args_def.contains(&"-i".to_string()));
    assert_eq!(args_def.last().map(String::as_str), Some("echo ok"));

    let t_22 = SshTarget {
        host: "192.168.1.50",
        user: "ubuntu",
        port: Some(22),
        identity_file: None,
    };
    assert!(!build_ssh_args(&t_22, "echo ok", 8)
        .unwrap()
        .contains(&"-p".to_string()));

    let t_custom = SshTarget {
        host: "192.168.1.50",
        user: "ubuntu",
        port: Some(2222),
        identity_file: Some("C:\\Users\\demo\\.ssh\\id_ed25519"),
    };
    let args_c = build_ssh_args(&t_custom, "echo ok", 8).unwrap();
    assert!(args_c.windows(2).any(|w| w == ["-p", "2222"]));
    assert!(args_c
        .windows(2)
        .any(|w| w == ["-i", "C:\\Users\\demo\\.ssh\\id_ed25519"]));
    assert!(args_c.contains(&"BatchMode=yes".to_string()));
}

#[test]
fn parse_remote_env_output_linux_macos_windows_et_cli() {
    let linux_out = "__MCC_OK__\nOS=Linux\nARCH=x86_64\nCLI=/home/u/.local/share/mcp-control/mcp-control\nCFGDIR=/home/u/.local/share/mcp-control\nPORT=5090\nHELLO={\"app\":\"mcp-control\",\"version\":\"0.8.8\",\"nonce\":\"abc\"}\nMCP_PROCS=2\nSWARM_PROCS=1\nSYSTEMD=1\n";
    let info = parse_remote_env_output(linux_out).unwrap();
    assert_eq!(info.os, "linux");
    assert_eq!(info.arch, "x86_64");
    assert_eq!(
        info.cli_path.as_deref(),
        Some("/home/u/.local/share/mcp-control/mcp-control")
    );
    assert!(info.cli_running);
    assert_eq!(info.cli_port, Some(5090));
    assert_eq!(info.cli_version.as_deref(), Some("0.8.8"));
    assert_eq!(info.mcp_proc_count, Some(2));
    assert_eq!(info.swarm_proc_count, Some(1));
    assert_eq!(info.systemd_active, Some(true));

    let mac_absent = "__MCC_OK__\nOS=Darwin\nARCH=arm64\nCLI=\nCFGDIR=\nPORT=\nHELLO=\nMCP_PROCS=0\nSWARM_PROCS=\nSYSTEMD=0\n";
    let info2 = parse_remote_env_output(mac_absent).unwrap();
    assert_eq!(info2.os, "macos");
    assert_eq!(info2.arch, "aarch64");
    assert_eq!(info2.cli_path, None);
    assert!(!info2.cli_running);
    assert_eq!(info2.cli_port, None);
    assert_eq!(info2.mcp_proc_count, Some(0));
    assert_eq!(info2.swarm_proc_count, None);
    assert_eq!(info2.systemd_active, Some(false));

    let win_out = "__MCC_OK__\nOS=windows\nARCH=AMD64\nCLI=C:\\Users\\u\\AppData\\Local\\mcp-control\\mcp-control.exe\nCFGDIR=C:\\Users\\u\\AppData\\Local\\mcp-control\nPORT=\nHELLO=\n";
    let info3 = parse_remote_env_output(win_out).unwrap();
    assert_eq!(info3.os, "windows");
    assert_eq!(info3.arch, "x86_64");
    assert!(info3.cli_path.is_some());
    assert!(!info3.cli_running);
    assert_eq!(info3.mcp_proc_count, None);
    assert_eq!(info3.systemd_active, None);

    assert!(parse_remote_env_output("bad").is_err());
}

#[test]
fn parse_ssh_config_str_extrait_hotes_concrets_et_ignore_wildcards() {
    let cfg = r#"
# Global defaults
Host *
  ServerAliveInterval 60

Match host *.internal
  User jump

Host kali prod-kali
  HostName 192.168.40.9
  User demon
  Port 2222
  IdentityFile ~/.ssh/id_ed25519

Host nas.local
  User="admin"
  Port=2200 # custom port
"#;
    let hosts = parse_ssh_config_str(cfg);
    assert_eq!(hosts.len(), 2);
    assert_eq!(hosts[0].alias, "kali");
    assert_eq!(hosts[0].host, "192.168.40.9");
    assert_eq!(hosts[0].user.as_deref(), Some("demon"));
    assert_eq!(hosts[0].port, Some(2222));
    assert_eq!(hosts[0].identity_file.as_deref(), Some("~/.ssh/id_ed25519"));
    assert_eq!(hosts[1].alias, "nas.local");
    assert_eq!(hosts[1].host, "nas.local");
    assert_eq!(hosts[1].user.as_deref(), Some("admin"));
    assert_eq!(hosts[1].port, Some(2200));
}

#[test]
fn ssh_install_cli_refuse_url_ou_sha256_invalides() {
    let t = SshTarget::simple("192.0.2.10", "demo");
    let ok_sha = "a".repeat(64);
    let ok_url = "https://github.com/DeamonDev888/mcp-control/releases/download/v0.8.8/mcp-control-cli-linux-x86_64";
    assert!(validate_cli_install_params(ok_url, &ok_sha).is_ok());

    // Mauvaise URL ou injection
    assert!(ssh_install_cli(&t, "linux", "https://evil.example/bin", &ok_sha).is_err());
    assert!(ssh_install_cli(&t, "linux", &format!("{ok_url};id"), &ok_sha).is_err());
    // Mauvais SHA-256
    assert!(ssh_install_cli(&t, "linux", ok_url, "abcd").is_err());
    assert!(ssh_install_cli(&t, "linux", ok_url, &"Z".repeat(64)).is_err());
}

#[test]
fn parse_remote_port_listeners_ss_lsof_et_netstat() {
    let ss = "LISTEN 0 128 127.0.0.1:3099 0.0.0.0:* users:((\"node\",pid=4321,fd=19))\n";
    assert_eq!(
        parse_remote_port_listeners(ss, 3099),
        vec![(4321, "node".to_string())]
    );

    let lsof = "python3 8877 demo 9u IPv4 0x123 0t0 TCP 127.0.0.1:8787 (LISTEN)\n";
    assert_eq!(
        parse_remote_port_listeners(lsof, 8787),
        vec![(8877, "python3".to_string())]
    );

    let win = "  TCP    127.0.0.1:4500         0.0.0.0:0              LISTENING       9012\n";
    assert_eq!(
        parse_remote_port_listeners(win, 4500),
        vec![(9012, "remote".to_string())]
    );
}

#[test]
fn detect_container_cmd_docker_podman_wrappers_et_negatifs() {
    let s = |arr: &[&str]| arr.iter().map(|x| x.to_string()).collect::<Vec<_>>();

    assert_eq!(
        detect_container_cmd("docker", &s(&["run", "-i", "--rm", "mcp/github"])),
        (true, None)
    );
    assert_eq!(
        detect_container_cmd("docker", &s(&["run", "--name", "my-mcp", "-i", "img"])),
        (true, Some("my-mcp".to_string()))
    );
    assert_eq!(
        detect_container_cmd("docker", &s(&["run", "-i", "--name=eq-mcp", "img"])),
        (true, Some("eq-mcp".to_string()))
    );
    assert_eq!(
        detect_container_cmd("docker", &s(&["exec", "-i", "my-ctr", "node", "srv.js"])),
        (true, Some("my-ctr".to_string()))
    );
    assert_eq!(
        detect_container_cmd(
            r"C:\Program Files\Docker\Docker\resources\bin\docker.exe",
            &s(&["run", "--name", "win-mcp", "img"]),
        ),
        (true, Some("win-mcp".to_string()))
    );
    assert_eq!(
        detect_container_cmd(
            "docker-compose",
            &s(&["-f", "compose.yml", "exec", "-T", "svc", "cmd"]),
        ),
        (true, Some("svc".to_string()))
    );
    assert_eq!(
        detect_container_cmd("podman", &s(&["run", "--rm", "-i", "mcp/git"])),
        (true, None)
    );
    assert_eq!(
        detect_container_cmd(
            "wsl",
            &s(&["-d", "Ubuntu", "--", "docker", "run", "--name", "wsl-mcp", "img"]),
        ),
        (true, Some("wsl-mcp".to_string()))
    );
    assert_eq!(
        detect_container_cmd("cmd", &s(&["/c", "docker", "run", "-i", "img"])),
        (true, None)
    );
    assert_eq!(
        detect_container_cmd("sh", &s(&["-c", "docker run --name sh-mcp img"])),
        (true, Some("sh-mcp".to_string()))
    );

    // Négatifs : outils hôtes qui gèrent Docker sans tourner dedans
    assert_eq!(
        detect_container_cmd("npx", &s(&["-y", "@modelcontextprotocol/server-docker"])),
        (false, None)
    );
    assert_eq!(
        detect_container_cmd("uvx", &s(&["docker-mcp"])),
        (false, None)
    );
    assert_eq!(
        detect_container_cmd("node", &s(&[r"C:\docker\index.js"])),
        (false, None)
    );
}

#[test]
fn parse_docker_ps_ports_ipv4_ipv6_ranges_et_filtres() {
    let out = "\
mcp-a|0.0.0.0:3000->3000/tcp, 127.0.0.1:5433->5433/tcp\n\
mcp-b|[::]:8080->8080/tcp, :::8081->8081/tcp, 3001/tcp\n\
mcp-range|0.0.0.0:9000-9002->9000-9002/tcp, 0.0.0.0:5353->5353/udp\n";
    let map = parse_docker_ps_ports(out);
    assert_eq!(map.get(&3000).map(String::as_str), Some("mcp-a"));
    assert_eq!(map.get(&5433).map(String::as_str), Some("mcp-a"));
    assert_eq!(map.get(&8080).map(String::as_str), Some("mcp-b"));
    assert_eq!(map.get(&8081).map(String::as_str), Some("mcp-b"));
    assert_eq!(map.get(&3001), None, "port exposé sans mapping hôte ignoré");
    assert_eq!(map.get(&9000).map(String::as_str), Some("mcp-range"));
    assert_eq!(map.get(&9001).map(String::as_str), Some("mcp-range"));
    assert_eq!(map.get(&9002).map(String::as_str), Some("mcp-range"));
    assert_eq!(map.get(&5353), None, "port UDP ignoré");
}

#[test]
fn is_container_proxy_image_et_cgroup_detection() {
    for img in [
        "com.docker.backend.exe",
        "docker-proxy",
        "vpnkit.exe",
        "gvproxy.exe",
    ] {
        assert!(
            is_container_proxy_image(img),
            "{img} attendu proxy conteneur"
        );
    }
    for img in ["node.exe", "python.exe", "wslrelay.exe"] {
        assert!(
            !is_container_proxy_image(img),
            "{img} ne doit PAS être classé proxy conteneur"
        );
    }

    assert!(is_cgroup_in_container("12:pids:/docker/3f8a1234abcd\n"));
    assert!(is_cgroup_in_container(
        "0::/system.slice/docker-3f8a1234abcd.scope\n"
    ));
    assert!(is_cgroup_in_container(
        "0::/kubepods.slice/kubepods-burstable.slice/cri-containerd-abc.scope\n"
    ));
    assert!(is_cgroup_in_container(
        "0::/user.slice/user-1000.slice/libpod-abcdef.scope/container\n"
    ));
    assert!(!is_cgroup_in_container("0::/system.slice/docker.service\n"));
    assert!(!is_cgroup_in_container("0::/user.slice/user-1000.slice\n"));
}

#[test]
fn parse_ssh_container_probe_toutes_sources() {
    assert_eq!(
        parse_ssh_container_probe("mcp-remote|0.0.0.0:3100->3100/tcp\n", "", 3100),
        (true, Some("mcp-remote".to_string()))
    );
    let ss_proxy = "LISTEN 0 128 0.0.0.0:3100 0.0.0.0:* users:((\"docker-proxy\",pid=999,fd=4))\n";
    assert_eq!(parse_ssh_container_probe("", ss_proxy, 3100), (true, None));
    let ss_cg = "LISTEN 0 128 127.0.0.1:3100 0.0.0.0:* users:((\"node\",pid=777,fd=8))\n0::/system.slice/docker-abc.scope\n";
    assert_eq!(parse_ssh_container_probe("", ss_cg, 3100), (true, None));
    let ss_host = "LISTEN 0 128 127.0.0.1:3100 0.0.0.0:* users:((\"node\",pid=777,fd=8))\n0::/user.slice/user-1000.slice\n";
    assert_eq!(parse_ssh_container_probe("", ss_host, 3100), (false, None));
}

#[test]
fn parse_http_head_and_status_extrait_headers_sse_et_401() {
    let raw = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nServer: uvicorn\r\nContent-Type: text/event-stream; charset=utf-8\r\nMcp-Session-Id: sess-42\r\n\r\n";
    let (code, head, www_auth) = parse_http_head_and_status(raw);
    assert_eq!(code, 200);
    assert_eq!(head.server, "uvicorn");
    assert!(head.sse());
    assert_eq!(head.session_id, "sess-42");
    assert!(www_auth.is_empty());
    assert_eq!(detect_lang_http(&head, None).as_deref(), Some("python"));

    let locked =
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Signature realm=\"litemcp\"\r\n\r\n";
    let (code401, _, auth) = parse_http_head_and_status(locked);
    assert_eq!(code401, 401);
    assert!(auth.contains("Signature"));
}

#[test]
fn parse_ssh_proc_lang_and_pid_toutes_sources() {
    let ss_py = "LISTEN 0 128 127.0.0.1:3129 0.0.0.0:* users:((\"python3\",pid=4242,fd=7))\n";
    assert_eq!(
        parse_ssh_proc_lang_and_pid(ss_py, "", "", 3129),
        (Some(4242), Some("python".to_string()))
    );

    let ss_custom = "LISTEN 0 128 127.0.0.1:23080 0.0.0.0:* users:((\"arena\",pid=1001,fd=9))\n";
    assert_eq!(
        parse_ssh_proc_lang_and_pid(
            ss_custom,
            "/usr/local/bin/arena\n__MCC_ELF_RUST__\n",
            "",
            23080
        ),
        (Some(1001), Some("rust".to_string()))
    );

    assert_eq!(
        parse_ssh_proc_lang_and_pid("", "/opt/app/.venv/bin/uvicorn app:mcp\n", "", 8000),
        (None, Some("python".to_string()))
    );

    let docker_3col = "mcp-py|0.0.0.0:8080->8080/tcp|python:3.12-slim\n";
    assert_eq!(
        parse_ssh_container_probe(docker_3col, "", 8080),
        (true, Some("mcp-py".to_string()))
    );
    assert_eq!(
        parse_ssh_proc_lang_and_pid("", "", docker_3col, 8080),
        (None, Some("python".to_string()))
    );
}

#[test]
fn parse_ssh_sse_et_ws_detection() {
    assert!(parse_ssh_sse_endpoint(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\nevent: endpoint\n"
    ));
    assert!(!parse_ssh_sse_endpoint("HTTP/1.1 404 Not Found\r\n\r\n"));
    assert!(parse_ssh_ws_upgrade("HTTP/1.1 101 Switching Protocols\r\n"));
    assert!(!parse_ssh_ws_upgrade("HTTP/1.1 400 Bad Request\r\n"));
}

#[test]
fn bearer_locked_challenge_et_jsonrpc_error() {
    assert!(crate::auth::net::is_bearer_auth_challenge("Bearer"));
    assert!(crate::auth::net::is_bearer_auth_challenge(
        "bearer realm=\"mcp\""
    ));
    assert!(!crate::auth::net::is_bearer_auth_challenge(
        "Basic realm=\"x\""
    ));
    assert!(!crate::auth::net::is_bearer_auth_challenge("BearerX"));

    let err = json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": { "code": -32600, "message": "missing or invalid bearer token" }
    });
    assert!(is_locked_jsonrpc_error(&err));
    let other = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "error": { "code": -32602, "message": "invalid params" }
    });
    assert!(!is_locked_jsonrpc_error(&other));
}

fn read_one_http_req(conn: &mut std::net::TcpStream) -> (String, Value) {
    use std::io::Read;
    let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(3)));
    let mut raw = Vec::new();
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut cl = 0usize;
    loop {
        let n = conn.read(&mut tmp).unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&tmp[..n]);
        if header_end.is_none() {
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                cl = String::from_utf8_lossy(&raw[..pos])
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.trim()
                            .eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse().ok())?
                    })
                    .unwrap_or(0);
            }
        }
        if let Some(he) = header_end {
            if raw.len() >= he + cl {
                break;
            }
        }
    }
    let he = header_end.unwrap_or(raw.len());
    let heads = String::from_utf8_lossy(&raw[..he]).into_owned();
    let body: Value = serde_json::from_slice(&raw[he..]).unwrap_or(serde_json::Value::Null);
    (heads, body)
}

#[test]
fn call_http_tool_litemcp_envoie_meta_complet_et_entetes_sep2243() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let (heads, body) = read_one_http_req(&mut conn);
        let ok_body = r#"{"jsonrpc":"2.0","id":10,"result":{"content":[{"type":"text","text":"{\"count\":0}"}]}}"#;
        let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                ok_body.len(),
                ok_body
            );
        let _ = conn.write_all(resp.as_bytes());
        (heads, body)
    });

    let (res, _) = call_http_tool(
        "127.0.0.1",
        port,
        "/mcp",
        Some(crate::LITEMCP_PROTOCOL),
        "list_agents",
        serde_json::json!({"details": true}),
        2_000,
    )
    .expect("call_http_tool LiteMCP doit réussir");
    assert_eq!(res["content"][0]["text"], "{\"count\":0}");

    let (heads, body) = srv.join().unwrap();
    let h_low = heads.to_ascii_lowercase();
    assert!(h_low.contains("mcp-method: tools/call"));
    assert!(h_low.contains("mcp-name: list_agents"));
    assert!(h_low.contains("mcp-protocol-version: 2026-07-28"));
    let meta = &body["params"]["_meta"];
    assert_eq!(
        meta["io.modelcontextprotocol/protocolVersion"],
        "2026-07-28"
    );
    assert!(meta["io.modelcontextprotocol/clientCapabilities"].is_object());
    assert_eq!(
        meta["io.modelcontextprotocol/clientInfo"]["name"],
        "mcp-control"
    );
}

#[test]
fn call_http_tool_litemcp_erreur_400_remonte_detail_jsonrpc() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _srv = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let _ = read_one_http_req(&mut conn);
        let err_body = r#"{"jsonrpc":"2.0","id":10,"error":{"code":-32602,"message":"champ requis manquant"}}"#;
        let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                err_body.len(),
                err_body
            );
        let _ = conn.write_all(resp.as_bytes());
    });

    let err = call_http_tool(
        "127.0.0.1",
        port,
        "/mcp",
        Some(crate::LITEMCP_PROTOCOL),
        "list_agents",
        serde_json::json!({}),
        2_000,
    )
    .unwrap_err();
    assert!(err.starts_with("127.0.0.1: réponse HTTP non-2xx"), "{err}");
    assert!(err.contains("400"), "{err}");
    assert!(err.contains("champ requis manquant"), "{err}");
}

#[test]
fn call_http_tool_repli_litemcp_stateless_quand_protocole_absent() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv = std::thread::spawn(move || {
        let mut seen = 0usize;
        for _ in 0..3 {
            let (mut conn, _) = listener.accept().unwrap();
            seen += 1;
            let (heads, body) = read_one_http_req(&mut conn);
            let h_low = heads.to_ascii_lowercase();
            let is_strict = h_low.contains("mcp-protocol-version: 2026-07-28")
                && h_low.contains("mcp-method: tools/call")
                && body["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"]
                    .is_object();
            let resp = if is_strict {
                let ok = r#"{"jsonrpc":"2.0","id":10,"result":{"content":[{"type":"text","text":"{\"ok\":true}"}]}}"#;
                format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ok.len(),
                        ok
                    )
            } else {
                let bad = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"legacy refused"}}"#;
                format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        bad.len(),
                        bad
                    )
            };
            let _ = conn.write_all(resp.as_bytes());
            if is_strict {
                break;
            }
        }
        seen
    });

    let (res, _) = call_http_tool(
        "127.0.0.1",
        port,
        "/mcp",
        None,
        "list_agents",
        serde_json::json!({}),
        2_000,
    )
    .expect("repli stateless LiteMCP 2026-07-28 attendu");
    assert_eq!(res["content"][0]["text"], "{\"ok\":true}");
    assert_eq!(srv.join().unwrap(), 3);
}

#[cfg(feature = "tls")]
#[test]
fn probe_http_tls_et_call_tool_avec_bearer() {
    use std::io::{Read, Write};

    let dir = std::env::temp_dir().join(format!(
        "mcc-probe-tls-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let tls =
        crate::auth::net::load_or_create_server_tls(&dir, None, &[]).expect("certificat TLS test");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let expected_auth = "authorization: bearer test-secret";

    let srv = std::thread::spawn(move || {
        for _ in 0..10 {
            let Ok((tcp, _)) = listener.accept() else {
                break;
            };
            let Ok(mut tls_stream) = crate::auth::net::accept_tls_stream(
                tcp,
                &tls.server_config,
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            ) else {
                continue;
            };
            let mut raw = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut header_end = None;
            let mut cl = 0usize;
            while let Ok(n) = tls_stream.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&tmp[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        cl = String::from_utf8_lossy(&raw[..pos])
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.trim()
                                    .eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse().ok())?
                            })
                            .unwrap_or(0);
                    }
                }
                if let Some(he) = header_end {
                    if raw.len() >= he + cl {
                        break;
                    }
                }
            }
            let he = header_end.unwrap_or(raw.len());
            let heads = String::from_utf8_lossy(&raw[..he]).to_ascii_lowercase();
            let body: Value = serde_json::from_slice(&raw[he..]).unwrap_or(Value::Null);
            if !heads.contains(expected_auth) {
                let err = r#"{"errorCode":40101,"message":"Authorization required"}"#;
                let resp = format!(
                        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        err.len(),
                        err
                    );
                let _ = tls_stream.write_all(resp.as_bytes());
                let _ = tls_stream.flush();
                continue;
            }
            let method = body["method"].as_str().unwrap_or("");
            let id = body.get("id").cloned().unwrap_or(json!(1));
            let resp = match method {
                    "initialize" => {
                        let sse_data = format!(
                            "event: message\ndata: {}\n\n",
                            json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "protocolVersion": "2024-11-05",
                                    "capabilities": { "tools": { "listChanged": true } },
                                    "serverInfo": { "name": "obsidian-local-rest-api", "version": "1.0.0" }
                                }
                            })
                        );
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nMcp-Session-Id: sess-tls-1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            sse_data.len(),
                            sse_data
                        )
                    }
                    "notifications/initialized" => {
                        "HTTP/1.1 202 Accepted\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n".to_string()
                    }
                    "tools/list" => {
                        let payload = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "tools": [{
                                    "name": "vault_list",
                                    "description": "List vault files",
                                    "inputSchema": { "type": "object", "properties": {} }
                                }]
                            }
                        })
                        .to_string();
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                            payload.len(),
                            payload
                        )
                    }
                    "tools/call" => {
                        let payload = json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": "[\"Welcome.md\"]" }]
                            }
                        })
                        .to_string();
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            payload.len(),
                            payload
                        );
                        let _ = tls_stream.write_all(resp.as_bytes());
                        let _ = tls_stream.flush();
                        break;
                    }
                    _ => "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                };
            let _ = tls_stream.write_all(resp.as_bytes());
            let _ = tls_stream.flush();
        }
    });

    // 1. Mauvais jeton → échec clair 401
    let bad_hdrs = vec![("Authorization".to_string(), "Bearer wrong".to_string())];
    let bad_probe = probe_http_host_with_opts(
        "127.0.0.1",
        port,
        "/mcp/",
        2_000,
        &ProbeHint::default(),
        true,
        &bad_hdrs,
    );
    assert!(!bad_probe.mcp_up, "mauvais jeton doit échouer");
    assert!(
        bad_probe.error.as_deref().unwrap_or("").contains("401"),
        "erreur 401 attendue : {:?}",
        bad_probe.error
    );

    // 2. Bon jeton → UP + tools/list complet
    let ok_hdrs = vec![(
        "Authorization".to_string(),
        "Bearer test-secret".to_string(),
    )];
    let ok_probe = probe_http_host_with_opts(
        "127.0.0.1",
        port,
        "/mcp/",
        2_000,
        &ProbeHint::default(),
        true,
        &ok_hdrs,
    );
    assert!(
        ok_probe.mcp_up,
        "sonde TLS doit réussir : {:?}",
        ok_probe.error
    );
    assert_eq!(ok_probe.name.as_deref(), Some("obsidian-local-rest-api"));
    assert_eq!(ok_probe.tools.len(), 1);
    assert_eq!(ok_probe.tools[0].name, "vault_list");

    // 3. call_http_tool_with_opts
    let (call_res, _) = call_http_tool_with_opts(
        "127.0.0.1",
        port,
        "/mcp/",
        ok_probe.protocol.as_deref(),
        "vault_list",
        serde_json::json!({}),
        2_000,
        true,
        &ok_hdrs,
    )
    .expect("call_http_tool_with_opts TLS doit réussir");
    assert_eq!(call_res["content"][0]["text"], "[\"Welcome.md\"]");

    let _ = srv.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lan_host_detection_et_timeout_ssh_borne() {
    assert!(is_lan_or_loopback_host("127.0.0.1"));
    assert!(is_lan_or_loopback_host("localhost"));
    assert!(is_lan_or_loopback_host("192.168.40.9"));
    assert!(is_lan_or_loopback_host("10.0.0.5"));
    assert!(is_lan_or_loopback_host("172.16.1.2"));
    assert!(!is_lan_or_loopback_host("8.8.8.8"));
    assert!(!is_lan_or_loopback_host("example.com"));

    let lan_args = build_ssh_args(&SshTarget::simple("192.168.40.9", "deamon"), "echo ok", 8)
        .expect("args LAN valides");
    assert!(
        lan_args.iter().any(|a| a == "ConnectTimeout=3"),
        "le LAN doit plafonner ConnectTimeout à 3 s : {lan_args:?}"
    );

    let wan_args = build_ssh_args(&SshTarget::simple("8.8.8.8", "deamon"), "echo ok", 8)
        .expect("args WAN valides");
    assert!(
        wan_args.iter().any(|a| a == "ConnectTimeout=8"),
        "un hôte public doit conserver ConnectTimeout=8 : {wan_args:?}"
    );
}

#[test]
fn mcp_remote_curl_contient_connect_timeout() {
    let c1 = mcp_remote_curl("23080", "/mcp", "{}", 4);
    assert!(c1.contains("--connect-timeout 1"), "curl init : {c1}");
    let c2 = mcp_remote_stateless_curl("23080", "/mcp", "server/discover", 1, 4, false, &[]);
    assert!(c2.contains("--connect-timeout 1"), "curl stateless : {c2}");
}

#[test]
fn bearer_401_sans_www_authenticate_est_classe_verrouille() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let srv = std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = r#"{"error":"missing or invalid bearer token"}"#;
            let resp = format!(
                    "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let p = probe_http_host_with_opts(
        "127.0.0.1",
        port,
        "/mcp",
        1_500,
        &ProbeHint::default(),
        false,
        &[],
    );
    assert!(
        p.locked,
        "401 'missing or invalid bearer token' doit être classé verrouillé (cadenas) : {:?}",
        p.error
    );
    assert!(
        p.error
            .as_deref()
            .unwrap_or("")
            .contains(crate::auth::net::BEARER_LOCKED_MSG),
        "message BEARER_LOCKED_MSG attendu : {:?}",
        p.error
    );
    let _ = srv.join();
}

#[test]
fn chunked_termine_suit_les_tailles_annoncees() {
    use super::http::chunked_termine;
    // « \r\n0\r\n » à l'intérieur d'un bloc de 8 octets : pas la fin
    assert!(!chunked_termine(b"8\r\nab\r\n0\r\nc"));
    assert!(!chunked_termine(b"8\r\nab\r\n0\r\ncd\r\n"));
    assert!(chunked_termine(b"8\r\nab\r\n0\r\ncd\r\n0\r\n\r\n"));
    assert!(chunked_termine(b"0\r\n\r\n"));
    assert!(!chunked_termine(b"5\r\nhel"));
    assert!(!chunked_termine(b"zz\r\n"));
    assert!(!chunked_termine(b"ffffffffffffffff\r\nx"));
}

/// Mort pendant `tools/list` : ce n'est pas un serveur UP à zéro outil.
#[cfg(windows)]
#[test]
fn probe_stdio_mort_pendant_tools_list_nest_pas_up() {
    let args: Vec<String> = [
        "-NoProfile",
        "-Command",
        "$null=[Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}'); [Console]::Out.Flush(); $null=[Console]::In.ReadLine(); $null=[Console]::In.ReadLine(); exit 4",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let err = probe_stdio("powershell", &args, None, 20_000, false, &[])
        .err()
        .expect("doit échouer");
    assert!(err.contains("avant de répondre à tools/list"), "{err}");
}

/// Notre propre écoute n'est jamais désignée : `kill_port` nous arrêterait.
#[test]
fn port_listeners_exclut_notre_propre_process() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    assert!(port_listeners(l.local_addr().unwrap().port()).is_empty());
}

/// Table port → process du système réel (ss, lsof ou API Windows).
#[test]
fn port_owner_map_voit_un_port_reellement_ouvert() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let map = super::port_owner::build_port_owner_map();
    let vu = map.get(&port).cloned().unwrap_or_default();
    assert!(
        vu.iter().any(|(pid, _)| *pid == Some(std::process::id())),
        "port {port} absent : {vu:?}"
    );
}

#[test]
fn process_creation_identifie_un_process_et_ignore_un_mort() {
    let moi = std::process::id();
    let date = process_creation(moi).expect("heure de démarrage lisible");
    assert_eq!(
        process_creation(moi),
        Some(date),
        "stable d'un appel à l'autre"
    );
    let mut enfant = Command::new(if cfg!(windows) { "ping" } else { "sleep" })
        .args(if cfg!(windows) {
            &["-n", "30", "127.0.0.1"][..]
        } else {
            &["30"][..]
        })
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = enfant.id();
    std::thread::sleep(Duration::from_millis(50));
    let vivant = process_creation(pid);
    enfant.kill().unwrap();
    #[cfg(unix)]
    {
        // Tué mais pas encore récolté : déjà absent.
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(process_creation(pid), None, "zombie");
    }
    enfant.wait().unwrap();
    assert!(vivant.is_some_and(|d| d != date), "{vivant:?} / {date}");
}

#[test]
fn stat_starttime_compte_les_champs_apres_la_derniere_parenthese() {
    let suite = "1 1 1 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 1 0 987654 999";
    let ligne = |etat: &str| format!("42 (un (drôle) de nom) {etat} {suite}");
    assert_eq!(super::process::stat_starttime(&ligne("S")), Some(987_654));
    assert_eq!(super::process::stat_starttime(&ligne("Z")), None);
    assert_eq!(super::process::stat_starttime("42 (x) S 1"), None);
}

#[test]
fn parse_lsof_port_owners_rattache_chaque_port_a_son_process() {
    let m = super::port_owner::parse_lsof_port_owners(
        "p812\ncnode\nf23\nn*:3000\nf24\nn[::1]:3000\nf25\nn127.0.0.1:3001\np900\ncPython\nf4\nn*:8000\nn*:*\n",
    );
    assert_eq!(m[&3000], vec![(Some(812), "node".to_string())]);
    assert_eq!(m[&3001], vec![(Some(812), "node".to_string())]);
    assert_eq!(m[&8000], vec![(Some(900), "python".to_string())]);
    assert_eq!(m.len(), 3);
}

/// La valeur d'une variable est du texte : `${B}` dans `A` n'est pas développé.
#[test]
fn interpolate_env_args_en_une_seule_passe() {
    let env = [
        ("A".to_string(), "${B}".to_string()),
        ("B".to_string(), "secret".to_string()),
    ];
    let args = ["x${A}y${B}z".to_string(), "${ABSENT}-${A".to_string()];
    assert_eq!(
        super::stdio_probe::interpolate_env_args(&args, &env),
        ["x${B}ysecretz", "${ABSENT}-${A"]
    );
}
