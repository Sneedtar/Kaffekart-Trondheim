//! Forretningslogikk for priser: brukerinnsending, rapportering, moderering og
//! lagring av innsamlede priser med tillitsregler.

use chrono::Utc;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::database::{self, prices::NewPrice, submissions::NewSubmission};
use crate::errors::{AppError, AppResult, Validator};
use crate::models::*;
use crate::services::normalize;

/// Priser innenfor denne toleransen regnes som like (kroner).
pub const PRICE_TOLERANCE: Decimal = Decimal::from_parts(50, 0, 0, false, 2); // 0,50

/// En pris med høy tillit kan overskrives av lavere tillit hvis den er eldre enn dette.
pub const STALE_AFTER_DAYS: i64 = 180;

pub fn hash_identity(salt: &str, ip: &str) -> String {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update(b"|");
    h.update(ip.as_bytes());
    hex::encode(h.finalize())
}

fn to_price(v: f64) -> Option<Decimal> {
    Decimal::from_f64(v).map(|d| d.round_dp(2))
}

pub fn validate_source_url(url: &str) -> bool {
    url.len() <= 500
        && url::Url::parse(url).map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some()).unwrap_or(false)
}

pub fn validate_submission(req: &SubmitPriceRequest) -> AppResult<()> {
    let mut v = Validator::new();
    v.check(req.cafe_id > 0, "cafe_id", "Ugyldig kafé")
        .check(is_valid_coffee_type(&req.coffee_type), "coffee_type", "Ukjent kaffetype")
        .check(
            req.price_nok.is_finite() && (5.0..=200.0).contains(&req.price_nok),
            "price_nok",
            "Prisen må være mellom 5 og 200 kr",
        )
        .check(
            req.size_ml.map(|s| (20..=1000).contains(&s)).unwrap_or(true),
            "size_ml",
            "Størrelse må være mellom 20 og 1000 ml",
        )
        .check(
            req.note.as_ref().map(|n| n.chars().count() <= 500).unwrap_or(true),
            "note",
            "Kommentaren kan maks være 500 tegn",
        )
        .check(
            req.source_url.as_deref().map(validate_source_url).unwrap_or(true),
            "source_url",
            "Kildelenken må være en gyldig http(s)-adresse",
        );
    v.finish()
}

/// Bestemmer om en ny pris med `new_status` får overskrive en eksisterende.
pub fn may_overwrite(existing: Option<&database::prices::ExistingPrice>, new_status: VerificationStatus) -> bool {
    let Some(e) = existing else { return true };
    let old = VerificationStatus::parse(&e.verification_status).unwrap_or(VerificationStatus::Unverified);
    let stale = (Utc::now() - e.last_updated).num_days() > STALE_AFTER_DAYS;
    new_status.trust_level() >= old.trust_level() || stale
}

fn same_price(a: Decimal, b: Decimal) -> bool {
    (a - b).abs() <= PRICE_TOLERANCE
}

