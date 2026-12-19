//! Prisnormalisering: gjenkjenner kaffetyper, priser og størrelser i menytekst.
//!
//! Prinsipp: heller ingen pris enn en usikker pris. Linjer som er tvetydige
//! (flere priser uten størrelser, tillegg, kalde varianter, bønner i pose osv.)
//! forkastes.

use once_cell::sync::Lazy;
use regex::Regex;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::str::FromStr;

use crate::models::PriceCandidate;

pub const MIN_PRICE_NOK: i64 = 12;
pub const MAX_PRICE_NOK: i64 = 150;

/// Ord som gjør at en linje ikke handler om en vanlig varm kaffe av typene vi støtter.
const EXCLUDE: &[&str] = &[
    "chai", "matcha", "kakao", "sjokolade", "iste", "iskaffe", "iced", "cold brew",
    "coldbrew", "kald", "frapp", "tonic", "affogato", "mocha", "mokka", "macchiato", "cortado",
    "flat white", "sirup", "smak", "ekstra", "tillegg", "bønner", "bonner", "beans", " kg", "gram",
    "pose", "malt kaffe", "kapsel", "abonnement", "påfyll", "refill", "golden",
    "kaffekort", "klippekort", "gavekort", "kurs", "spritz", "likør", "irish",
];

/// (kaffetype, nøkkelord). Rekkefølgen er viktig: mest spesifikke først.
const TYPE_KEYWORDS: &[(&str, &[&str])] = &[
    ("caffe_latte", &["caffè latte", "caffe latte", "café latte", "cafe latte", "caffé latte", "latte"]),
    ("cappuccino", &["cappuccino", "cappucino", "capuccino", "cappuchino"]),
    ("americano", &["americano"]),
    ("filterkaffe", &["filterkaffe", "filter kaffe", "filterkaffi", "filter", "pour over", "pourover", "v60", "chemex", "aeropress", "håndbrygget", "handbrygget", "traktekaffe", "trakterkaffe"]),
    ("svart_kaffe", &["svart kaffe", "dagens kaffe", "husets kaffe", "kopp kaffe", "brygget kaffe", "batch brew", "batchbrew", "kaffe"]),
    ("espresso", &["espresso", "doppio"]),
];

static SIZE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(\d{1,4}(?:[.,]\d{1,2})?)\s*(ml|cl|dl|l|oz)\b").expect("gyldig regex")
});

static PRICE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?ix)
        (?P<plus>\+\s*)?
        (?:
            (?:kr\.?|nok)\s*(?P<a>\d{1,3}(?:[.,]\d{1,2})?)(?:\s*,-)?
          |
            (?P<b>\d{1,3}(?:[.,]\d{1,2})?)\s*(?P<mark>kr\b\.?|nok\b|,-|\.-|:-)
          |
            (?P<c>\d{1,3}(?:[.,]\d{2})?)
        )",
    )
    .expect("gyldig regex")
});

static PRICE_ONLY_LINE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\s*(?:kr\.?\s*)?\d{1,3}(?:[.,]\d{1,2})?\s*(?:kr\.?|nok|,-|\.-|:-)?\s*$")
        .expect("gyldig regex")
});

/// Korte ord som bare skal treffe som hele ord ("te" i "latte" skal ikke telle).
static WORD_EXCLUDE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(^|[^a-zæøå])(te|tea|ice|is|iste)($|[^a-zæøå])").expect("gyldig regex")
});

static WORD_KAFFE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)(^|[^a-zæøå])kaffe($|[^a-zæøå])").expect("gyldig regex"));

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLine {
    pub coffee_type: &'static str,
    pub prices: Vec<Decimal>,
    pub sizes_ml: Vec<i32>,
}

pub fn parse_decimal(s: &str) -> Option<Decimal> {
    Decimal::from_str(&s.replace(',', ".")).ok()
}

