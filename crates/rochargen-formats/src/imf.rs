//! Archivos IMF: el orden de dibujo cuerpo/cabeza por acción y fotograma.
//!
//! Algunas clases dibujan la cabeza detrás del cuerpo en ciertos fotogramas
//! (por ejemplo, al mirar hacia atrás). El IMF lo indica con una prioridad por
//! capa, acción y fotograma, más un desplazamiento.
//!
//! Estructura: versión (f32), suma de control (i32), último índice de capa
//! (u32) y, por cada capa: cantidad de acciones (u32); por cada acción:
//! cantidad de fotogramas (u32); por cada fotograma: prioridad, cx y cy (i32).

use crate::error::Result;
use crate::reader::Reader;

/// Prioridad y desplazamiento de una capa en un fotograma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImfEntry {
    pub priority: i32,
    pub cx: i32,
    pub cy: i32,
}

/// Un archivo IMF: `layers[capa][acción][fotograma]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Imf {
    pub version: f32,
    pub checksum: i32,
    pub layers: Vec<Vec<Vec<ImfEntry>>>,
}

impl Imf {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data, "IMF");
        let version = r.f32()?;
        let checksum = r.i32()?;
        let last = r.u32()? as usize;
        let layer_count = r.count(last.saturating_add(1), 4)?;

        let mut layers = Vec::with_capacity(layer_count);
        for _ in 0..layer_count {
            let action_count = r.u32()? as usize;
            let action_count = r.count(action_count, 4)?;
            let mut actions = Vec::with_capacity(action_count);
            for _ in 0..action_count {
                let motion_count = r.u32()? as usize;
                let motion_count = r.count(motion_count, 12)?;
                let mut motions = Vec::with_capacity(motion_count);
                for _ in 0..motion_count {
                    motions.push(ImfEntry {
                        priority: r.i32()?,
                        cx: r.i32()?,
                        cy: r.i32()?,
                    });
                }
                actions.push(motions);
            }
            layers.push(actions);
        }
        Ok(Self {
            version,
            checksum,
            layers,
        })
    }

    pub fn entry(&self, layer: usize, action: usize, motion: usize) -> Option<ImfEntry> {
        self.layers.get(layer)?.get(action)?.get(motion).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_imf() {
        let mut d = Vec::new();
        d.extend_from_slice(&1.01f32.to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes()); // 2 capas
        for prioridad in [0i32, 1] {
            d.extend_from_slice(&1u32.to_le_bytes()); // 1 acción
            d.extend_from_slice(&1u32.to_le_bytes()); // 1 fotograma
            for v in [prioridad, 2, -3] {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        let imf = Imf::parse(&d).unwrap();
        assert_eq!(imf.layers.len(), 2);
        assert_eq!(
            imf.entry(1, 0, 0),
            Some(ImfEntry {
                priority: 1,
                cx: 2,
                cy: -3
            })
        );
        assert_eq!(imf.entry(2, 0, 0), None);
        let _ = Imf::parse(&d[..10]);
    }
}
