//! Datainnhenting. Hver datakilde har sin egen collector:
//!
//! | Collector     | Kilde                                   | Hva lagres                     |
//! |---------------|-----------------------------------------|--------------------------------|
//! | `osm`         | OpenStreetMap / Overpass API            | Kaféer (navn, posisjon, nettside) |
//! | `google`      | Google Places API (valgfri)             | Kun place_id-kobling           |
//! | `website`     | Kaféenes egne nettsider/menyer          | Priser (status `source`)       |
//! | `submissions` | Brukerinnsendte priser (vedlikehold)    | Utløp av gamle innsendinger    |

pub mod google;
pub mod http;
pub mod osm;
pub mod website;

use crate::database;
use crate::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectorKind {
    Osm,
    Google,
    Website,
    Submissions,
}

impl CollectorKind {
    pub const ALL: [CollectorKind; 4] = [Self::Osm, Self::Google, Self::Website, Self::Submissions];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Osm => "osm",
            Self::Google => "google",
            Self::Website => "website",
            Self::Submissions => "submissions",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }
}

#[derive(Debug, Default, Clone)]
pub struct CollectorOutcome {
    pub found: i32,
    pub saved: i32,
    pub partial: bool,
    pub message: Option<String>,
}

impl CollectorOutcome {
    pub fn skipped(reason: &str) -> Self {
        Self { message: Some(format!("hoppet over: {reason}")), ..Default::default() }
    }

    fn status(&self) -> &'static str {
        if self.message.as_deref().is_some_and(|m| m.starts_with("hoppet over")) {
            "skipped"
        } else if self.partial {
            "partial"
        } else {
            "ok"
        }
    }
}

/// Vedlikehold av brukerinnsendinger: avviser ventende innsendinger eldre enn 60 dager.
async fn maintain_submissions(state: &AppState) -> anyhow::Result<CollectorOutcome> {
    let expired = database::submissions::expire_pending(&state.pool, 60).await?;
    Ok(CollectorOutcome {
        found: expired as i32,
        saved: expired as i32,
        partial: false,
        message: Some(format!("{expired} gamle innsendinger avvist")),
    })
}

/// Guard som fjerner collectoren fra «kjører nå»-settet når den droppes.
struct RunningGuard<'a> {
    state: &'a AppState,
    name: &'static str,
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut set) = self.state.running.lock() {
            set.remove(self.name);
        }
    }
}

/// Kjører en collector, logger resultatet i `collector_runs` og tømmer API-cachen.
/// Overlappende kjøringer av samme collector hoppes over.
pub async fn run(state: &AppState, kind: CollectorKind) -> anyhow::Result<CollectorOutcome> {
    let name = kind.name();
    {
        let mut set = state.running.lock().map_err(|_| anyhow::anyhow!("låsen er forgiftet"))?;
        if !set.insert(name) {
            tracing::info!(collector = name, "kjører allerede – hopper over");
            return Ok(CollectorOutcome::skipped("kjører allerede"));
        }
    }
    let _guard = RunningGuard { state, name };

    let run_id = database::runs::start(&state.pool, name).await?;
    let started = std::time::Instant::now();
    tracing::info!(collector = name, "starter datainnhenting");

    let result = match kind {
        CollectorKind::Osm => osm::collect(state).await,
        CollectorKind::Google => google::collect(state).await,
        CollectorKind::Website => website::collect(state).await,
        CollectorKind::Submissions => maintain_submissions(state).await,
    };

    match &result {
        Ok(o) => {
            database::runs::finish(&state.pool, run_id, o.status(), o.found, o.saved, o.message.as_deref()).await?;
            tracing::info!(collector = name, found = o.found, saved = o.saved, status = o.status(),
                elapsed_ms = started.elapsed().as_millis() as u64, message = ?o.message, "datainnhenting ferdig");
            if o.saved > 0 {
                state.invalidate_cache();
            }
        }
        Err(e) => {
            let msg = format!("{e:#}");
            database::runs::finish(&state.pool, run_id, "failed", 0, 0, Some(&msg)).await?;
            tracing::error!(collector = name, error = %msg, "datainnhenting feilet");
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_roundtrip() {
        for k in CollectorKind::ALL {
            assert_eq!(CollectorKind::parse(k.name()), Some(k));
        }
        assert_eq!(CollectorKind::parse("nope"), None);
    }

    #[test]
    fn outcome_status() {
        assert_eq!(CollectorOutcome::skipped("x").status(), "skipped");
        assert_eq!(CollectorOutcome { partial: true, ..Default::default() }.status(), "partial");
        assert_eq!(CollectorOutcome::default().status(), "ok");
    }
}
