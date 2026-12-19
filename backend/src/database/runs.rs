use sqlx::PgPool;

use crate::models::CollectorRun;

pub async fn start(pool: &PgPool, collector: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("INSERT INTO collector_runs (collector) VALUES ($1) RETURNING id")
        .bind(collector)
        .fetch_one(pool)
        .await
}

pub async fn finish(
    pool: &PgPool,
    id: i64,
    status: &str,
    found: i32,
    saved: i32,
    message: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE collector_runs SET finished_at = now(), status = $2, items_found = $3, items_saved = $4, message = $5 \
         WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(found)
    .bind(saved)
    .bind(message.map(|m| m.chars().take(1000).collect::<String>()))
    .execute(pool)
    .await?;
    Ok(())
}

/// Siste kjøring per collector.
pub async fn latest(pool: &PgPool) -> sqlx::Result<Vec<CollectorRun>> {
    sqlx::query_as::<_, CollectorRun>(
        r#"
        SELECT DISTINCT ON (collector) collector, started_at, finished_at, status, items_found, items_saved, message
        FROM collector_runs
        ORDER BY collector, started_at DESC
        "#,
    )
    .fetch_all(pool)
    .await
}

/// Siste vellykkede kjøring for en collector (brukes for å unngå unødvendige kjøringer ved oppstart).
pub async fn last_success_age_secs(pool: &PgPool, collector: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM (now() - MAX(finished_at)))::bigint FROM collector_runs \
         WHERE collector = $1 AND status IN ('ok', 'partial')",
    )
    .bind(collector)
    .fetch_one(pool)
    .await
}

/// Tid siden siste forsøk (uansett utfall).
pub async fn last_attempt_age_secs(pool: &PgPool, collector: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM (now() - MAX(started_at)))::bigint FROM collector_runs WHERE collector = $1",
    )
    .bind(collector)
    .fetch_one(pool)
    .await
}
