use rust_decimal::Decimal;
use sqlx::PgPool;

use crate::models::Submission;

pub struct NewSubmission<'a> {
    pub cafe_id: i64,
    pub coffee_type: &'a str,
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    pub source: &'a str,
    pub note: Option<&'a str>,
    pub submitter_hash: &'a str,
}

pub async fn insert(pool: &PgPool, s: &NewSubmission<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        r#"
        INSERT INTO price_submissions (cafe_id, coffee_type, price_nok, size_ml, source, note, submitter_hash)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id
        "#,
    )
    .bind(s.cafe_id)
    .bind(s.coffee_type)
    .bind(s.price_nok)
    .bind(s.size_ml)
    .bind(s.source)
    .bind(s.note)
    .bind(s.submitter_hash)
    .fetch_one(pool)
    .await
}

/// Har samme person sendt inn samme vare det siste døgnet?
pub async fn recent_duplicate(
    pool: &PgPool,
    submitter_hash: &str,
    cafe_id: i64,
    coffee_type: &str,
    size_ml: Option<i32>,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM price_submissions
            WHERE submitter_hash = $1 AND cafe_id = $2 AND coffee_type = $3
              AND size_ml IS NOT DISTINCT FROM $4
              AND submitted_at > now() - interval '24 hours'
        )
        "#,
    )
    .bind(submitter_hash)
    .bind(cafe_id)
    .bind(coffee_type)
    .bind(size_ml)
    .fetch_one(pool)
    .await
}

/// IDer for innsendinger fra *andre* personer de siste 30 dagene med (nesten) samme pris.
pub async fn matching_from_others(
    pool: &PgPool,
    submitter_hash: &str,
    cafe_id: i64,
    coffee_type: &str,
    size_ml: Option<i32>,
    price: Decimal,
    tolerance: Decimal,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        r#"
        SELECT DISTINCT ON (submitter_hash) id FROM price_submissions
        WHERE submitter_hash <> $1 AND cafe_id = $2 AND coffee_type = $3
          AND size_ml IS NOT DISTINCT FROM $4
          AND abs(price_nok - $5) <= $6
          AND status IN ('pending', 'accepted', 'approved')
          AND submitted_at > now() - interval '30 days'
        ORDER BY submitter_hash, submitted_at DESC
        "#,
    )
    .bind(submitter_hash)
    .bind(cafe_id)
    .bind(coffee_type)
    .bind(size_ml)
    .bind(price)
    .bind(tolerance)
    .fetch_all(pool)
    .await
}

pub async fn set_status(pool: &PgPool, ids: &[i64], status: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE price_submissions SET status = $2, reviewed_at = now() WHERE id = ANY($1)")
        .bind(ids)
        .bind(status)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn list_by_status(pool: &PgPool, status: &str, limit: i64) -> sqlx::Result<Vec<Submission>> {
    sqlx::query_as::<_, Submission>(
        r#"
        SELECT s.id, s.cafe_id, c.name AS cafe_name, s.coffee_type, s.price_nok, s.size_ml,
               s.source, s.note, s.status, s.submitted_at
        FROM price_submissions s JOIN cafes c ON c.id = s.cafe_id
        WHERE s.status = $1
        ORDER BY s.submitted_at DESC
        LIMIT $2
        "#,
    )
    .bind(status)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get(pool: &PgPool, id: i64) -> sqlx::Result<Option<Submission>> {
    sqlx::query_as::<_, Submission>(
        r#"
        SELECT s.id, s.cafe_id, c.name AS cafe_name, s.coffee_type, s.price_nok, s.size_ml,
               s.source, s.note, s.status, s.submitted_at
        FROM price_submissions s JOIN cafes c ON c.id = s.cafe_id
        WHERE s.id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Avviser ventende innsendinger som er eldre enn `days` dager.
pub async fn expire_pending(pool: &PgPool, days: i32) -> sqlx::Result<u64> {
    let r = sqlx::query(
        "UPDATE price_submissions SET status = 'rejected', reviewed_at = now() \
         WHERE status = 'pending' AND submitted_at < now() - make_interval(days => $1)",
    )
    .bind(days)
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

pub async fn pending_count(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM price_submissions WHERE status = 'pending'")
        .fetch_one(pool)
        .await
}