pub async fn submit(
    pool: &PgPool,
    salt: &str,
    client_ip: &str,
    req: SubmitPriceRequest,
) -> AppResult<SubmitPriceResponse> {
    validate_submission(&req)?;

    // Honeypot: svar som om alt gikk bra, men lagre ingenting.
    if req.website.as_deref().is_some_and(|w| !w.trim().is_empty()) {
        tracing::info!("honeypot utløst – innsending forkastet");
        return Ok(SubmitPriceResponse {
            submission_id: 0,
            status: "pending".into(),
            outcome: "pending_review".into(),
            message: "Takk! Prisen er mottatt.".into(),
            price_id: None,
        });
    }

    if !database::cafes::exists(pool, req.cafe_id).await? {
        return Err(AppError::NotFound("Fant ikke kaféen".into()));
    }

    let price = to_price(req.price_nok).ok_or_else(|| AppError::BadRequest("Ugyldig pris".into()))?;
    let submitter = hash_identity(salt, client_ip);
    let coffee_type = req.coffee_type.as_str();

    if database::submissions::recent_duplicate(pool, &submitter, req.cafe_id, coffee_type, req.size_ml).await? {
        return Err(AppError::Conflict(
            "Du har allerede sendt inn en pris for denne kaffen det siste døgnet".into(),
        ));
    }

    let source_url = req.source_url.as_deref().and_then(normalize::normalize_website);
    let note = req.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let submission_id = database::submissions::insert(
        pool,
        &NewSubmission {
            cafe_id: req.cafe_id,
            coffee_type,
            price_nok: price,
            size_ml: req.size_ml,
            source: source_url.as_deref().unwrap_or("user"),
            note,
            submitter_hash: &submitter,
        },
    )
    .await?;

    let matches = database::submissions::matching_from_others(
        pool, &submitter, req.cafe_id, coffee_type, req.size_ml, price, PRICE_TOLERANCE,
    )
    .await?;
    let new_status = if matches.is_empty() { VerificationStatus::Unverified } else { VerificationStatus::Community };

    let existing = database::prices::find_existing(pool, req.cafe_id, coffee_type, req.size_ml).await?;

    let (outcome, status, message, price_id) = if may_overwrite(existing.as_ref(), new_status) {
        let id = database::prices::upsert(
            pool,
            &NewPrice {
                cafe_id: req.cafe_id,
                coffee_type,
                price_nok: price,
                size_ml: req.size_ml,
                source: "user",
                source_url: source_url.as_deref(),
                verification_status: new_status.as_str(),
            },
        )
        .await?;
        let mut ids = matches.clone();
        ids.push(submission_id);
        database::submissions::set_status(pool, &ids, "accepted").await?;
        if new_status == VerificationStatus::Community {
            (
                "published_community",
                "accepted",
                "Takk! Prisen stemmer med andre brukeres innsendinger og er publisert som bekreftet av brukere.",
                Some(id),
            )
        } else {
            (
                "published_unverified",
                "accepted",
                "Takk! Prisen er publisert og merket som ubekreftet til flere bekrefter den.",
                Some(id),
            )
        }
    } else if existing.as_ref().is_some_and(|e| same_price(e.price_nok, price)) {
        database::submissions::set_status(pool, &[submission_id], "accepted").await?;
        ("confirmed", "accepted", "Takk! Prisen stemmer med det vi allerede har registrert.", existing.map(|e| e.id))
    } else {
        (
            "pending_review",
            "pending",
            "Takk! Prisen avviker fra en pris fra en mer pålitelig kilde og blir vurdert før publisering.",
            None,
        )
    };

    tracing::info!(submission_id, cafe_id = req.cafe_id, coffee_type, %price, outcome, "prisinnsending");
    Ok(SubmitPriceResponse {
        submission_id,
        status: status.into(),
        outcome: outcome.into(),
        message: message.into(),
        price_id,
    })
}

/// Antall uavhengige rapporter som skal til før en pris markeres som omstridt.
pub fn dispute_threshold(status: &str) -> i32 {
    match status {
        "unverified" => 1,
        "community" => 2,
        _ => 3,
    }
}

pub fn validate_report(req: &ReportPriceRequest) -> AppResult<()> {
    let mut v = Validator::new();
    v.check(req.price_id > 0, "price_id", "Ugyldig pris")
        .check(REPORT_REASONS.contains(&req.reason.as_str()), "reason", "Ukjent årsak")
        .check(
            req.comment.as_ref().map(|c| c.chars().count() <= 500).unwrap_or(true),
            "comment",
            "Kommentaren kan maks være 500 tegn",
        )
        .check(
            req.suggested_price_nok.map(|p| p.is_finite() && (5.0..=200.0).contains(&p)).unwrap_or(true),
            "suggested_price_nok",
            "Foreslått pris må være mellom 5 og 200 kr",
        );
    v.finish()
}

