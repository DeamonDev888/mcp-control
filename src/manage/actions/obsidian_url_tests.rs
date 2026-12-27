use super::*;

fn resoudre(url: &str) -> Result<ResolvedHttpEndpoint, String> {
    let req = json!({ "url": url, "api_key": "deadbeef" });
    resolve_http_endpoint_config(
        "https://127.0.0.1:27124/mcp/",
        "obsidian",
        "Authorization",
        "Bearer ",
        &req,
    )
}

/// Normalisation du chemin racine : indépendante de la feature `tls`
/// (URL http, donc valable aussi en --no-default-features).
#[test]
fn url_racine_obsidian_normalisee_vers_mcp() {
    let ep = resoudre("http://127.0.0.1:27124/").expect("resolution valide");
    assert_eq!(ep.host, "127.0.0.1");
    assert_eq!(ep.port, 27124);
    assert_eq!(ep.path, "/mcp/");
    assert!(!ep.tls);
    assert_eq!(
        ep.headers,
        vec![("Authorization".to_string(), "Bearer deadbeef".to_string())]
    );
}

/// URL https racine : normalisée si TLS est compilé, refusée proprement sinon.
#[test]
fn url_racine_obsidian_https_selon_feature_tls() {
    let res = resoudre("https://127.0.0.1:27124/");
    if crate::auth::net::tls_compiled() {
        let ep = res.expect("resolution valide");
        assert_eq!(ep.path, "/mcp/");
        assert!(ep.tls);
    } else {
        let err = match res {
            Ok(_) => panic!("https doit être refusé sans la feature tls"),
            Err(e) => e,
        };
        assert!(
            err.contains("TLS non supporté"),
            "erreur inattendue : {err}"
        );
    }
}
