//! Enkel trådsikker TTL-cache. Brukes både for API-svar og HTTP-svar i collectors.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::RwLock;
use std::time::{Duration, Instant};

pub struct TtlCache<K, V> {
    ttl: Duration,
    max_entries: usize,
    inner: RwLock<HashMap<K, (Instant, V)>>,
}

impl<K: Eq + Hash + Clone, V: Clone> TtlCache<K, V> {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self { ttl, max_entries, inner: RwLock::new(HashMap::new()) }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let guard = self.inner.read().ok()?;
        let (at, v) = guard.get(key)?;
        (at.elapsed() < self.ttl).then(|| v.clone())
    }

    pub fn insert(&self, key: K, value: V) {
        let Ok(mut guard) = self.inner.write() else { return };
        if guard.len() >= self.max_entries {
            let ttl = self.ttl;
            guard.retain(|_, (at, _)| at.elapsed() < ttl);
            if guard.len() >= self.max_entries {
                // Fortsatt fullt: fjern den eldste oppføringen.
                if let Some(oldest) = guard.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
                    guard.remove(&oldest);
                }
            }
        }
        guard.insert(key, (Instant::now(), value));
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.write() {
            guard.clear();
        }
    }

    pub fn len(&self) -> usize {
        self.inner.read().map(|g| g.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expires_and_evicts() {
        let c = TtlCache::new(Duration::from_millis(30), 2);
        c.insert("a", 1);
        c.insert("b", 2);
        c.insert("c", 3);
        assert_eq!(c.len(), 2);
        assert_eq!(c.get(&"c"), Some(3));
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(c.get(&"c"), None);
        c.clear();
        assert!(c.is_empty());
    }
}