pub async fn report(
    pool: &PgPool,
    salt: &str,
    client_ip: &str,
    req: ReportPriceRequest,
) -> AppResult<ReportPriceResponse> {
    validate_report(&req)?;
    let price = database::prices::get_view(pool, req.price_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Fant ikke prisen".into()))?;

    let reporter = hash_identity(salt, client_ip);
    let comment = req.comment.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let report_id = database::prices::insert_report(
        pool,
        req.price_id,
        &req.reason,
        comment,
        req.suggested_price_nok.and_then(to_price),
        &reporter,
    )
    .await?
    .ok_or_else(|| AppError::Conflict("Du har allerede rapportert denne prisen".into()))?;

    let count = database::prices::increment_report_count(pool, req.price_id).await?;
    let mut status = price.verification_status.clone();
    if status != "disputed" && count >= dispute_threshold(&status) {
        database::prices::set_status(pool, req.price_id, "disputed").await?;
        status = "disputed".into();
        tracing::info!(price_id = req.price_id, count, "pris markert som omstridt");
    }

    Ok(ReportPriceResponse {
        report_id,
        price_status: status.clone(),
        message: if status == "disputed" {
            "Takk! Prisen er nå merket som omstridt og tas ut av rangeringen til den er bekreftet på nytt.".into()
        } else {
            "Takk for rapporten! Vi følger med på prisen.".into()
        },
    })
}

/// Moderator godkjenner en innsending: prisen publiseres som verifisert.
pub async fn approve_submission(pool: &PgPool, id: i64) -> AppResult<i64> {
    let s = database::submissions::get(pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound("Fant ikke innsendingen".into()))?;
    let source_url = (s.source != "user").then_some(s.source.as_str());
    let price_id = database::prices::upsert(
        pool,
        &NewPrice {
            cafe_id: s.cafe_id,
            coffee_type: &s.coffee_type,
            price_nok: s.price_nok,
            size_ml: s.size_ml,
            source: "moderator",
            source_url,
            verification_status: VerificationStatus::Verified.as_str(),
        },
    )
    .await?;
    database::submissions::set_status(pool, &[id], "approved").await?;
    database::prices::resolve_reports(pool, price_id).await?;
    Ok(price_id)
}

pub async fn reject_submission(pool: &PgPool, id: i64) -> AppResult<()> {
    if database::submissions::get(pool, id).await?.is_none() {
        return Err(AppError::NotFound("Fant ikke innsendingen".into()));
    }
    database::submissions::set_status(pool, &[id], "rejected").await?;
    Ok(())
}

/// Lagrer en pris hentet automatisk fra kaféens egen nettside/meny.
/// Returnerer `true` hvis noe ble endret.
pub async fn save_collected(pool: &PgPool, cafe_id: i64, c: &PriceCandidate, source: &str) -> sqlx::Result<bool> {
    let existing = database::prices::find_existing(pool, cafe_id, c.coffee_type, c.size_ml).await?;
    if !may_overwrite(existing.as_ref(), VerificationStatus::Source) {
        return Ok(false);
    }
    let id = database::prices::upsert(
        pool,
        &NewPrice {
            cafe_id,
            coffee_type: c.coffee_type,
            price_nok: c.price_nok,
            size_ml: c.size_ml,
            source,
            source_url: Some(&c.source_url),
            verification_status: VerificationStatus::Source.as_str(),
        },
    )
    .await?;
    database::prices::resolve_reports(pool, id).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::prices::ExistingPrice;

    fn req() -> SubmitPriceRequest {
        SubmitPriceRequest {
            cafe_id: 1,
            coffee_type: "cappuccino".into(),
            price_nok: 49.0,
            size_ml: Some(250),
            source_url: None,
            note: None,
            website: None,
        }
    }

    #[test]
    fn validates_submissions() {
        assert!(validate_submission(&req()).is_ok());
        let mut r = req();
        r.price_nok = 999.0;
        r.coffee_type = "mokka".into();
        r.size_ml = Some(5);
        r.source_url = Some("javascript:alert(1)".into());
        match validate_submission(&r) {
            Err(AppError::Validation(errs)) => {
                let fields: Vec<_> = errs.iter().map(|e| e.field).collect();
                assert_eq!(fields, vec!["coffee_type", "price_nok", "size_ml", "source_url"]);
            }
            other => panic!("forventet valideringsfeil, fikk {other:?}"),
        }
        let mut r = req();
        r.price_nok = f64::NAN;
        assert!(validate_submission(&r).is_err());
    }

    #[test]
    fn trust_rules() {
        let e = |status: &str, days: i64| ExistingPrice {
            id: 1,
            price_nok: Decimal::new(50, 0),
            verification_status: status.into(),
            last_updated: Utc::now() - chrono::Duration::days(days),
        };
        assert!(may_overwrite(None, VerificationStatus::Unverified));
        assert!(may_overwrite(Some(&e("unverified", 1)), VerificationStatus::Unverified));
        assert!(may_overwrite(Some(&e("disputed", 1)), VerificationStatus::Unverified));
        assert!(!may_overwrite(Some(&e("source", 1)), VerificationStatus::Unverified));
        assert!(!may_overwrite(Some(&e("verified", 1)), VerificationStatus::Source));
        assert!(may_overwrite(Some(&e("verified", 400)), VerificationStatus::Source));
        assert!(may_overwrite(Some(&e("community", 1)), VerificationStatus::Community));
    }

    #[test]
    fn hashing_is_stable_and_salted() {
        assert_eq!(hash_identity("s", "1.2.3.4"), hash_identity("s", "1.2.3.4"));
        assert_ne!(hash_identity("s", "1.2.3.4"), hash_identity("t", "1.2.3.4"));
        assert_eq!(hash_identity("s", "1.2.3.4").len(), 64);
    }

    #[test]
    fn tolerance_constant_is_half_krone() {
        assert_eq!(PRICE_TOLERANCE, Decimal::new(5, 1));
        assert!(same_price(Decimal::new(4950, 2), Decimal::new(50, 0)));
        assert!(!same_price(Decimal::new(49, 0), Decimal::new(50, 0)));
    }
}
