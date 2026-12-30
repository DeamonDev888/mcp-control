//! État des moteurs d'IA pour la vue d'ensemble, sans jamais l'attendre : chaque sonde
//! lance un CLI (jusqu'à plusieurs secondes) et leurs caches expirent souvent.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Délai laissé aux sondes déjà en cache pour répondre dans l'appel en cours.
const GRACE: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Slot {
    last: Option<Value>,
    running: bool,
}

/// Nom du moteur et sa sonde.
pub(super) type Probe = (&'static str, fn() -> Value);

type Slots = (Mutex<HashMap<&'static str, Slot>>, Condvar);

fn slots() -> &'static Slots {
    static SLOTS: OnceLock<Slots> = OnceLock::new();
    SLOTS.get_or_init(Default::default)
}

/// Remet la place d'une sonde à disposition, même si elle panique.
struct Finish {
    name: &'static str,
    value: Option<Value>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        let (map, done) = slots();
        let mut g = map.lock().unwrap_or_else(|p| p.into_inner());
        let slot = g.entry(self.name).or_default();
        slot.running = false;
        if self.value.is_some() {
            slot.last = self.value.take();
        }
        done.notify_all();
    }
}

/// Lance toutes les sondes en parallèle et rend, pour chacune, sa valeur si elle arrive
/// dans le délai, sinon la dernière connue marquée `probing` (l'interface rappelle alors).
pub(super) fn snapshot(probes: &[Probe]) -> HashMap<&'static str, Value> {
    let (map, done) = slots();
    let deadline = Instant::now() + GRACE;
    for &(name, probe) in probes {
        {
            let mut g = map.lock().unwrap_or_else(|p| p.into_inner());
            let slot = g.entry(name).or_default();
            if slot.running {
                continue;
            }
            slot.running = true;
        }
        let task = move || {
            let mut end = Finish { name, value: None };
            end.value = Some(probe());
        };
        if std::thread::Builder::new()
            .name(format!("sonde-{name}"))
            .spawn(task)
            .is_err()
        {
            drop(Finish { name, value: None });
        }
    }
    let mut g = map.lock().unwrap_or_else(|p| p.into_inner());
    while probes.iter().any(|(n, _)| g[n].running) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        g = done
            .wait_timeout(g, left)
            .unwrap_or_else(|p| p.into_inner())
            .0;
    }
    probes
        .iter()
        .map(|(n, _)| {
            let slot = &g[n];
            let mut v = slot.last.clone().unwrap_or_else(|| json!({}));
            if slot.running {
                v["probing"] = json!(true);
            }
            (*n, v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn une_sonde_lente_ne_bloque_pas_et_n_est_lancee_qu_une_fois() {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        fn lente() -> Value {
            RUNS.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(1500));
            json!({"version": "2"})
        }
        fn vive() -> Value {
            json!({"version": "1"})
        }
        let probes: &[Probe] = &[("t-lente", lente), ("t-vive", vive)];
        let t = Instant::now();
        let v = snapshot(probes);
        assert!(
            t.elapsed() < Duration::from_millis(1200),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(v["t-vive"], json!({"version": "1"}));
        assert_eq!(v["t-lente"], json!({"probing": true}));
        snapshot(probes);
        assert_eq!(RUNS.load(Ordering::SeqCst), 1, "sonde relancée en double");
        std::thread::sleep(Duration::from_millis(1800));
        // Terminée : sa valeur est servie, même pendant la sonde suivante.
        assert_eq!(snapshot(probes)["t-lente"]["version"], "2");
    }

    #[test]
    fn une_sonde_qui_panique_libere_sa_place() {
        fn casse() -> Value {
            panic!("sonde de test")
        }
        let probes: &[Probe] = &[("t-casse", casse)];
        assert_eq!(snapshot(probes)["t-casse"], json!({}));
        assert_eq!(snapshot(probes)["t-casse"], json!({}));
    }
}
