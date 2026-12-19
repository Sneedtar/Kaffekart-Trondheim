use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;

use crate::models::{CityPricePoint, CoffeeType, PriceHistoryPoint, PriceView};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceSort {
    Price,
    UnitPrice,
    Distance,
    Updated,
}

impl PriceSort {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "price" => Self::Price,
            "price_per_100ml" | "unit_price" => Self::UnitPrice,
            "distance" => Self::Distance,
            "updated" | "last_updated" => Self::Updated,
            _ => return None,
        })
    }

    fn order_by(&self) -> &'static str {
        match self {
            Self::Price => "price_nok ASC, last_updated DESC, id ASC",
            Self::UnitPrice => "(price_nok / NULLIF(size_ml, 0)) ASC NULLS LAST, price_nok ASC, id ASC",
            Self::Distance => "distance_m ASC NULLS LAST, price_nok ASC, id ASC",
            Self::Updated => "last_updated DESC, id ASC",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PriceFilter {
    pub coffee_type: Option<String>,
    pub size_ml: Option<i32>,
    pub neighborhood: Option<String>,
    pub statuses: Vec<String>,
    pub cafe_id: Option<i64>,
    pub near: Option<(f64, f64)>,
    pub max_distance_m: Option<f64>,
    pub max_price: Option<Decimal>,
    pub sort: PriceSort,
    pub limit: i64,
    pub offset: i64,
}

impl Default for PriceFilter {
    fn default() -> Self {
        Self {
            coffee_type: None,
            size_ml: None,
            neighborhood: None,
            statuses: default_statuses(),
            cafe_id: None,
            near: None,
            max_distance_m: None,
            max_price: None,
            sort: PriceSort::Price,
            limit: 50,
            offset: 0,
        }
    }
}

/// Omstridte priser vises ikke som standard i rangeringer.
pub fn default_statuses() -> Vec<String> {
    ["verified", "source", "community", "unverified"].iter().map(|s| s.to_string()).collect()
}

pub async fn list(pool: &PgPool, f: &PriceFilter) -> sqlx::Result<Vec<PriceView>> {
    let (lat, lng) = f.near.map(|(a, b)| (Some(a), Some(b))).unwrap_or((None, None));
    let sql = format!(
        r#"
        SELECT * FROM (
            SELECT p.id, p.cafe_id, c.name AS cafe_name, c.address AS cafe_address, c.neighborhood,
                   c.latitude, c.longitude, p.coffee_type, t.name AS coffee_type_name,
                   p.price_nok, p.size_ml, p.source, p.source_url, p.verification_status,
                   p.report_count, p.last_updated,
                   CASE WHEN $1::float8 IS NULL THEN NULL
                        ELSE haversine_m($1, $2, c.latitude, c.longitude) END AS distance_m
            FROM coffee_prices p
            JOIN cafes c ON c.id = p.cafe_id
            JOIN coffee_types t ON t.code = p.coffee_type
            WHERE c.is_active
              AND ($3::text IS NULL OR p.coffee_type = $3)
              AND ($4::int IS NULL OR p.size_ml = $4)
              AND ($5::text IS NULL OR c.neighborhood = $5)
              AND p.verification_status = ANY($6::text[])
              AND ($7::bigint IS NULL OR p.cafe_id = $7)
              AND ($8::numeric IS NULL OR p.price_nok <= $8)
        ) q
        WHERE ($9::float8 IS NULL OR distance_m <= $9)
        ORDER BY {}
        LIMIT $10 OFFSET $11
        "#,
        f.sort.order_by()
    );

    let rows = sqlx::query_as::<_, PriceView>(&sql)
        .bind(lat)
        .bind(lng)
        .bind(f.coffee_type.as_deref())
        .bind(f.size_ml)
        .bind(f.neighborhood.as_deref())
        .bind(&f.statuses)
        .bind(f.cafe_id)
        .bind(f.max_price)
        .bind(f.max_distance_m)
        .bind(f.limit)
        .bind(f.offset)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(PriceView::with_unit_price).collect())
}

