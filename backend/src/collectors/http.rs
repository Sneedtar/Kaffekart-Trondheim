//! HTTP-klient for collectors: rate limiting per vert, retry med exponential
//! backoff, respekt for robots.txt (inkl. Crawl-delay) og caching av svar.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, RETRY_AFTER};
use reqwest::{RequestBuilder, StatusCode};
use tokio::sync::Mutex;
use url::Url;

use crate::config::CollectorConfig;
use crate::services::cache::TtlCache;
use crate::services::robots::Robots;

const MAX_BODY_BYTES: usize = 3 * 1024 * 1024;
const MAX_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("blokkert av robots.txt: {0}")]
    Disallowed(String),
    #[error("HTTP-status {0}")]
    Status(u16),
    #[error("nettverksfeil: {0}")]
    Network(String),
    #[error("svaret er for stort")]
    TooLarge,
    #[error("ugyldig URL: {0}")]
    InvalidUrl(String),
}

impl FetchError {
    fn is_retryable(&self) -> bool {
        match self {
            FetchError::Network(_) => true,
            FetchError::Status(s) => *s == 429 || (500..=599).contains(s),
            _ => false,
        }
    }
}

pub struct HttpClient {
    client: reqwest::Client,
    user_agent_token: String,
    per_host_delay: Duration,
    max_retries: u32,
    /// Neste tidspunkt det er lov å treffe hver vert.
    next_slot: Mutex<HashMap<String, Instant>>,
    robots: TtlCache<String, Arc<Robots>>,
    responses: TtlCache<String, Arc<String>>,
}

/// Exponential backoff med jitter: 0,5 s, 1 s, 2 s, 4 s … (maks 30 s).
pub fn backoff_delay(attempt: u32) -> Duration {
    let base = Duration::from_millis(500).saturating_mul(2u32.saturating_pow(attempt));
    let jitter = Duration::from_millis(rand::random::<u64>() % 250);
    base.min(MAX_BACKOFF) + jitter
}

