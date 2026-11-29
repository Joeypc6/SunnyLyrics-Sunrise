//! The in-memory lyrics cache (spec 01 "Cache"): the last 64 songs, least recently used out. Never on disk.

pub const CAPACITY: usize = 64;

pub struct Lru<V> {
    items: Vec<(String, V)>,
    cap: usize,
}

impl<V: Clone> Default for Lru<V> {
    fn default() -> Self {
        Self { items: Vec::new(), cap: CAPACITY }
    }
}

impl<V: Clone> Lru<V> {
    pub fn get(&mut self, key: &str) -> Option<V> {
        let i = self.items.iter().position(|(k, _)| k == key)?;
        let e = self.items.remove(i);
        let v = e.1.clone();
        self.items.push(e);
        Some(v)
    }

    pub fn put(&mut self, key: String, v: V) {
        self.items.retain(|(k, _)| *k != key);
        self.items.push((key, v));
        if self.items.len() > self.cap {
            self.items.remove(0);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_cac_1_lru() {
        let mut c = Lru::<u32>::default();
        for i in 0..65 {
            c.put(format!("s{i}"), i);
        }
        assert_eq!(c.len(), 64);
        assert_eq!(c.get("s0"), None);
        assert_eq!(c.get("s1"), Some(1));
        c.put("new".into(), 99);
        // s1 was touched, so s2 went.
        assert_eq!(c.get("s2"), None);
        assert_eq!(c.get("s1"), Some(1));
    }
}
