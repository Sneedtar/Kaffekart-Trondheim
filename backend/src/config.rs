//! Konfigurasjon lest fra miljøvariabler. Hemmeligheter skal aldri hardkodes.

use std::env;
use std::net::SocketAddr;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub cors_origins: Vec<String>,
    /// Stol på `X-Forwarded-For` (sett til true bak reverse proxy / Next.js).
    pub trust_proxy: bool,
    /// Salt for hashing av IP-adresser i innsendinger og rapporter.
    pub submission_salt: String,
    /// Token for moderator-endepunkter. `None` deaktiverer dem.
    pub admin_token: Option<String>,
    pub google_places_api_key: Option<String>,
    pub collectors: CollectorConfig,
    pub rate_limit: RateLimitConfig,
}

#[derive(Clone, Debug)]
pub struct CollectorConfig {
    pub enabled: bool,
    pub user_agent: String,
    pub overpass_url: String,
    /// Bounding box: (sør, vest, nord, øst)
    pub bbox: (f64, f64, f64, f64),
    pub osm_interval: Duration,
    pub website_interval: Duration,
    pub submissions_interval: Duration,
    pub max_concurrency: usize,
    /// Minste tid mellom to forespørsler til samme vert.
    pub per_host_delay: Duration,
    pub max_retries: u32,
    pub http_timeout: Duration,
    pub max_pages_per_site: usize,
}

#[derive(Clone, Debug)]
pub struct RateLimitConfig {
    /// Lese-forespørsler per minutt per IP.
    pub read_per_minute: u32,
    /// Skrive-forespørsler (innsending/rapport) per time per IP.
    pub write_per_hour: u32,
}

fn var(key: &str) -> Option<String> {
    env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn var_or<T: std::str::FromStr>(key: &str, default: T) -> T {
    var(key).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn bool_var(key: &str, default: bool) -> bool {
    var(key)
        .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(default)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = var("DATABASE_URL")
            .ok_or_else(|| anyhow::anyhow!("DATABASE_URL må være satt"))?;

        let host = var("HOST").unwrap_or_else(|| "0.0.0.0".into());
        let port: u16 = var_or("PORT", 8080);
        let bind_addr: SocketAddr = format!("{host}:{port}").parse()?;

        let submission_salt = match var("SUBMISSION_SALT") {
            Some(s) => s,
            None => {
                tracing::warn!("SUBMISSION_SALT er ikke satt – bruker tilfeldig salt (hasher endres ved omstart)");
                let n: u128 = rand::random();
                format!("{n:032x}")
            }
        };

        let cors_origins = var("CORS_ORIGINS")
            .unwrap_or_else(|| "http://localhost:3000".into())
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let bbox = var("COLLECTOR_BBOX")
            .and_then(|s| {
                let p: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (p.len() == 4).then(|| (p[0], p[1], p[2], p[3]))
            })
            // Trondheim: Byåsen i sørvest til Lade/Lademoen i nordøst
            .unwrap_or((63.380, 10.300, 63.450, 10.480));

        Ok(Self {
            database_url,
            bind_addr,
            cors_origins,
            trust_proxy: bool_var("TRUST_PROXY", false),
            submission_salt,
            admin_token: var("ADMIN_TOKEN"),
            google_places_api_key: var("GOOGLE_PLACES_API_KEY"),
            collectors: CollectorConfig {
                enabled: bool_var("COLLECTORS_ENABLED", true),
                user_agent: var("COLLECTOR_USER_AGENT").unwrap_or_else(|| {
                    "KaffekartTrondheim/0.1 (+https://github.com/kaffekart; prisinnhenting for ikke-kommersiell kaffeoversikt)".into()
                }),
                overpass_url: var("OVERPASS_URL")
                    .unwrap_or_else(|| "https://overpass-api.de/api/interpreter".into()),
                bbox,
                osm_interval: Duration::from_secs(var_or("OSM_INTERVAL_HOURS", 24u64) * 3600),
                website_interval: Duration::from_secs(var_or("WEBSITE_INTERVAL_HOURS", 24u64) * 3600),
                submissions_interval: Duration::from_secs(var_or("SUBMISSIONS_INTERVAL_MINUTES", 10u64) * 60),
                max_concurrency: var_or("COLLECTOR_CONCURRENCY", 4usize).clamp(1, 16),
                per_host_delay: Duration::from_millis(var_or("COLLECTOR_PER_HOST_DELAY_MS", 2000u64)),
                max_retries: var_or("COLLECTOR_MAX_RETRIES", 3u32).min(8),
                http_timeout: Duration::from_secs(var_or("COLLECTOR_TIMEOUT_SECS", 20u64)),
                max_pages_per_site: var_or("COLLECTOR_MAX_PAGES_PER_SITE", 4usize).clamp(1, 10),
            },
            rate_limit: RateLimitConfig {
                read_per_minute: var_or("RATE_LIMIT_READ_PER_MINUTE", 120u32),
                write_per_hour: var_or("RATE_LIMIT_WRITE_PER_HOUR", 20u32),
            },
        })
    }

    /// Konfigurasjon for tester (ingen nettverk, ingen collectors).
    pub fn for_tests(database_url: String) -> Self {
        Self {
            database_url,
            bind_addr: "127.0.0.1:0".parse().expect("gyldig adresse"),
            cors_origins: vec!["http://localhost:3000".into()],
            trust_proxy: true,
            submission_salt: "test-salt".into(),
            admin_token: Some("test-admin".into()),
            google_places_api_key: None,
            collectors: CollectorConfig {
                enabled: false,
                user_agent: "KaffekartTest/0.1".into(),
                overpass_url: "http://127.0.0.1:9/".into(),
                bbox: (63.380, 10.300, 63.450, 10.480),
                osm_interval: Duration::from_secs(3600),
                website_interval: Duration::from_secs(3600),
                submissions_interval: Duration::from_secs(600),
                max_concurrency: 2,
                per_host_delay: Duration::from_millis(0),
                max_retries: 0,
                http_timeout: Duration::from_secs(2),
                max_pages_per_site: 2,
            },
            rate_limit: RateLimitConfig { read_per_minute: 10_000, write_per_hour: 10_000 },
        }
    }
}
