//! Kaffekart Trondheim – backend.
//!
//! Moduler:
//! - `api`: REST-endepunkter (Axum)
//! - `collectors`: datainnhenting (OSM, Google Places, nettsider)
//! - `database`: PostgreSQL via SQLx
//! - `services`: forretningslogikk og hjelpefunksjoner
//! - `scheduler`: planlagte oppdateringer
//! - `middleware`: rate limiting og klient-IP

pub mod api;
pub mod collectors;
pub mod config;
pub mod database;
pub mod errors;
pub mod middleware;
pub mod models;
pub mod scheduler;
pub mod services;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sqlx::PgPool;

use crate::collectors::http::HttpClient;
use crate::config::Config;
use crate::middleware::rate_limit::RateLimiter;
use crate::services::cache::TtlCache;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    /// Cache for lesetunge API-svar. Tømmes ved alle skriveoperasjoner.
    pub cache: Arc<TtlCache<String, serde_json::Value>>,
    pub http: Arc<HttpClient>,
    pub limiter: Arc<RateLimiter>,
    /// Collectors som kjører nå (hindrer overlappende kjøringer).
    pub running: Arc<Mutex<HashSet<&'static str>>>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> anyhow::Result<Self> {
        let http = HttpClient::new(&config.collectors)?;
        let limiter = RateLimiter::new(&config.rate_limit);
        Ok(Self {
            pool,
            config: Arc::new(config),
            cache: Arc::new(TtlCache::new(Duration::from_secs(30), 1000)),
            http: Arc::new(http),
            limiter: Arc::new(limiter),
            running: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    pub fn invalidate_cache(&self) {
        self.cache.clear();
    }
}
