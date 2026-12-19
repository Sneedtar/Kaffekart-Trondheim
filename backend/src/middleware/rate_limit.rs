//! Token bucket-basert rate limiting per IP, med strengere grense for
//! skriveoperasjoner (innsending og rapportering).

use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::config::RateLimitConfig;
use crate::errors::AppError;
use crate::middleware::client_ip::client_ip_from_parts;
use crate::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Read,
    Write,
}

#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last: Instant,
}

pub struct RateLimiter {
    /// (kapasitet, påfylling per sekund)
    read: (f64, f64),
    write: (f64, f64),
    buckets: Mutex<HashMap<(String, Class), Bucket>>,
}

impl RateLimiter {
    pub fn new(cfg: &RateLimitConfig) -> Self {
        let read_cap = cfg.read_per_minute.max(1) as f64;
        let write_cap = cfg.write_per_hour.max(1) as f64;
        Self {
            read: (read_cap, read_cap / 60.0),
            write: (write_cap, write_cap / 3600.0),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Returnerer `Err(sekunder_til_neste_token)` hvis grensen er nådd.
    pub fn check(&self, key: &str, class: Class) -> Result<(), u64> {
        let (cap, refill) = match class {
            Class::Read => self.read,
            Class::Write => self.write,
        };
        let now = Instant::now();
        let Ok(mut map) = self.buckets.lock() else { return Ok(()) };

        if map.len() > 50_000 {
            map.retain(|_, b| now.duration_since(b.last) < Duration::from_secs(3600));
        }

        let b = map.entry((key.to_string(), class)).or_insert(Bucket { tokens: cap, last: now });
        let elapsed = now.duration_since(b.last).as_secs_f64();
        b.tokens = (b.tokens + elapsed * refill).min(cap);
        b.last = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            Ok(())
        } else {
            Err(((1.0 - b.tokens) / refill).ceil().max(1.0) as u64)
        }
    }
}

fn classify(method: &Method, path: &str) -> Class {
    if method == Method::POST && (path.starts_with("/api/prices/submit") || path.starts_with("/api/prices/report")) {
        Class::Write
    } else {
        Class::Read
    }
}

pub async fn rate_limit(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let (parts, body) = req.into_parts();
    let ip = client_ip_from_parts(&parts, state.config.trust_proxy);
    let class = classify(&parts.method, parts.uri.path());

    if parts.uri.path() != "/api/health" {
        if let Err(retry_after_secs) = state.limiter.check(&ip, class) {
            tracing::warn!(%ip, ?class, "rate limit nådd");
            return AppError::RateLimited { retry_after_secs }.into_response();
        }
    }
    next.run(Request::from_parts(parts, body)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_limit_and_separate_classes() {
        let rl = RateLimiter::new(&RateLimitConfig { read_per_minute: 3, write_per_hour: 1 });
        assert!(rl.check("a", Class::Read).is_ok());
        assert!(rl.check("a", Class::Read).is_ok());
        assert!(rl.check("a", Class::Read).is_ok());
        assert!(rl.check("a", Class::Read).is_err());
        assert!(rl.check("b", Class::Read).is_ok());
        assert!(rl.check("a", Class::Write).is_ok());
        let retry = rl.check("a", Class::Write).unwrap_err();
        assert!(retry > 3000, "skal vente nesten en time, fikk {retry}");
    }

    #[test]
    fn classifies_requests() {
        assert_eq!(classify(&Method::POST, "/api/prices/submit"), Class::Write);
        assert_eq!(classify(&Method::POST, "/api/prices/report"), Class::Write);
        assert_eq!(classify(&Method::GET, "/api/prices"), Class::Read);
    }
}