pub async fn get_view(pool: &PgPool, id: i64) -> sqlx::Result<Option<PriceView>> {
    let all = ["verified", "source", "community", "unverified", "disputed"].map(String::from).to_vec();
    let rows = sqlx::query_as::<_, PriceView>(
        r#"
        SELECT p.id, p.cafe_id, c.name AS cafe_name, c.address AS cafe_address, c.neighborhood,
               c.latitude, c.longitude, p.coffee_type, t.name AS coffee_type_name,
               p.price_nok, p.size_ml, p.source, p.source_url, p.verification_status,
               p.report_count, p.last_updated, NULL::float8 AS distance_m
        FROM coffee_prices p
        JOIN cafes c ON c.id = p.cafe_id
        JOIN coffee_types t ON t.code = p.coffee_type
        WHERE p.id = $1 AND p.verification_status = ANY($2)
        "#,
    )
    .bind(id)
    .bind(&all)
    .fetch_optional(pool)
    .await?;
    Ok(rows.map(PriceView::with_unit_price))
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ExistingPrice {
    pub id: i64,
    pub price_nok: Decimal,
    pub verification_status: String,
    pub last_updated: DateTime<Utc>,
}

pub async fn find_existing(
    pool: &PgPool,
    cafe_id: i64,
    coffee_type: &str,
    size_ml: Option<i32>,
) -> sqlx::Result<Option<ExistingPrice>> {
    sqlx::query_as::<_, ExistingPrice>(
        "SELECT id, price_nok, verification_status, last_updated FROM coffee_prices \
         WHERE cafe_id = $1 AND coffee_type = $2 AND size_ml IS NOT DISTINCT FROM $3",
    )
    .bind(cafe_id)
    .bind(coffee_type)
    .bind(size_ml)
    .fetch_optional(pool)
    .await
}

pub struct NewPrice<'a> {
    pub cafe_id: i64,
    pub coffee_type: &'a str,
    pub price_nok: Decimal,
    pub size_ml: Option<i32>,
    pub source: &'a str,
    pub source_url: Option<&'a str>,
    pub verification_status: &'a str,
}

/// Setter inn eller oppdaterer gjeldende pris. Prishistorikk skrives av en
/// databasetrigger når prisen endres. Rapporter nullstilles ved ny pris.
pub async fn upsert(pool: &PgPool, p: &NewPrice<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        r#"
        INSERT INTO coffee_prices (cafe_id, coffee_type, price_nok, size_ml, source, source_url,
                                   verification_status, last_updated)
        VALUES ($1, $2, $3, $4, $5, $6, $7, now())
        ON CONFLICT ON CONSTRAINT uq_price_per_cafe_type_size DO UPDATE SET
            report_count = CASE WHEN coffee_prices.price_nok <> EXCLUDED.price_nok
                                  OR EXCLUDED.verification_status IN ('verified', 'source')
                                THEN 0 ELSE coffee_prices.report_count END,
            price_nok = EXCLUDED.price_nok,
            source = EXCLUDED.source,
            source_url = COALESCE(EXCLUDED.source_url, coffee_prices.source_url),
            verification_status = EXCLUDED.verification_status,
            last_updated = now()
        RETURNING id
        "#,
    )
    .bind(p.cafe_id)
    .bind(p.coffee_type)
    .bind(p.price_nok)
    .bind(p.size_ml)
    .bind(p.source)
    .bind(p.source_url)
    .bind(p.verification_status)
    .fetch_one(pool)
    .await
}

