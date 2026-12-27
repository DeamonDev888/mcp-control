use super::*;

pub(super) fn do_scan(state: &Arc<AppState>, req: &Value) -> Value {
    let range = match (
        req.get("from").and_then(|x| x.as_u64()),
        req.get("to").and_then(|x| x.as_u64()),
    ) {
        (Some(a), Some(b)) if (1..=65535).contains(&a) && (1..=65535).contains(&b) && a <= b => {
            Some((a as u16, b as u16))
        }
        _ => None,
    };
    // (lot 3, audit 03 constat 10) plage plafonnée : au-delà du plafond,
    // refus CLAIR (le scan synchrone figeait le handler des heures sur
    // une plage large). scan_ports tronque défensivement les plages
    // issues des réglages (scan_from/scan_to hors plafond).
    if let Some((a, b)) = range {
        if (b - a + 1) as usize > SCAN_MAX_PORTS {
            return json!({
                "ok": false,
                "error": format!(
                    "plage trop large : {} ports demandés (max {}) — resserrez from..to",
                    b - a + 1,
                    SCAN_MAX_PORTS
                )
            });
        }
    }
    let found = scan_ports(state, range);
    json!({"ok": true, "found": found})
}

pub(super) fn do_scan_network(state: &Arc<AppState>, req: &Value) -> Value {
    let range = match (
        req.get("from").and_then(|x| x.as_u64()),
        req.get("to").and_then(|x| x.as_u64()),
    ) {
        (Some(a), Some(b)) if (1..=65535).contains(&a) && (1..=65535).contains(&b) && a <= b => {
            Some((a as u16, b as u16))
        }
        _ => None,
    };
    let st = state.clone();
    std::thread::spawn(move || scan_network(&st, range));
    json!({"ok": true, "started": true, "note": "scan asynchrone — voir le journal pour les détections"})
}
