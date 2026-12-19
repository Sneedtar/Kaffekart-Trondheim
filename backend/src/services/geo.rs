//! Geografiske hjelpefunksjoner og bydeler i Trondheim.

use serde::Serialize;

const EARTH_RADIUS_M: f64 = 6_371_000.0;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Neighborhood {
    pub slug: &'static str,
    pub name: &'static str,
    pub latitude: f64,
    pub longitude: f64,
    /// Radius i meter som regnes som bydelen (for automatisk tilordning).
    pub radius_m: f64,
    /// Anbefalt zoomnivå i kartet.
    pub zoom: u8,
}

/// Bydeler vist i appen. «Trondheim sentrum» er en oversiktsvisning,
/// mens de øvrige brukes til å tilordne kaféer.
pub const CITY_CENTER: Neighborhood = Neighborhood {
    slug: "sentrum",
    name: "Trondheim sentrum",
    latitude: 63.4305,
    longitude: 10.3951,
    radius_m: 2500.0,
    zoom: 14,
};

pub const NEIGHBORHOODS: [Neighborhood; 7] = [
    Neighborhood { slug: "midtbyen",   name: "Midtbyen",   latitude: 63.4307, longitude: 10.3950, radius_m: 850.0,  zoom: 16 },
    Neighborhood { slug: "solsiden",   name: "Solsiden",   latitude: 63.4342, longitude: 10.4128, radius_m: 600.0,  zoom: 16 },
    Neighborhood { slug: "bakklandet", name: "Bakklandet", latitude: 63.4291, longitude: 10.4033, radius_m: 450.0,  zoom: 17 },
    Neighborhood { slug: "ila",        name: "Ila",        latitude: 63.4307, longitude: 10.3735, radius_m: 800.0,  zoom: 16 },
    Neighborhood { slug: "lademoen",   name: "Lademoen",   latitude: 63.4352, longitude: 10.4290, radius_m: 900.0,  zoom: 16 },
    Neighborhood { slug: "gloshaugen", name: "Gløshaugen", latitude: 63.4185, longitude: 10.4035, radius_m: 800.0,  zoom: 16 },
    Neighborhood { slug: "byasen",     name: "Byåsen",     latitude: 63.4095, longitude: 10.3560, radius_m: 2500.0, zoom: 14 },
];

pub const OTHER_NEIGHBORHOOD: &str = "Andre områder";

/// Avstand i meter mellom to punkter (haversine).
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().asin()
}

/// Finner bydelen et punkt tilhører: den nærmeste hvis punktet ligger innenfor
/// bydelens radius. Små, tette bydeler (Bakklandet) vinner over store fordi vi
/// sammenligner avstand relativt til radius.
pub fn neighborhood_for(lat: f64, lon: f64) -> &'static str {
    NEIGHBORHOODS
        .iter()
        .map(|n| (n, haversine_m(lat, lon, n.latitude, n.longitude) / n.radius_m))
        .filter(|(_, rel)| *rel <= 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n.name)
        .unwrap_or(OTHER_NEIGHBORHOOD)
}

pub fn find_neighborhood(slug_or_name: &str) -> Option<&'static Neighborhood> {
    let q = slug_or_name.trim().to_lowercase();
    NEIGHBORHOODS.iter().find(|n| n.slug == q || n.name.to_lowercase() == q)
}

/// Grov bounding box rundt et punkt, brukt som indeksvennlig forfilter før
/// nøyaktig avstandsberegning i SQL.
pub fn bounding_box(lat: f64, lon: f64, radius_m: f64) -> (f64, f64, f64, f64) {
    let dlat = (radius_m / EARTH_RADIUS_M).to_degrees();
    let dlon = (radius_m / (EARTH_RADIUS_M * lat.to_radians().cos().max(0.01))).to_degrees();
    (lat - dlat, lon - dlon, lat + dlat, lon + dlon)
}

pub fn is_in_bbox(lat: f64, lon: f64, bbox: (f64, f64, f64, f64)) -> bool {
    lat >= bbox.0 && lat <= bbox.2 && lon >= bbox.1 && lon <= bbox.3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_known_distance() {
        // Nidarosdomen -> Solsiden, ca. 1,6 km
        let d = haversine_m(63.4269, 10.3969, 63.4342, 10.4128);
        assert!((1000.0..1300.0).contains(&d), "fikk {d}");
        assert!(haversine_m(63.43, 10.39, 63.43, 10.39) < 0.001);
    }

    #[test]
    fn assigns_neighborhoods() {
        assert_eq!(neighborhood_for(63.4305, 10.3951), "Midtbyen");
        assert_eq!(neighborhood_for(63.4290, 10.4035), "Bakklandet");
        assert_eq!(neighborhood_for(63.4180, 10.4040), "Gløshaugen");
        assert_eq!(neighborhood_for(63.4345, 10.4125), "Solsiden");
        assert_eq!(neighborhood_for(63.3600, 10.3000), OTHER_NEIGHBORHOOD);
    }

    #[test]
    fn bbox_contains_radius() {
        let bb = bounding_box(63.43, 10.39, 1000.0);
        let d_north = haversine_m(63.43, 10.39, bb.2, 10.39);
        let d_east = haversine_m(63.43, 10.39, 63.43, bb.3);
        assert!((d_north - 1000.0).abs() < 5.0);
        assert!((d_east - 1000.0).abs() < 5.0);
    }

    #[test]
    fn finds_neighborhood_by_slug_or_name() {
        assert_eq!(find_neighborhood("byasen").map(|n| n.name), Some("Byåsen"));
        assert_eq!(find_neighborhood("Gløshaugen").map(|n| n.slug), Some("gloshaugen"));
        assert!(find_neighborhood("oslo").is_none());
    }
}