impl HttpClient {
    pub fn new(cfg: &CollectorConfig) -> anyhow::Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.5"));
        headers.insert("accept-language", HeaderValue::from_static("nb-NO,nb;q=0.9,no;q=0.8,en;q=0.5"));
        let client = reqwest::Client::builder()
            .user_agent(&cfg.user_agent)
            .default_headers(headers)
            .timeout(cfg.http_timeout)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(5))
            .gzip(true)
            .build()?;
        let token = cfg.user_agent.split('/').next().unwrap_or("KaffekartTrondheim").to_string();
        Ok(Self {
            client,
            user_agent_token: token,
            per_host_delay: cfg.per_host_delay,
            max_retries: cfg.max_retries,
            next_slot: Mutex::new(HashMap::new()),
            robots: TtlCache::new(Duration::from_secs(6 * 3600), 2000),
            responses: TtlCache::new(Duration::from_secs(3600), 500),
        })
    }

    pub fn raw(&self) -> &reqwest::Client {
        &self.client
    }

    /// Venter til det er lov å sende en ny forespørsel til verten.
    async fn wait_for_slot(&self, host: &str, delay: Duration) {
        let wait = {
            let mut slots = self.next_slot.lock().await;
            let now = Instant::now();
            let slot = slots.get(host).copied().filter(|t| *t > now).unwrap_or(now);
            slots.insert(host.to_string(), slot + delay);
            slot.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    /// Sender en forespørsel med rate limiting og retry. `build` kalles på nytt
    /// for hvert forsøk.
    pub async fn send<F>(&self, host: &str, delay: Duration, build: F) -> Result<(StatusCode, String), FetchError>
    where
        F: Fn() -> RequestBuilder,
    {
        let mut attempt = 0;
        loop {
            self.wait_for_slot(host, delay).await;
            let result = self.send_once(build()).await;
            match result {
                Ok((status, body, _)) if status.is_success() => return Ok((status, body)),
                Ok((status, _, retry_after)) => {
                    let err = FetchError::Status(status.as_u16());
                    if !err.is_retryable() || attempt >= self.max_retries {
                        return Err(err);
                    }
                    let wait = retry_after.unwrap_or_else(|| backoff_delay(attempt));
                    tracing::debug!(host, %status, attempt, ?wait, "prøver igjen");
                    tokio::time::sleep(wait).await;
                }
                Err(err) => {
                    if !err.is_retryable() || attempt >= self.max_retries {
                        return Err(err);
                    }
                    let wait = backoff_delay(attempt);
                    tracing::debug!(host, error = %err, attempt, ?wait, "nettverksfeil, prøver igjen");
                    tokio::time::sleep(wait).await;
                }
            }
            attempt += 1;
        }
    }

    async fn send_once(&self, req: RequestBuilder) -> Result<(StatusCode, String, Option<Duration>), FetchError> {
        let resp = req.send().await.map_err(|e| FetchError::Network(e.to_string()))?;
        let status = resp.status();
        let retry_after = resp
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|s| Duration::from_secs(s.min(120)));
        if resp.content_length().is_some_and(|l| l as usize > MAX_BODY_BYTES) {
            return Err(FetchError::TooLarge);
        }
        let bytes = resp.bytes().await.map_err(|e| FetchError::Network(e.to_string()))?;
        if bytes.len() > MAX_BODY_BYTES {
            return Err(FetchError::TooLarge);
        }
        Ok((status, String::from_utf8_lossy(&bytes).into_owned(), retry_after))
    }

    async fn robots_for(&self, url: &Url) -> Arc<Robots> {
        let origin = url.origin().ascii_serialization();
        if let Some(r) = self.robots.get(&origin) {
            return r;
        }
        let host = url.host_str().unwrap_or_default().to_string();
        let robots_url = format!("{origin}/robots.txt");
        let robots = match self.send_once(self.client.get(&robots_url)).await {
            Ok((s, body, _)) if s.is_success() => Robots::parse(&body, &self.user_agent_token),
            // Ingen robots.txt betyr at alt er tillatt.
            Ok((s, _, _)) if s == StatusCode::NOT_FOUND || s == StatusCode::GONE => Robots::allow_all(),
            // 401/403/5xx/nettverksfeil: vær konservativ og la være.
            Ok((s, _, _)) => {
                tracing::info!(%host, status = %s, "robots.txt utilgjengelig – hopper over verten");
                Robots::deny_all()
            }
            Err(e) => {
                tracing::info!(%host, error = %e, "kunne ikke hente robots.txt – hopper over verten");
                Robots::deny_all()
            }
        };
        let robots = Arc::new(robots);
        self.robots.insert(origin, robots.clone());
        robots
    }

    /// Henter en side som tekst. Sjekker robots.txt og bruker cache.
    pub async fn get_page(&self, url: &Url) -> Result<Arc<String>, FetchError> {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(FetchError::InvalidUrl(url.to_string()));
        }
        let key = url.to_string();
        if let Some(body) = self.responses.get(&key) {
            return Ok(body);
        }
        let robots = self.robots_for(url).await;
        let path_and_query = match url.query() {
            Some(q) => format!("{}?{}", url.path(), q),
            None => url.path().to_string(),
        };
        if !robots.is_allowed(&path_and_query) {
            return Err(FetchError::Disallowed(key));
        }
        let host = url.host_str().unwrap_or_default().to_string();
        let delay = robots.crawl_delay.map(|d| d.max(self.per_host_delay)).unwrap_or(self.per_host_delay);
        let u = url.clone();
        let (_, body) = self.send(&host, delay, || self.client.get(u.clone())).await?;
        let body = Arc::new(body);
        self.responses.insert(key, body.clone());
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        let d0 = backoff_delay(0);
        let d3 = backoff_delay(3);
        let d20 = backoff_delay(20);
        assert!(d0 >= Duration::from_millis(500) && d0 < Duration::from_millis(750));
        assert!(d3 >= Duration::from_millis(4000) && d3 < Duration::from_millis(4250));
        assert!(d20 <= MAX_BACKOFF + Duration::from_millis(250));
    }

    #[test]
    fn retryable_errors() {
        assert!(FetchError::Status(503).is_retryable());
        assert!(FetchError::Status(429).is_retryable());
        assert!(!FetchError::Status(404).is_retryable());
        assert!(!FetchError::Disallowed("x".into()).is_retryable());
    }
}
