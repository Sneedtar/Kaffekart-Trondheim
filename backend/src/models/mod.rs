//! Domene- og API-modeller.

use chrono::{DateTime, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub const COFFEE_TYPES: [&str; 6] =
    ["svart_kaffe", "filterkaffe", "espresso", "americano", "cappuccino", "caffe_latte"];

pub fn is_valid_coffee_type(code: &str) -> bool {
    COFFEE_TYPES.contains(&code)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Verified,
    Source,
    Community,
    Unverified,
    Disputed,
}

impl VerificationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Source => "source",
            Self::Community => "community",
            Self::Unverified => "unverified",
            Self::Disputed => "disputed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "verified" => Self::Verified,
            "source" => Self::Source,
            "community" => Self::Community,
            "unverified" => Self::Unverified,
            "disputed" => Self::Disputed,
            _ => return None,
        })
    }

    /// Høyere tall = mer pålitelig. Brukes for å avgjøre om en ny pris får
    /// overskrive en eksisterende.
    pub fn trust_level(&self) -> u8 {
        match self {
            Self::Verified => 4,
            Self::Source => 3,
            Self::Community => 2,
            Self::Unverified => 1,
            Self::Disputed => 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CoffeeType {
    pub code: String,
    pub name: String,
    pub description: String,
    pub typical_size_ml: Option<i32>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Cafe {
    pub id: i64,
    pub name: String,
    pub address: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub website: Option<String>,
    pub neighborhood: Option<String>,
    pub opening_hours: Option<String>,
    pub osm_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Kafé i listevisning med billigste registrerte pris.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CafeSummary {
    pub id: i64,
    pub name: String,
    pub address: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub website: Option<String>,
    pub neighborhood: Option<String>,
    pub price_count: i64,
    #[serde(with = "rust_decimal::serde::float_option")]
    pub cheapest_price_nok: Option<Decimal>,
    pub cheapest_coffee_type: Option<String>,
    pub distance_m: Option<f64>,
}

/// Pris med kafé-informasjon, slik den returneres fra API-et.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PriceView {
    pub id: i64,
    pub cafe_id: i64,
    pub cafe_name: String,
    pub cafe_address: Option<String>,
    pub neighborhood: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub coffee_type: String,
    pub coffee_type_name: String,
    #[serde(with = "rust_decimal::serde::float")]
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    #[sqlx(default)]
    pub price_per_100ml: Option<f64>,
    pub source: String,
    pub source_url: Option<String>,
    pub verification_status: String,
    pub report_count: i32,
    pub last_updated: DateTime<Utc>,
    pub distance_m: Option<f64>,
}

impl PriceView {
    pub fn with_unit_price(mut self) -> Self {
        self.price_per_100ml = price_per_100ml(self.price_nok, self.size_ml);
        self
    }
}

/// Pris per 100 ml, avrundet til to desimaler.
pub fn price_per_100ml(price: Decimal, size_ml: Option<i32>) -> Option<f64> {
    let size = size_ml.filter(|s| *s > 0)?;
    let p = price.to_f64()?;
    Some(((p / size as f64) * 100.0 * 100.0).round() / 100.0)
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PriceHistoryPoint {
    pub cafe_id: i64,
    pub coffee_type: String,
    #[serde(with = "rust_decimal::serde::float")]
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    pub source: String,
    pub recorded_at: DateTime<Utc>,
}

/// Aggregert prisutvikling (snitt/min per dag) for en kaffetype i hele byen.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CityPricePoint {
    pub day: chrono::NaiveDate,
    #[serde(with = "rust_decimal::serde::float")]
    pub avg_price_nok: Decimal,
    #[serde(with = "rust_decimal::serde::float")]
    pub min_price_nok: Decimal,
    pub samples: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SubmitPriceRequest {
    pub cafe_id: i64,
    pub coffee_type: String,
    pub price_nok: f64,
    pub size_ml: Option<i32>,
    /// Valgfri lenke til meny eller bilde som dokumenterer prisen.
    pub source_url: Option<String>,
    pub note: Option<String>,
    /// Honeypot-felt. Skal være tomt – fylles bare ut av roboter.
    #[serde(default)]
    pub website: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubmitPriceResponse {
    pub submission_id: i64,
    pub status: String,
    /// Hva som skjedde med prisen: `published_unverified`, `published_community`,
    /// `pending_review` eller `duplicate`.
    pub outcome: String,
    pub message: String,
    pub price_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReportPriceRequest {
    pub price_id: i64,
    pub reason: String,
    pub comment: Option<String>,
    pub suggested_price_nok: Option<f64>,
}

pub const REPORT_REASONS: [&str; 5] =
    ["wrong_price", "wrong_size", "not_available", "cafe_closed", "other"];

#[derive(Debug, Clone, Serialize)]
pub struct ReportPriceResponse {
    pub report_id: i64,
    pub price_status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Submission {
    pub id: i64,
    pub cafe_id: i64,
    pub cafe_name: String,
    pub coffee_type: String,
    #[serde(with = "rust_decimal::serde::float")]
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    pub source: String,
    pub note: Option<String>,
    pub status: String,
    pub submitted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CollectorRun {
    pub collector: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub status: String,
    pub items_found: i32,
    pub items_saved: i32,
    pub message: Option<String>,
}

/// En kafé funnet av en collector, før den lagres.
#[derive(Debug, Clone, PartialEq)]
pub struct CafeCandidate {
    pub name: String,
    pub address: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub website: Option<String>,
    pub opening_hours: Option<String>,
    pub osm_id: Option<String>,
}

/// En pris funnet av en collector, før den lagres.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceCandidate {
    pub coffee_type: &'static str,
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    pub source_url: String,
    /// Linjen prisen ble hentet fra (for logging/feilsøking).
    pub context: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_price_is_computed_and_rounded() {
        assert_eq!(price_per_100ml(Decimal::new(45, 0), Some(300)), Some(15.0));
        assert_eq!(price_per_100ml(Decimal::new(52, 0), Some(240)), Some(21.67));
        assert_eq!(price_per_100ml(Decimal::new(52, 0), None), None);
        assert_eq!(price_per_100ml(Decimal::new(52, 0), Some(0)), None);
    }

    #[test]
    fn status_roundtrip_and_trust_order() {
        for s in ["verified", "source", "community", "unverified", "disputed"] {
            assert_eq!(VerificationStatus::parse(s).map(|v| v.as_str()), Some(s));
        }
        assert!(VerificationStatus::Source.trust_level() > VerificationStatus::Unverified.trust_level());
        assert!(VerificationStatus::parse("bogus").is_none());
    }
}
