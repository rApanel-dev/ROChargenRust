//! Animaciones (`.act`): qué imagen del SPR se dibuja, dónde y cómo, en cada
//! fotograma de cada acción.
//!
//! Estructura:
//! - `"AC"`, versión (byte menor, byte mayor), cantidad de acciones (u16) y 10
//!   bytes reservados.
//! - Cada acción: cantidad de fotogramas (u32). Cada fotograma: 32 bytes sin
//!   uso, cantidad de capas (u32) y las capas: x, y, imagen, espejo (i32 cada
//!   uno) y, desde la 2.0, color (RGBA), escala (una desde la 2.0; X e Y desde
//!   la 2.4), ángulo y tipo de imagen (i32); desde la 2.5, ancho y alto.
//! - Desde la 2.0, cada fotograma tiene un evento (i32, -1 = ninguno). Desde
//!   la 2.3, puntos de anclaje: cantidad (u32) y, por cada uno, 4 bytes sin
//!   uso, x, y y atributo (i32).
//! - Desde la 2.1, al final: nombres de eventos (u32 + 40 bytes cada uno).
//!   Desde la 2.2, una demora por acción (f32, en unidades de 25 ms).
//!
//! Las acciones de un personaje van de 8 en 8 (una por dirección).

use crate::error::{format_error, Error, Result};
use crate::reader::Reader;

/// Demora por defecto entre fotogramas, en milisegundos.
pub const DEFAULT_DELAY_MS: f32 = 150.0;

/// Una capa de un fotograma: una imagen del SPR con su posición y efectos.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub x: i32,
    pub y: i32,
    /// Índice de imagen en el SPR (-1 = ninguna).
    pub sprite: i32,
    pub mirror: bool,
    /// Color multiplicador (R, G, B, A).
    pub color: [u8; 4],
    pub scale: [f32; 2],
    /// Ángulo en grados.
    pub angle: i32,
    /// 0 = imagen con paleta, 1 = imagen RGBA.
    pub sprite_type: i32,
    pub width: i32,
    pub height: i32,
}

/// Punto de anclaje: dónde se encaja otra parte (por ejemplo, la cabeza).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub x: i32,
    pub y: i32,
    pub attr: i32,
}

/// Un fotograma.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub layers: Vec<Layer>,
    /// Evento (sonido) del fotograma; -1 = ninguno.
    pub event: i32,
    pub anchors: Vec<Anchor>,
}

/// Una acción (por ejemplo, «caminar hacia el sur»).
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub motions: Vec<Motion>,
    /// Milisegundos entre fotogramas.
    pub delay_ms: f32,
}

/// Un archivo ACT completo.
#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    /// (mayor, menor), por ejemplo (2, 5).
    pub version: (u8, u8),
    pub actions: Vec<Action>,
    pub events: Vec<String>,
}

impl Act {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data, "ACT");
        if r.take(2)? != b"AC" {
            return Err(format_error("ACT", "firma inválida: no es un ACT"));
        }
        let minor = r.u8()?;
        let major = r.u8()?;
        let v = u16::from(major) << 8 | u16::from(minor);
        if !(0x0100..=0x0205).contains(&v) {
            return Err(Error::UnsupportedVersion {
                format: "ACT",
                version: format!("{major}.{minor}"),
            });
        }

        let action_count = r.u16()? as usize;
        r.skip(10)?;
        let action_count = r.count(action_count, 4)?;

        let mut actions = Vec::with_capacity(action_count);
        for _ in 0..action_count {
            let motion_count = r.u32()? as usize;
            let motion_count = r.count(motion_count, 36)?;
            let mut motions = Vec::with_capacity(motion_count);
            for _ in 0..motion_count {
                motions.push(read_motion(&mut r, v)?);
            }
            actions.push(Action {
                motions,
                delay_ms: DEFAULT_DELAY_MS,
            });
        }

        let mut events = Vec::new();
        if v >= 0x0201 && r.remaining() >= 4 {
            let count = r.u32()? as usize;
            let count = r.count(count, 40)?;
            for _ in 0..count {
                let raw = r.take(40)?;
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                let (name, _, _) = encoding_rs::EUC_KR.decode(&raw[..end]);
                events.push(name.into_owned());
            }
        }

        if v >= 0x0202 {
            for action in &mut actions {
                if r.remaining() < 4 {
                    break;
                }
                let delay = r.f32()? * 25.0;
                if delay.is_finite() && delay > 0.0 {
                    action.delay_ms = delay;
                }
            }
        }

        Ok(Self {
            version: (major, minor),
            actions,
            events,
        })
    }

    /// Fotograma `motion` de la acción `action`, si existe.
    pub fn motion(&self, action: usize, motion: usize) -> Option<&Motion> {
        self.actions.get(action)?.motions.get(motion)
    }
}

