//! Planlagte oppdateringer.
//!
//! Én løkke sjekker hvert `TICK` om hver collector er «forfalt»:
//! - siste vellykkede kjøring er eldre enn collectorens intervall, og
//! - siste forsøk (vellykket eller ikke) er eldre enn `RETRY_AFTER_FAILURE`.
//!
//! Rekkefølgen er OSM → Google → nettsider, slik at nye kaféer og nettadresser
//! er på plass før menyene leses. Ved omstart kjøres ingenting som ikke er
//! forfalt, så kildene ikke hamres.

use std::time::Duration;
use tokio::task::JoinHandle;

use crate::collectors::{self, CollectorKind};
use crate::database;
use crate::AppState;

const TICK: Duration = Duration::from_secs(5 * 60);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(30 * 60);

/// Ren beslutningsfunksjon (testbar): skal collectoren kjøres nå?
pub fn is_due(last_success_age: Option<u64>, last_attempt_age: Option<u64>, interval: Duration) -> bool {
    let success_stale = last_success_age.map(|a| a >= interval.as_secs()).unwrap_or(true);
    let may_retry = last_attempt_age
        .map(|a| a >= RETRY_AFTER_FAILURE.as_secs().min(interval.as_secs()))
        .unwrap_or(true);
    success_stale && may_retry
}

async fn due(state: &AppState, kind: CollectorKind, interval: Duration) -> bool {
    let name = kind.name();
    let success = database::runs::last_success_age_secs(&state.pool, name).await;
    let attempt = database::runs::last_attempt_age_secs(&state.pool, name).await;
    match (success, attempt) {
        (Ok(s), Ok(a)) => is_due(s.map(|v| v.max(0) as u64), a.map(|v| v.max(0) as u64), interval),
        (Err(e), _) | (_, Err(e)) => {
            tracing::warn!(error = %e, collector = name, "kunne ikke lese collector-historikk");
            false
        }
    }
}

/// Starter planleggeren. Returnerer håndtaket slik at den kan avbrytes.
pub fn start(state: &AppState) -> JoinHandle<()> {
    let cfg = state.config.collectors.clone();
    let mut plan: Vec<(CollectorKind, Duration)> = Vec::new();
    if cfg.enabled {
        plan.push((CollectorKind::Osm, cfg.osm_interval));
        if state.config.google_places_api_key.is_some() {
            plan.push((CollectorKind::Google, cfg.osm_interval));
        }
        plan.push((CollectorKind::Website, cfg.website_interval));
    } else {
        tracing::info!("collectors er deaktivert (COLLECTORS_ENABLED=false) – kun vedlikehold kjører");
    }
    plan.push((CollectorKind::Submissions, cfg.submissions_interval));

    let state = state.clone();
    tokio::spawn(async move {
        let tick = TICK.min(cfg.submissions_interval).max(Duration::from_secs(30));
        let mut ticker = tokio::time::interval(tick);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            for (kind, interval) in &plan {
                if due(&state, *kind, *interval).await {
                    let _ = collectors::run(&state, *kind).await;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(86_400);

    #[test]
    fn due_logic() {
        // Aldri kjørt
        assert!(is_due(None, None, DAY));
        // Vellykket for en time siden
        assert!(!is_due(Some(3600), Some(3600), DAY));
        // Vellykket for to døgn siden, siste forsøk feilet for 10 min siden -> vent
        assert!(!is_due(Some(2 * 86_400), Some(600), DAY));
        // ... og etter 31 min -> prøv igjen
        assert!(is_due(Some(2 * 86_400), Some(31 * 60), DAY));
        // Aldri lyktes, feilet for 5 min siden -> vent
        assert!(!is_due(None, Some(300), DAY));
        // Kort intervall (10 min) begrenser ventetiden etter feil
        assert!(is_due(Some(700), Some(650), Duration::from_secs(600)));
    }
}
