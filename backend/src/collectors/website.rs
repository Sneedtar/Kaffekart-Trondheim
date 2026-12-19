//! Henter priser fra kaféenes egne offentlige nettsider og menyer.
//!
//! - Respekterer robots.txt og Crawl-delay (se [`super::http`]).
//! - Maks `max_pages_per_site` sider per kafé, kun samme domene.
//! - Hopper over sosiale medier (vilkårene deres forbyr skraping).
//! - Kun priser som tolkes entydig lagres (se [`crate::services::normalize`]).

use ego_tree::NodeRef;
use futures::stream::{self, StreamExt};
use scraper::{Html, Node, Selector};
use url::Url;

use super::http::FetchError;
use super::CollectorOutcome;
use crate::database;
use crate::models::PriceCandidate;
use crate::services::{normalize, prices};
use crate::AppState;

const BLOCKED_HOSTS: &[&str] = &[
    "facebook.com", "instagram.com", "tiktok.com", "linktr.ee", "google.com", "goo.gl",
    "tripadvisor.com", "tripadvisor.no", "foodora.no", "wolt.com", "x.com", "twitter.com",
];

const MENU_HINTS: &[&str] = &[
    "meny", "menu", "priser", "prisliste", "drikke", "drinks", "kaffe", "coffee", "kafe", "cafe", "café",
];

const SKIP_TAGS: &[&str] = &["script", "style", "noscript", "svg", "template", "head", "iframe", "nav", "footer", "form"];

const BLOCK_TAGS: &[&str] = &[
    "p", "div", "li", "ul", "ol", "tr", "table", "section", "article", "header", "main", "aside",
    "h1", "h2", "h3", "h4", "h5", "h6", "br", "dt", "dd", "dl", "hr", "figure", "figcaption", "blockquote",
];

pub fn is_blocked_host(host: &str) -> bool {
    let host = host.trim_start_matches("www.");
    BLOCKED_HOSTS.iter().any(|b| host == *b || host.ends_with(&format!(".{b}")))
}

fn walk(node: NodeRef<'_, Node>, out: &mut String) {
    match node.value() {
        Node::Text(t) => {
            let s = t.trim();
            if !s.is_empty() {
                if !out.ends_with([' ', '\n']) && !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&s.split_whitespace().collect::<Vec<_>>().join(" "));
            }
        }
        Node::Element(el) => {
            let name = el.name();
            if SKIP_TAGS.contains(&name) {
                return;
            }
            let block = BLOCK_TAGS.contains(&name);
            if block && !out.ends_with('\n') {
                out.push('\n');
            }
            for child in node.children() {
                walk(child, out);
            }
            if block && !out.ends_with('\n') {
                out.push('\n');
            } else if matches!(name, "td" | "th" | "span") && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        }
        _ => {
            for child in node.children() {
                walk(child, out);
            }
        }
    }
}

/// Gjør HTML om til tekst med én blokk per linje (tabellrader samles på én linje).
pub fn html_to_text(html: &str) -> String {
    let doc = Html::parse_document(html);
    let mut out = String::new();
    walk(doc.tree.root(), &mut out);
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Finner lenker på samme domene som sannsynligvis peker til meny/priser.
pub fn find_menu_links(html: &str, base: &Url, max: usize) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse("a[href]") else { return vec![] };
    let base_host = base.host_str().unwrap_or_default().trim_start_matches("www.").to_string();
    let mut out: Vec<Url> = Vec::new();

    for a in doc.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        let Ok(mut url) = base.join(href) else { continue };
        url.set_fragment(None);
        let host = url.host_str().unwrap_or_default().trim_start_matches("www.").to_string();
        if host != base_host || !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        let path = url.path().to_lowercase();
        if path.ends_with(".pdf") || path.ends_with(".jpg") || path.ends_with(".png") {
            continue; // PDF/bilder tolkes ikke (ennå)
        }
        let text = a.text().collect::<String>().to_lowercase();
        let hit = MENU_HINTS.iter().any(|h| path.contains(h) || text.contains(h));
        if hit && url != *base && !out.contains(&url) {
            out.push(url);
            if out.len() >= max {
                break;
            }
        }
    }
    out
}

