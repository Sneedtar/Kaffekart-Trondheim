//! OpenStreetMap / Overpass API: henter kaféer i Trondheim.
//!
//! Overpass sine bruksvilkår: maks én tung spørring om gangen og moderat
//! frekvens. Vi kjører én spørring per døgn som standard.

use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

use super::CollectorOutcome;
use crate::database;
use crate::models::CafeCandidate;
use crate::services::{geo, normalize};
use crate::AppState;

/// Under dette antallet stoler vi ikke på at svaret er komplett, og
/// deaktiverer ingen kaféer.
const MIN_RESULTS_FOR_DEACTIVATION: usize = 20;

#[derive(Debug, Deserialize)]
pub struct OverpassResponse {
    #[serde(default)]
    pub elements: Vec<OverpassElement>,
}

#[derive(Debug, Deserialize)]
pub struct OverpassElement {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: i64,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub center: Option<Center>,
    #[serde(default)]
    pub tags: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct Center {
    pub lat: f64,
    pub lon: f64,
}

pub fn build_query(bbox: (f64, f64, f64, f64)) -> String {
    let (s, w, n, e) = bbox;
    format!(
        "[out:json][timeout:60];\n(\n  \
         nwr[\"amenity\"=\"cafe\"]({s},{w},{n},{e});\n  \
         nwr[\"cuisine\"~\"coffee_shop\"][\"amenity\"~\"^(fast_food|restaurant|bar)$\"]({s},{w},{n},{e});\n  \
         nwr[\"shop\"=\"coffee\"][\"amenity\"!~\".\"]({s},{w},{n},{e});\n\
         );\nout center tags;"
    )
}

fn build_address(tags: &HashMap<String, String>) -> Option<String> {
    let street = tags.get("addr:street")?;
    let mut addr = street.clone();
    if let Some(no) = tags.get("addr:housenumber") {
        addr.push(' ');
        addr.push_str(no);
    }
    match (tags.get("addr:postcode"), tags.get("addr:city")) {
        (Some(pc), Some(city)) => addr.push_str(&format!(", {pc} {city}")),
        (Some(pc), None) => addr.push_str(&format!(", {pc} Trondheim")),
        (None, Some(city)) => addr.push_str(&format!(", {city}")),
        (None, None) => {}
    }
    Some(addr)
}

/// Gjør Overpass-svar om til kafékandidater. Elementer uten navn, utenfor
/// området eller merket som nedlagt hoppes over.
pub fn parse_response(resp: OverpassResponse, bbox: (f64, f64, f64, f64)) -> Vec<CafeCandidate> {
    let mut out: Vec<CafeCandidate> = resp
        .elements
        .into_iter()
        .filter_map(|el| {
            let (lat, lon) = match (el.lat, el.lon, &el.center) {
                (Some(a), Some(b), _) => (a, b),
                (_, _, Some(c)) => (c.lat, c.lon),
                _ => return None,
            };
            if !geo::is_in_bbox(lat, lon, bbox) {
                return None;
            }
            let t = &el.tags;
            if t.contains_key("disused:amenity") || t.get("opening_hours").is_some_and(|h| h.trim() == "closed") {
                return None;
            }
            let name = t.get("name").map(|n| n.trim().to_string()).filter(|n| !n.is_empty())?;
            let website = t
                .get("website")
                .or_else(|| t.get("contact:website"))
                .or_else(|| t.get("url"))
                .and_then(|w| normalize::normalize_website(w));
            Some(CafeCandidate {
                name: name.chars().take(200).collect(),
                address: build_address(t),
                latitude: lat,
                longitude: lon,
                website,
                opening_hours: t.get("opening_hours").map(|h| h.chars().take(300).collect()),
                osm_id: Some(format!("{}/{}", el.kind, el.id)),
            })
        })
        .collect();
    out.sort_by(|a, b| a.osm_id.cmp(&b.osm_id));
    out.dedup_by(|a, b| a.osm_id == b.osm_id);
    out
}

pub async fn collect(state: &AppState) -> anyhow::Result<CollectorOutcome> {
    let cfg = &state.config.collectors;
    let url = url::Url::parse(&cfg.overpass_url)?;
    let host = url.host_str().unwrap_or("overpass").to_string();
    let query = build_query(cfg.bbox);

    let client = state.http.raw().clone();
    let (_, body) = state
        .http
        .send(&host, Duration::from_secs(5), || client.post(url.clone()).form(&[("data", query.as_str())]))
        .await?;
    let resp: OverpassResponse = serde_json::from_str(&body)?;
    let cafes = parse_response(resp, cfg.bbox);
    tracing::info!(count = cafes.len(), "OSM: fant kaféer");

    let mut saved = 0;
    let mut inserted = 0;
    let mut errors = 0;
    let mut seen = Vec::with_capacity(cafes.len());
    for c in &cafes {
        match database::cafes::upsert_from_osm(&state.pool, c).await {
            Ok((_, is_new)) => {
                saved += 1;
                if is_new {
                    inserted += 1;
                }
                if let Some(id) = &c.osm_id {
                    seen.push(id.clone());
                }
            }
            Err(e) => {
                errors += 1;
                tracing::warn!(name = %c.name, error = %e, "OSM: kunne ikke lagre kafé");
            }
        }
    }

    let mut deactivated = 0;
    if cafes.len() >= MIN_RESULTS_FOR_DEACTIVATION && errors == 0 {
        deactivated = database::cafes::deactivate_missing_osm(&state.pool, &seen).await?;
    }

    Ok(CollectorOutcome {
        found: cafes.len() as i32,
        saved,
        partial: errors > 0,
        message: Some(format!("{inserted} nye, {deactivated} deaktivert, {errors} feil")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BBOX: (f64, f64, f64, f64) = (63.38, 10.30, 63.45, 10.48);

    #[test]
    fn parses_fixture() {
        let raw = include_str!("../../tests/fixtures/overpass_sample.json");
        let resp: OverpassResponse = serde_json::from_str(raw).unwrap();
        let cafes = parse_response(resp, BBOX);
        // 5 elementer i fixture: ett uten navn, ett utenfor området, ett nedlagt
        assert_eq!(cafes.len(), 2);
        let way = cafes.iter().find(|c| c.osm_id.as_deref() == Some("way/2002")).unwrap();
        assert_eq!(way.latitude, 63.4291);
        assert_eq!(way.address.as_deref(), Some("Testveien 3, 7013 Trondheim"));
        assert_eq!(way.website.as_deref(), Some("https://eksempel-kafe.no/"));
        let node = cafes.iter().find(|c| c.osm_id.as_deref() == Some("node/1001")).unwrap();
        assert_eq!(node.address.as_deref(), Some("Eksempelgata 1"));
        assert_eq!(node.website, None);
    }

    #[test]
    fn query_contains_bbox() {
        let q = build_query(BBOX);
        assert!(q.contains("(63.38,10.3,63.45,10.48)"));
        assert!(q.starts_with("[out:json]"));
        assert!(q.contains("out center tags"));
    }
}