/// Konverterer en størrelse til milliliter.
pub fn size_to_ml(value: &str, unit: &str) -> Option<i32> {
    let v = parse_decimal(value)?;
    let factor = match unit.to_lowercase().as_str() {
        "ml" => Decimal::ONE,
        "cl" => Decimal::new(10, 0),
        "dl" => Decimal::new(100, 0),
        "l" => Decimal::new(1000, 0),
        "oz" => Decimal::new(2957, 2), // US fl oz
        _ => return None,
    };
    let ml: i64 = (v * factor).round().try_into().ok()?;
    (10..=2000).contains(&ml).then_some(ml as i32)
}

/// Gjenkjenner kaffetype i en menylinje. Nøkkelordet må stå tidlig i linjen
/// (det er navnet på varen, ikke en beskrivelse).
pub fn detect_coffee_type(line: &str) -> Option<&'static str> {
    let lower = format!("{} ", line.to_lowercase());
    if lower.len() > 140 || EXCLUDE.iter().any(|w| lower.contains(w)) || WORD_EXCLUDE.is_match(&lower) {
        return None;
    }
    for (code, keywords) in TYPE_KEYWORDS {
        for kw in *keywords {
            let found = if *kw == "kaffe" {
                WORD_KAFFE.find(&lower).map(|m| m.start())
            } else {
                lower.find(kw)
            };
            if let Some(pos) = found {
                if pos <= 30 {
                    return Some(code);
                }
            }
        }
    }
    None
}

/// Henter ut størrelser (ml) og fjerner dem fra teksten så de ikke tolkes som priser.
fn extract_sizes(line: &str) -> (Vec<i32>, String) {
    let mut sizes = Vec::new();
    for cap in SIZE_RE.captures_iter(line) {
        if let Some(ml) = size_to_ml(&cap[1], &cap[2]) {
            sizes.push(ml);
        }
    }
    (sizes, SIZE_RE.replace_all(line, " ").into_owned())
}

fn in_price_range(d: &Decimal) -> bool {
    *d >= Decimal::new(MIN_PRICE_NOK, 0) && *d <= Decimal::new(MAX_PRICE_NOK, 0)
}

/// Henter priser fra en linje. Priser med valutamarkør (kr, NOK, ,-) foretrekkes.
/// Uten markør godtas bare tall som står sist på linjen (typisk menyformat).
pub fn extract_prices(text: &str) -> Vec<Decimal> {
    let mut strong = Vec::new();
    let mut bare = Vec::new();
    let trimmed_len = text.trim_end().len();

    for cap in PRICE_RE.captures_iter(text) {
        if cap.name("plus").is_some() {
            continue; // tillegg, f.eks. "+5 kr havremelk"
        }
        if let Some(m) = cap.name("a").or_else(|| cap.name("b")) {
            if let Some(d) = parse_decimal(m.as_str()).filter(in_price_range) {
                strong.push(d);
            }
        } else if let Some(m) = cap.name("c") {
            let whole = cap.get(0).map(|g| g.end()).unwrap_or(0);
            let rest = &text[whole..];
            // Godta "45" sist på linjen, eller "45 / 55" der neste tegn er skilletegn.
            let at_end = whole >= trimmed_len || rest.trim_start().starts_with('/') || rest.trim_start().starts_with('|');
            let preceded_ok = text[..m.start()]
                .chars()
                .last()
                .map(|c| !c.is_alphanumeric() && c != '-' && c != ':')
                .unwrap_or(true);
            if at_end && preceded_ok {
                if let Some(d) = parse_decimal(m.as_str()).filter(in_price_range) {
                    bare.push(d);
                }
            }
        }
    }
    if strong.is_empty() {
        bare
    } else {
        strong
    }
}

pub fn parse_line(line: &str) -> Option<ParsedLine> {
    let coffee_type = detect_coffee_type(line)?;
    let (mut sizes_ml, without_sizes) = extract_sizes(line);
    let prices = extract_prices(&without_sizes);
    if coffee_type == "espresso" && sizes_ml.is_empty() {
        let l = line.to_lowercase();
        if l.contains("dobbel") || l.contains("double") || l.contains("doppio") {
            sizes_ml.push(60);
        }
    }
    Some(ParsedLine { coffee_type, prices, sizes_ml })
}