pub async fn set_status(pool: &PgPool, id: i64, status: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE coffee_prices SET verification_status = $2 WHERE id = $1")
        .bind(id)
        .bind(status)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn history(
    pool: &PgPool,
    cafe_id: Option<i64>,
    coffee_type: Option<&str>,
    days: i32,
) -> sqlx::Result<Vec<PriceHistoryPoint>> {
    sqlx::query_as::<_, PriceHistoryPoint>(
        r#"
        SELECT h.cafe_id, h.coffee_type, h.price_nok, h.size_ml, h.source, h.recorded_at
        FROM price_history h
        JOIN cafes c ON c.id = h.cafe_id
        WHERE ($1::bigint IS NULL OR h.cafe_id = $1)
          AND ($2::text IS NULL OR h.coffee_type = $2)
          AND h.recorded_at >= now() - make_interval(days => $3)
        ORDER BY h.recorded_at ASC
        LIMIT 2000
        "#,
    )
    .bind(cafe_id)
    .bind(coffee_type)
    .bind(days)
    .fetch_all(pool)
    .await
}

/// Byomfattende prisutvikling per dag for én kaffetype.
pub async fn city_history(pool: &PgPool, coffee_type: &str, days: i32) -> sqlx::Result<Vec<CityPricePoint>> {
    sqlx::query_as::<_, CityPricePoint>(
        r#"
        SELECT (recorded_at AT TIME ZONE 'Europe/Oslo')::date AS day,
               ROUND(AVG(price_nok), 2) AS avg_price_nok,
               MIN(price_nok) AS min_price_nok,
               COUNT(*) AS samples
        FROM price_history
        WHERE coffee_type = $1 AND recorded_at >= now() - make_interval(days => $2)
        GROUP BY 1
        ORDER BY 1
        "#,
    )
    .bind(coffee_type)
    .bind(days)
    .fetch_all(pool)
    .await
}

pub async fn coffee_types(pool: &PgPool) -> sqlx::Result<Vec<CoffeeType>> {
    sqlx::query_as::<_, CoffeeType>(
        "SELECT code, name, description, typical_size_ml, sort_order FROM coffee_types ORDER BY sort_order",
    )
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct TypeStats {
    pub coffee_type: String,
    pub prices: i64,
    #[serde(with = "rust_decimal::serde::float_option")]
    pub min_price_nok: Option<Decimal>,
    #[serde(with = "rust_decimal::serde::float_option")]
    pub avg_price_nok: Option<Decimal>,
}

pub async fn type_stats(pool: &PgPool) -> sqlx::Result<Vec<TypeStats>> {
    sqlx::query_as::<_, TypeStats>(
        r#"
        SELECT t.code AS coffee_type, COUNT(p.id) AS prices,
               MIN(p.price_nok) AS min_price_nok, ROUND(AVG(p.price_nok), 2) AS avg_price_nok
        FROM coffee_types t
        LEFT JOIN coffee_prices p ON p.coffee_type = t.code AND p.verification_status <> 'disputed'
        LEFT JOIN cafes c ON c.id = p.cafe_id AND c.is_active
        GROUP BY t.code, t.sort_order
        ORDER BY t.sort_order
        "#,
    )
    .fetch_all(pool)
    .await
}

// ---------------------------------------------------------------------------
// Rapporter
// ---------------------------------------------------------------------------

/// Returnerer `None` hvis samme person allerede har rapportert prisen.
pub async fn insert_report(
    pool: &PgPool,
    price_id: i64,
    reason: &str,
    comment: Option<&str>,
    suggested: Option<Decimal>,
    reporter_hash: &str,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        r#"
        INSERT INTO price_reports (price_id, reason, comment, suggested_price_nok, reporter_hash)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT ON CONSTRAINT uq_one_report_per_reporter DO NOTHING
        RETURNING id
        "#,
    )
    .bind(price_id)
    .bind(reason)
    .bind(comment)
    .bind(suggested)
    .bind(reporter_hash)
    .fetch_optional(pool)
    .await
}

/// Øker rapporttelleren og returnerer ny verdi.
pub async fn increment_report_count(pool: &PgPool, price_id: i64) -> sqlx::Result<i32> {
    sqlx::query_scalar("UPDATE coffee_prices SET report_count = report_count + 1 WHERE id = $1 RETURNING report_count")
        .bind(price_id)
        .fetch_one(pool)
        .await
}

pub async fn resolve_reports(pool: &PgPool, price_id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE price_reports SET status = 'resolved' WHERE price_id = $1 AND status = 'open'")
        .bind(price_id)
        .execute(pool)
        .await?;
    Ok(())
}
