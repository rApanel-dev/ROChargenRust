//! Caché en memoria de imágenes ya generadas, con un tope en bytes. Al
//! llenarse se descarta la que se usó hace más tiempo.

use std::collections::HashMap;
use std::sync::Arc;

pub struct ByteCache {
    map: HashMap<String, (Arc<Vec<u8>>, u64)>,
    bytes: usize,
    capacity: usize,
    tick: u64,
}

impl ByteCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::new(),
            bytes: 0,
            capacity,
            tick: 0,
        }
    }

    pub fn get(&mut self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(key).map(|(data, used)| {
            *used = tick;
            Arc::clone(data)
        })
    }

    /// Guarda una imagen. Las que pasan de un octavo de la caché no se
    /// guardan, para que una sola no la vacíe.
    pub fn insert(&mut self, key: String, data: Arc<Vec<u8>>) {
        let size = data.len() + key.len();
        if size > self.capacity / 8 || self.map.contains_key(&key) {
            return;
        }
        while self.bytes + size > self.capacity {
            let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((d, _)) = self.map.remove(&oldest) {
                self.bytes -= d.len() + oldest.len();
            }
        }
        self.tick += 1;
        self.bytes += size;
        self.map.insert(key, (data, self.tick));
    }

    /// Vacía la caché (al recargar el cliente).
    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respeta_el_tope_y_descarta_la_mas_vieja() {
        let mut c = ByteCache::new(800);
        let d = |n: usize| Arc::new(vec![0u8; n]);
        c.insert("a".into(), d(99));
        c.insert("b".into(), d(99));
        assert!(c.get("a").is_some()); // «a» se usó después que «b»
        for k in ["c", "d", "e", "f", "g", "h", "i"] {
            c.insert(k.into(), d(99));
        }
        assert!(c.bytes() <= 800);
        assert!(c.get("b").is_none(), "la menos usada salió primero");
        c.insert("grande".into(), d(200));
        assert!(c.get("grande").is_none(), "más de un octavo: no se guarda");
        let mut vacia = ByteCache::new(0);
        vacia.insert("x".into(), d(1));
        assert!(vacia.is_empty());
    }
}