/// Henter og tolker én kafés nettside. Returnerer priskandidater.
pub async fn collect_site(state: &AppState, website: &str) -> Result<Vec<PriceCandidate>, FetchError> {
    let base = Url::parse(website).map_err(|_| FetchError::InvalidUrl(website.into()))?;
    if base.host_str().map(is_blocked_host).unwrap_or(true) {
        return Ok(vec![]);
    }
    let max_pages = state.config.collectors.max_pages_per_site;
    let home = state.http.get_page(&base).await?;

    let mut candidates = normalize::parse_menu_text(&html_to_text(&home), base.as_str());
    for link in find_menu_links(&home, &base, max_pages.saturating_sub(1)) {
        match state.http.get_page(&link).await {
            Ok(body) => candidates.extend(normalize::parse_menu_text(&html_to_text(&body), link.as_str())),
            Err(e) => tracing::debug!(url = %link, error = %e, "kunne ikke hente menyside"),
        }
    }
    // Hvis samme vare har ulik pris på ulike sider, er det tvetydig.
    Ok(normalize::dedupe_candidates(candidates))
}

pub async fn collect(state: &AppState) -> anyhow::Result<CollectorOutcome> {
    let sites = database::cafes::with_websites(&state.pool).await?;
    if sites.is_empty() {
        return Ok(CollectorOutcome::skipped("ingen kaféer med nettside ennå"));
    }
    let concurrency = state.config.collectors.max_concurrency;
    tracing::info!(sites = sites.len(), concurrency, "nettsider: starter innhenting");

    let results: Vec<_> = stream::iter(sites)
        .map(|(cafe_id, name, website)| async move {
            let res = collect_site(state, &website).await;
            (cafe_id, name, website, res)
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;

    let (mut found, mut saved, mut failed, mut blocked) = (0, 0, 0, 0);
    for (cafe_id, name, website, res) in results {
        match res {
            Ok(cands) => {
                found += cands.len() as i32;
                for c in &cands {
                    match prices::save_collected(&state.pool, cafe_id, c, "website").await {
                        Ok(true) => saved += 1,
                        Ok(false) => {}
                        Err(e) => tracing::warn!(cafe_id, error = %e, "kunne ikke lagre pris"),
                    }
                }
                if !cands.is_empty() {
                    tracing::info!(%name, count = cands.len(), "nettside: fant priser");
                }
            }
            Err(FetchError::Disallowed(_)) => blocked += 1,
            Err(e) => {
                failed += 1;
                tracing::debug!(%name, %website, error = %e, "nettside: feilet");
            }
        }
    }

    Ok(CollectorOutcome {
        found,
        saved,
        partial: failed > 0,
        message: Some(format!("{saved} priser lagret, {failed} sider feilet, {blocked} blokkert av robots.txt")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"<html><head><title>Kafé</title><script>var price = "Cappuccino 1";</script></head>
    <body>
      <nav><a href="/meny">Meny</a> <a href="/om-oss">Om oss</a> <a href="https://instagram.com/x">IG</a></nav>
      <main>
        <h2>Varm drikke</h2>
        <ul>
          <li><span>Dagens kaffe</span> <span>35,-</span></li>
          <li><span>Cappuccino</span><span class="price">52</span></li>
        </ul>
        <table><tr><td>Caffè latte</td><td>0,4 l</td><td>kr 58</td></tr></table>
        <p>Åpent 7 dager i uka</p>
        <a href="/drikke#varm">Se hele drikkekartet</a>
        <a href="https://annet-domene.no/meny">Ekstern</a>
        <a href="/meny.pdf">PDF-meny</a>
      </main>
      <footer>Cappuccino 99</footer>
    </body></html>"#;

    #[test]
    fn extracts_text_blocks() {
        let text = html_to_text(HTML);
        assert!(text.contains("Dagens kaffe 35,-"), "{text}");
        assert!(text.contains("Cappuccino 52"), "{text}");
        assert!(text.contains("Caffè latte 0,4 l kr 58"), "{text}");
        assert!(!text.contains("var price"));
        assert!(!text.contains("99"), "footer skal ignoreres");
    }

    #[test]
    fn parses_prices_from_html() {
        let c = normalize::parse_menu_text(&html_to_text(HTML), "https://kafe.no/");
        let got: Vec<_> = c.iter().map(|c| (c.coffee_type, c.size_ml, c.price_nok.to_string())).collect();
        assert_eq!(
            got,
            vec![
                ("caffe_latte", Some(400), "58".to_string()),
                ("cappuccino", None, "52".to_string()),
                ("svart_kaffe", None, "35".to_string()),
            ]
        );
    }

    #[test]
    fn finds_same_domain_menu_links() {
        let base = Url::parse("https://www.kafe.no/").unwrap();
        let links: Vec<String> = find_menu_links(HTML, &base, 5).iter().map(|u| u.to_string()).collect();
        assert_eq!(links, vec!["https://www.kafe.no/meny", "https://www.kafe.no/drikke"]);
    }

    #[test]
    fn blocks_social_media() {
        assert!(is_blocked_host("www.facebook.com"));
        assert!(is_blocked_host("m.facebook.com"));
        assert!(!is_blocked_host("kafe.no"));
    }
}