fn read_motion(r: &mut Reader<'_>, v: u16) -> Result<Motion> {
    r.skip(32)?;
    let layer_count = r.u32()? as usize;
    let layer_count = r.count(layer_count, 16)?;
    let mut layers = Vec::with_capacity(layer_count);
    for _ in 0..layer_count {
        let mut layer = Layer {
            x: r.i32()?,
            y: r.i32()?,
            sprite: r.i32()?,
            mirror: r.i32()? != 0,
            color: [255; 4],
            scale: [1.0, 1.0],
            angle: 0,
            sprite_type: 0,
            width: 0,
            height: 0,
        };
        if v >= 0x0200 {
            let c = r.take(4)?;
            layer.color = [c[0], c[1], c[2], c[3]];
            let sx = r.f32()?;
            let sy = if v >= 0x0204 { r.f32()? } else { sx };
            layer.scale = [sx, sy];
            layer.angle = r.i32()?;
            layer.sprite_type = r.i32()?;
            if v >= 0x0205 {
                layer.width = r.i32()?;
                layer.height = r.i32()?;
            }
        }
        layers.push(layer);
    }

    let event = if v >= 0x0200 { r.i32()? } else { -1 };

    let mut anchors = Vec::new();
    if v >= 0x0203 {
        let count = r.u32()? as usize;
        let count = r.count(count, 16)?;
        for _ in 0..count {
            r.skip(4)?;
            anchors.push(Anchor {
                x: r.i32()?,
                y: r.i32()?,
                attr: r.i32()?,
            });
        }
    }

    Ok(Motion {
        layers,
        event,
        anchors,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn push_i32(d: &mut Vec<u8>, v: i32) {
        d.extend_from_slice(&v.to_le_bytes());
    }

    /// ACT 2.5 de prueba: 2 acciones; la primera con un fotograma de 1 capa y
    /// un anclaje; la segunda sin fotogramas. Un evento y las demoras.
    pub(crate) fn build_act() -> Vec<u8> {
        let mut d = b"AC".to_vec();
        d.extend_from_slice(&[5, 2]); // 2.5
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&[0u8; 10]);
        // Acción 0
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&[0u8; 32]);
        d.extend_from_slice(&1u32.to_le_bytes());
        for v in [-5, 12, 3, 1] {
            push_i32(&mut d, v);
        }
        d.extend_from_slice(&[255, 128, 64, 255]);
        d.extend_from_slice(&1.5f32.to_le_bytes());
        d.extend_from_slice(&2.0f32.to_le_bytes());
        for v in [90, 0, 40, 60] {
            push_i32(&mut d, v);
        }
        push_i32(&mut d, 0); // evento
        d.extend_from_slice(&1u32.to_le_bytes()); // anclajes
        for v in [0, 7, -30, 0] {
            push_i32(&mut d, v);
        }
        // Acción 1: sin fotogramas
        d.extend_from_slice(&0u32.to_le_bytes());
        // Eventos
        d.extend_from_slice(&1u32.to_le_bytes());
        let mut nombre = [0u8; 40];
        nombre[..9].copy_from_slice(b"atk.wav\0\0");
        d.extend_from_slice(&nombre);
        // Demoras
        d.extend_from_slice(&4.0f32.to_le_bytes());
        d.extend_from_slice(&6.0f32.to_le_bytes());
        d
    }

    #[test]
    fn lee_act_2_5() {
        let act = Act::parse(&build_act()).unwrap();
        assert_eq!(act.version, (2, 5));
        assert_eq!(act.actions.len(), 2);
        let m = act.motion(0, 0).unwrap();
        assert_eq!(m.layers.len(), 1);
        let l = &m.layers[0];
        assert_eq!((l.x, l.y, l.sprite, l.mirror), (-5, 12, 3, true));
        assert_eq!(l.color, [255, 128, 64, 255]);
        assert_eq!(l.scale, [1.5, 2.0]);
        assert_eq!((l.angle, l.width, l.height), (90, 40, 60));
        assert_eq!(
            m.anchors,
            [Anchor {
                x: 7,
                y: -30,
                attr: 0
            }]
        );
        assert_eq!(act.events, ["atk.wav"]);
        assert_eq!(act.actions[0].delay_ms, 100.0);
        assert_eq!(act.actions[1].delay_ms, 150.0);
        assert!(act.motion(1, 0).is_none());
    }

    #[test]
    fn no_se_cae_con_bytes_al_azar() {
        let base = build_act();
        let mut s = 99u32;
        for _ in 0..2000 {
            let mut d = base.clone();
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            let pos = (s as usize) % d.len();
            d[pos] = (s >> 16) as u8;
            let corte = (s as usize >> 3) % (d.len() + 1);
            let _ = Act::parse(&d);
            let _ = Act::parse(&d[..corte]);
        }
    }
}
