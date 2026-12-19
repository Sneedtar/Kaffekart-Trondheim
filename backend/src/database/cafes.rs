use sqlx::PgPool;

use crate::models::{Cafe, CafeCandidate, CafeSummary};
use crate::services::geo;

#[derive(Debug, Default, Clone)]
pub struct CafeFilter {
    pub query: Option<String>,
    pub neighborhood: Option<String>,
    pub coffee_type: Option<String>,
    pub only_with_prices: bool,
    /// (lat, lng, radius_m)
    pub near: Option<(f64, f64, Option<f64>)>,
    pub sort_by_distance: bool,
    pub limit: i64,
    pub offset: i64,
}

const CAFE_COLUMNS: &str = "id, name, address, latitude, longitude, website, neighborhood, \
                            opening_hours, osm_id, created_at, updated_at";

pub async fn list(pool: &PgPool, f: &CafeFilter) -> sqlx::Result<Vec<CafeSummary>> {
    let (lat, lng, radius) = match f.near {
        Some((la, ln, r)) => (Some(la), Some(ln), r),
        None => (None, None, None),
    };
    let bbox = match (lat, lng, radius) {
        (Some(la), Some(ln), Some(r)) => Some(geo::bounding_box(la, ln, r)),
        _ => None,
    };
    let order = if f.sort_by_distance && lat.is_some() {
        "distance_m ASC NULLS LAST, name ASC"
    } else {
        "cheapest_price_nok ASC NULLS LAST, name ASC"
    };

    let sql = format!(
        r#"
        SELECT * FROM (
            SELECT c.id, c.name, c.address, c.latitude, c.longitude, c.website, c.neighborhood,
                   COUNT(p.id) AS price_count,
                   MIN(p.price_nok) AS cheapest_price_nok,
                   (ARRAY_AGG(p.coffee_type ORDER BY p.price_nok ASC) FILTER (WHERE p.id IS NOT NULL))[1]
                       AS cheapest_coffee_type,
                   CASE WHEN $1::float8 IS NULL THEN NULL
                        ELSE haversine_m($1, $2, c.latitude, c.longitude) END AS distance_m
            FROM cafes c
            LEFT JOIN coffee_prices p
                   ON p.cafe_id = c.id
                  AND p.verification_status <> 'disputed'
                  AND ($3::text IS NULL OR p.coffee_type = $3)
            WHERE c.is_active
              AND ($4::text IS NULL OR c.neighborhood = $4)
              AND ($5::text IS NULL OR c.name ILIKE '%' || $5 || '%' OR c.address ILIKE '%' || $5 || '%')
              AND ($6::float8 IS NULL OR (c.latitude BETWEEN $6 AND $8 AND c.longitude BETWEEN $7 AND $9))
            GROUP BY c.id
        ) q
        WHERE ($10::float8 IS NULL OR distance_m <= $10)
          AND (NOT $11::bool OR price_count > 0)
        ORDER BY {order}
        LIMIT $12 OFFSET $13
        "#
    );

    sqlx::query_as::<_, CafeSummary>(&sql)
        .bind(lat)
        .bind(lng)
        .bind(f.coffee_type.as_deref())
        .bind(f.neighborhood.as_deref())
        .bind(f.query.as_deref().map(super::escape_like))
        .bind(bbox.map(|b| b.0))
        .bind(bbox.map(|b| b.1))
        .bind(bbox.map(|b| b.2))
        .bind(bbox.map(|b| b.3))
        .bind(radius)
        .bind(f.only_with_prices)
        .bind(f.limit)
        .bind(f.offset)
        .fetch_all(pool)
        .await
}

pub async fn count(pool: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM cafes WHERE is_active").fetch_one(pool).await
}

pub async fn get(pool: &PgPool, id: i64) -> sqlx::Result<Option<Cafe>> {
    sqlx::query_as::<_, Cafe>(&format!("SELECT {CAFE_COLUMNS} FROM cafes WHERE id = $1 AND is_active"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn exists(pool: &PgPool, id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cafes WHERE id = $1 AND is_active)")
        .bind(id)
        .fetch_one(pool)
        .await
}

/// Setter inn eller oppdaterer en kafé fra OpenStreetMap (nøkkel: osm_id).
/// Returnerer (id, ny_rad).
pub async fn upsert_from_osm(pool: &PgPool, c: &CafeCandidate) -> sqlx::Result<(i64, bool)> {
    let neighborhood = geo::neighborhood_for(c.latitude, c.longitude);
    sqlx::query_as::<_, (i64, bool)>(
        r#"
        INSERT INTO cafes (name, address, latitude, longitude, website, opening_hours, osm_id, neighborhood)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (osm_id) DO UPDATE SET
            name = EXCLUDED.name,
            address = COALESCE(EXCLUDED.address, cafes.address),
            latitude = EXCLUDED.latitude,
            longitude = EXCLUDED.longitude,
            website = COALESCE(EXCLUDED.website, cafes.website),
            opening_hours = COALESCE(EXCLUDED.opening_hours, cafes.opening_hours),
            neighborhood = EXCLUDED.neighborhood,
            is_active = TRUE
        RETURNING id, (xmax = 0) AS inserted
        "#,
    )
    .bind(&c.name)
    .bind(&c.address)
    .bind(c.latitude)
    .bind(c.longitude)
    .bind(&c.website)
    .bind(&c.opening_hours)
    .bind(&c.osm_id)
    .bind(neighborhood)
    .fetch_one(pool)
    .await
}

/// Kaféer fra OSM som ikke lenger finnes i OSM markeres som inaktive (slettes ikke,
/// slik at prishistorikk bevares).
pub async fn deactivate_missing_osm(pool: &PgPool, seen_osm_ids: &[String]) -> sqlx::Result<u64> {
    let res = sqlx::query(
        "UPDATE cafes SET is_active = FALSE WHERE osm_id IS NOT NULL AND is_active AND NOT (osm_id = ANY($1))",
    )
    .bind(seen_osm_ids)
    .execute(pool)
    .await?;
    Ok(res.rows_affected())
}

pub async fn with_websites(pool: &PgPool) -> sqlx::Result<Vec<(i64, String, String)>> {
    sqlx::query_as("SELECT id, name, website FROM cafes WHERE is_active AND website IS NOT NULL ORDER BY id")
        .fetch_all(pool)
        .await
}

pub async fn all_for_matching(pool: &PgPool) -> sqlx::Result<Vec<(i64, String, f64, f64, Option<String>)>> {
    sqlx::query_as("SELECT id, name, latitude, longitude, google_place_id FROM cafes WHERE is_active")
        .fetch_all(pool)
        .await
}

pub async fn set_google_place_id(pool: &PgPool, id: i64, place_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE cafes SET google_place_id = $2 WHERE id = $1 \
         AND NOT EXISTS (SELECT 1 FROM cafes WHERE google_place_id = $2 AND id <> $1)",
    )
    .bind(id)
    .bind(place_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn neighborhood_counts(pool: &PgPool) -> sqlx::Result<Vec<(Option<String>, i64)>> {
    sqlx::query_as("SELECT neighborhood, COUNT(*) FROM cafes WHERE is_active GROUP BY neighborhood")
        .fetch_all(pool)
        .await
}