/// Gjør en tolket linje om til priskandidater. Tvetydige linjer gir ingen kandidater.
fn candidates_from(parsed: &ParsedLine, source_url: &str, context: &str) -> Vec<PriceCandidate> {
    let mk = |price: Decimal, size: Option<i32>| PriceCandidate {
        coffee_type: parsed.coffee_type,
        price_nok: price.round_dp(2),
        size_ml: size,
        source_url: source_url.to_string(),
        context: context.chars().take(200).collect(),
    };
    match (parsed.prices.len(), parsed.sizes_ml.len()) {
        (0, _) => vec![],
        (1, 0) => vec![mk(parsed.prices[0], None)],
        (1, 1) => vec![mk(parsed.prices[0], Some(parsed.sizes_ml[0]))],
        (p, s) if p == s => parsed
            .prices
            .iter()
            .zip(&parsed.sizes_ml)
            .map(|(pr, sz)| mk(*pr, Some(*sz)))
            .collect(),
        _ => vec![], // f.eks. "Cappuccino 45/55" uten størrelser – usikkert
    }
}

/// Tolker en hel menytekst (én vare per linje). Støtter også at prisen står
/// alene på linjen etter varenavnet.
pub fn parse_menu_text(text: &str, source_url: &str) -> Vec<PriceCandidate> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut found = Vec::new();

    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(mut parsed) = parse_line(line) {
            let mut context = line.to_string();
            if parsed.prices.is_empty() {
                if let Some(next) = lines.get(i + 1).filter(|n| PRICE_ONLY_LINE.is_match(n)) {
                    parsed.prices = extract_prices(next);
                    context = format!("{line} {next}");
                    i += 1;
                }
            }
            found.extend(candidates_from(&parsed, source_url, &context));
        }
        i += 1;
    }
    dedupe_candidates(found)
}

