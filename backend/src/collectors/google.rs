//! Google Places API (New) – valgfri, krever GOOGLE_PLACES_API_KEY.
//!
//! Google sine vilkår tillater permanent lagring av kun `place_id`. Vi lagrer
//! derfor bare koblingen mellom våre kaféer (fra OSM) og Googles place_id –
//! ingen navn, adresser, vurderinger eller annet innhold fra Google.

use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

use super::CollectorOutcome;
use crate::database;
use crate::services::{geo, normalize};
use crate::AppState;

const ENDPOINT: &str = "https://places.googleapis.com/v1/places:searchText";
const QUERIES: [&str; 3] = ["kafé", "kaffebar", "coffee shop"];
const MAX_MATCH_DISTANCE_M: f64 = 80.0;

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    places: Vec<Place>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Place {
    id: String,
    #[serde(rename = "displayName")]
    display_name: Option<DisplayName>,
    location: Option<Location>,
}

#[derive(Debug, Deserialize)]
struct DisplayName {
    text: String,
}

#[derive(Debug, Deserialize)]
struct Location {
    latitude: f64,
    longitude: f64,
}

/// Navnelikhet: normaliserte navn er like, eller det ene inneholder det andre.
pub fn names_match(a: &str, b: &str) -> bool {
    let (a, b) = (normalize::normalize_name(a), normalize::normalize_name(b));
    !a.is_empty() && !b.is_empty() && (a == b || a.contains(&b) || b.contains(&a))
}

pub async fn collect(state: &AppState) -> anyhow::Result<CollectorOutcome> {
    let Some(key) = state.config.google_places_api_key.clone() else {
        return Ok(CollectorOutcome::skipped("GOOGLE_PLACES_API_KEY er ikke satt"));
    };
    let (s, w, n, e) = state.config.collectors.bbox;
    let client = state.http.raw().clone();
    let mut places = Vec::new();

    for q in QUERIES {
        let mut page_token: Option<String> = None;
        for _ in 0..3 {
            let mut body = json!({
                "textQuery": format!("{q} Trondheim"),
                "pageSize": 20,
                "languageCode": "no",
                "locationRestriction": { "rectangle": {
                    "low": { "latitude": s, "longitude": w },
                    "high": { "latitude": n, "longitude": e }
                }}
            });
            if let Some(t) = &page_token {
                body["pageToken"] = json!(t);
            }
            let (_, text) = state
                .http
                .send("places.googleapis.com", Duration::from_millis(500), || {
                    client
                        .post(ENDPOINT)
                        .header("X-Goog-Api-Key", &key)
                        .header("X-Goog-FieldMask", "places.id,places.displayName,places.location,nextPageToken")
                        .json(&body)
                })
                .await?;
            let resp: SearchResponse = serde_json::from_str(&text)?;
            places.extend(resp.places);
            match resp.next_page_token {
                Some(t) => page_token = Some(t),
                None => break,
            }
        }
    }

    let cafes = database::cafes::all_for_matching(&state.pool).await?;
    let mut matched = 0;
    for p in &places {
        let (Some(loc), Some(name)) = (&p.location, &p.display_name) else { continue };
        let best = cafes
            .iter()
            .filter(|c| c.4.is_none())
            .map(|c| (c, geo::haversine_m(loc.latitude, loc.longitude, c.2, c.3)))
            .filter(|(c, d)| *d <= MAX_MATCH_DISTANCE_M && names_match(&c.1, &name.text))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((c, _)) = best {
            database::cafes::set_google_place_id(&state.pool, c.0, &p.id).await?;
            matched += 1;
        }
    }

    Ok(CollectorOutcome {
        found: places.len() as i32,
        saved: matched,
        partial: false,
        message: Some(format!("{matched} kaféer koblet til Google place_id")),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_matching() {
        assert!(super::names_match("Dromedar Kaffebar", "dromedar kaffebar"));
        assert!(super::names_match("Café Løkka", "Café Løkka Trondheim"));
        assert!(!super::names_match("Kafé A", "Bakeri B"));
        assert!(!super::names_match("", "x"));
    }
}
