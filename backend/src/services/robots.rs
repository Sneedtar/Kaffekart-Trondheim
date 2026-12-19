//! Minimal, konservativ robots.txt-tolker.
//!
//! Støtter `User-agent`, `Allow`, `Disallow` (med `*` og `$`) og `Crawl-delay`.
//! Regel med lengst treff vinner; ved likhet vinner `Allow` (Google-semantikk).

use std::time::Duration;

/// (user-agents, regler, crawl-delay)
type Group = (Vec<String>, Vec<(bool, String)>, Option<f64>);

#[derive(Debug, Clone, Default)]
pub struct Robots {
    rules: Vec<(bool, String)>, // (allow, mønster)
    pub crawl_delay: Option<Duration>,
}

impl Robots {
    /// Tillater alt (brukes når robots.txt ikke finnes, dvs. 404).
    pub fn allow_all() -> Self {
        Self::default()
    }

    /// Nekter alt (brukes ved 401/403 eller 5xx på robots.txt – vær forsiktig).
    pub fn deny_all() -> Self {
        Self { rules: vec![(false, "/".into())], crawl_delay: None }
    }

    /// Tolker robots.txt for gitt user-agent-token (f.eks. "KaffekartTrondheim").
    pub fn parse(body: &str, agent_token: &str) -> Self {
        let token = agent_token.to_lowercase();
        // Grupper: (agenter, regler, crawl-delay)
        let mut groups: Vec<Group> = Vec::new();
        let mut last_was_agent = false;

        for raw in body.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else { continue };
            let key = key.trim().to_lowercase();
            let value = value.trim();
            match key.as_str() {
                "user-agent" => {
                    if !last_was_agent || groups.is_empty() {
                        groups.push((Vec::new(), Vec::new(), None));
                    }
                    if let Some(g) = groups.last_mut() {
                        g.0.push(value.to_lowercase());
                    }
                    last_was_agent = true;
                }
                "allow" | "disallow" => {
                    last_was_agent = false;
                    if let Some(g) = groups.last_mut() {
                        if !value.is_empty() {
                            g.1.push((key == "allow", value.to_string()));
                        }
                    }
                }
                "crawl-delay" => {
                    last_was_agent = false;
                    if let Some(g) = groups.last_mut() {
                        g.2 = value.parse().ok();
                    }
                }
                _ => {}
            }
        }

        let specific: Vec<_> = groups
            .iter()
            .filter(|g| g.0.iter().any(|a| a != "*" && token.contains(a.as_str())))
            .collect();
        let chosen: Vec<_> = if specific.is_empty() {
            groups.iter().filter(|g| g.0.iter().any(|a| a == "*")).collect()
        } else {
            specific
        };

        let mut rules = Vec::new();
        let mut delay = None;
        for g in chosen {
            rules.extend(g.1.iter().cloned());
            if let Some(d) = g.2 {
                delay = Some(Duration::from_secs_f64(d.clamp(0.0, 60.0)));
            }
        }
        Self { rules, crawl_delay: delay }
    }

    pub fn is_allowed(&self, path: &str) -> bool {
        let path = if path.is_empty() { "/" } else { path };
        let mut best: Option<(usize, bool)> = None;
        for (allow, pattern) in &self.rules {
            if pattern_matches(pattern, path) {
                let len = pattern.len();
                best = match best {
                    Some((l, a)) if l > len || (l == len && a) => Some((l, a)),
                    _ => Some((len, *allow)),
                };
            }
        }
        best.map(|(_, allow)| allow).unwrap_or(true)
    }
}

fn pattern_matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if part.is_empty() {
            continue;
        } else {
            match path[pos..].find(part) {
                Some(idx) => pos += idx + part.len(),
                None => return false,
            }
        }
    }
    if anchored {
        // Med `$` må mønsteret dekke hele stien (siste del må treffe slutten).
        let last = parts.last().copied().unwrap_or("");
        return if parts.len() == 1 { path == pattern } else { path.ends_with(last) };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const TXT: &str = "\
User-agent: *
Disallow: /admin
Disallow: /*.pdf$
Allow: /admin/public
Crawl-delay: 5

User-agent: BadBot
Disallow: /

User-agent: KaffekartTrondheim
Disallow: /handlekurv
";

    #[test]
    fn generic_rules_apply() {
        let r = Robots::parse(TXT, "SomeOtherBot");
        assert!(r.is_allowed("/meny"));
        assert!(!r.is_allowed("/admin/settings"));
        assert!(r.is_allowed("/admin/public/info"));
        assert!(!r.is_allowed("/files/meny.pdf"));
        assert!(r.is_allowed("/files/meny.pdf?x=1"));
        assert_eq!(r.crawl_delay, Some(Duration::from_secs(5)));
    }

    #[test]
    fn specific_group_overrides_generic() {
        let r = Robots::parse(TXT, "kaffekarttrondheim/0.1");
        assert!(r.is_allowed("/admin"));
        assert!(!r.is_allowed("/handlekurv/1"));
        assert_eq!(r.crawl_delay, None);
    }

    #[test]
    fn deny_and_allow_all() {
        assert!(!Robots::parse(TXT, "BadBot").is_allowed("/"));
        assert!(!Robots::deny_all().is_allowed("/meny"));
        assert!(Robots::allow_all().is_allowed("/meny"));
        assert!(Robots::parse("", "x").is_allowed("/"));
    }
}