/// Samme type+størrelse med ulike priser på samme side er tvetydig og forkastes.
pub fn dedupe_candidates(cands: Vec<PriceCandidate>) -> Vec<PriceCandidate> {
    let mut groups: HashMap<(&'static str, Option<i32>), Vec<PriceCandidate>> = HashMap::new();
    for c in cands {
        groups.entry((c.coffee_type, c.size_ml)).or_default().push(c);
    }
    let mut out: Vec<PriceCandidate> = groups
        .into_values()
        .filter_map(|g| {
            let first = g[0].price_nok;
            g.iter().all(|c| c.price_nok == first).then(|| g[0].clone())
        })
        .collect();
    out.sort_by(|a, b| (a.coffee_type, a.size_ml).cmp(&(b.coffee_type, b.size_ml)));
    out
}

/// Normaliserer et kafénavn for sammenligning (små bokstaver, uten tegnsetting).
pub fn normalize_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normaliserer en nettadresse: legger til https:// og fjerner fragment.
pub fn normalize_website(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let with_scheme = if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else if raw.contains("://") || raw.contains(' ') {
        return None;
    } else {
        format!("https://{raw}")
    };
    let mut u = url::Url::parse(&with_scheme).ok()?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return None;
    }
    u.set_fragment(None);
    Some(u.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn detects_types() {
        assert_eq!(detect_coffee_type("Caffè latte"), Some("caffe_latte"));
        assert_eq!(detect_coffee_type("Cappucino 52,-"), Some("cappuccino"));
        assert_eq!(detect_coffee_type("Dagens kaffe 35"), Some("svart_kaffe"));
        assert_eq!(detect_coffee_type("Filterkaffe (V60)"), Some("filterkaffe"));
        assert_eq!(detect_coffee_type("Espresso 32"), Some("espresso"));
        assert_eq!(detect_coffee_type("Americano kr 45"), Some("americano"));
        assert_eq!(detect_coffee_type("Chai latte 58"), None);
        assert_eq!(detect_coffee_type("Iskaffe 55"), None);
        assert_eq!(detect_coffee_type("Kaffebønner 250 g 129,-"), None);
        assert_eq!(detect_coffee_type("Espresso macchiato 38"), None);
        assert_eq!(detect_coffee_type("Kaffekort 10 kopper 300"), None);
        assert_eq!(detect_coffee_type("Te 35"), None);
        assert_eq!(detect_coffee_type("Latte 49"), Some("caffe_latte"));
    }

    #[test]
    fn extracts_prices_in_common_formats() {
        assert_eq!(extract_prices("Cappuccino 52,-"), vec![d("52")]);
        assert_eq!(extract_prices("Cappuccino kr 52"), vec![d("52")]);
        assert_eq!(extract_prices("Cappuccino kr. 52,50"), vec![d("52.50")]);
        assert_eq!(extract_prices("Cappuccino 52 kr"), vec![d("52")]);
        assert_eq!(extract_prices("Cappuccino ........ 52"), vec![d("52")]);
        assert_eq!(extract_prices("Latte 49 NOK"), vec![d("49")]);
        assert_eq!(extract_prices("Cappuccino 45 / 55"), vec![d("45"), d("55")]);
        // Tall midt i linjen uten valutamarkør er ikke priser
        assert!(extract_prices("Åpent 7 dager i uka").is_empty());
        // Tillegg ignoreres
        assert_eq!(extract_prices("Latte 52,- (+5 kr havremelk)"), vec![d("52")]);
        // Utenfor gyldig intervall
        assert!(extract_prices("Kaffe 2026").is_empty());
        assert!(extract_prices("Kaffe 5 kr").is_empty());
    }

    #[test]
    fn sizes_are_parsed_and_not_mistaken_for_prices() {
        let p = parse_line("Caffè latte 0,4 l 59,-").unwrap();
        assert_eq!(p.sizes_ml, vec![400]);
        assert_eq!(p.prices, vec![d("59")]);
        let p = parse_line("Americano 33 cl 45").unwrap();
        assert_eq!(p.sizes_ml, vec![330]);
        assert_eq!(p.prices, vec![d("45")]);
        assert_eq!(size_to_ml("12", "oz"), Some(355));
        assert_eq!(size_to_ml("3", "l"), None);
    }

    #[test]
    fn double_espresso_gets_size() {
        let p = parse_line("Dobbel espresso 39").unwrap();
        assert_eq!(p.coffee_type, "espresso");
        assert_eq!(p.sizes_ml, vec![60]);
    }

    #[test]
    fn parses_menu_and_skips_ambiguous_lines() {
        let menu = "VARM DRIKKE\n\
            Dagens kaffe 35,-\n\
            Espresso 32\n\
            Cappuccino 45/55\n\
            Caffè latte 250 ml / 400 ml 52 / 62\n\
            Americano\n\
            kr 44\n\
            Chai latte 58\n\
            Kaffebønner 250 g 139,-\n\
            Åpningstider 07-17";
        let c = parse_menu_text(menu, "https://example.no/meny");
        let summary: Vec<(&str, Option<i32>, Decimal)> =
            c.iter().map(|c| (c.coffee_type, c.size_ml, c.price_nok)).collect();
        assert_eq!(
            summary,
            vec![
                ("americano", None, d("44")),
                ("caffe_latte", Some(250), d("52")),
                ("caffe_latte", Some(400), d("62")),
                ("espresso", None, d("32")),
                ("svart_kaffe", None, d("35")),
            ]
        );
        assert!(c.iter().all(|c| c.source_url == "https://example.no/meny"));
    }

    #[test]
    fn conflicting_prices_are_dropped() {
        let menu = "Cappuccino 49\nCappuccino 55";
        assert!(parse_menu_text(menu, "u").is_empty());
        let menu = "Cappuccino 49\nCappuccino 49,-";
        assert_eq!(parse_menu_text(menu, "u").len(), 1);
    }

    #[test]
    fn normalizes_names_and_websites() {
        assert_eq!(normalize_name("  Dromedar Kaffebar – Bakklandet! "), "dromedar kaffebar bakklandet");
        assert_eq!(normalize_website("example.no/meny#top").as_deref(), Some("https://example.no/meny"));
        assert_eq!(normalize_website("ftp://x.no"), None);
        assert_eq!(normalize_website(""), None);
    }
}
