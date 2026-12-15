//! Sprites (`.spr`): las imágenes de cada parte de un personaje.
//!
//! Estructura:
//! - `"SP"`, versión (byte menor, byte mayor), cantidad de imágenes con paleta
//!   (u16) y, desde la 2.0, cantidad de imágenes RGBA (u16).
//! - Imágenes con paleta: ancho y alto (u16). Desde la 2.1 los píxeles vienen
//!   comprimidos con RLE: tamaño (u16) y datos, donde un 0 seguido de N
//!   significa N píxeles transparentes.
//! - Imágenes RGBA: ancho, alto y 4 bytes por píxel (A, B, G, R), de abajo
//!   hacia arriba.
//! - Desde la 1.1, la paleta (1024 bytes) al final del archivo.
//!   Algunos sprites hechos con herramientas de terceros que solo traen
//!   imágenes RGBA la omiten: el cliente no la necesita y aquí es opcional.

use crate::error::{format_error, Error, Result};
use crate::pal::{Palette, PALETTE_SIZE};
use crate::reader::Reader;

/// Imagen con paleta: un índice de color por píxel, de arriba hacia abajo.
#[derive(Debug, Clone)]
pub struct IndexedFrame {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

/// Imagen RGBA (ya convertida a R, G, B, A y de arriba hacia abajo).
#[derive(Debug, Clone)]
pub struct RgbaFrame {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

/// Un sprite completo.
#[derive(Debug, Clone)]
pub struct Sprite {
    /// (mayor, menor), por ejemplo (2, 1).
    pub version: (u8, u8),
    pub indexed: Vec<IndexedFrame>,
    pub rgba: Vec<RgbaFrame>,
    pub palette: Option<Palette>,
}

/// Imagen lista para usar: RGBA de arriba hacia abajo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn decode_rle(data: &[u8], size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size);
    let mut i = 0;
    while i < data.len() && out.len() < size {
        let b = data[i];
        i += 1;
        if b == 0 {
            let count = data.get(i).copied().unwrap_or(0) as usize;
            i += 1;
            out.resize((out.len() + count).min(size), 0);
        } else {
            out.push(b);
        }
    }
    out.resize(size, 0);
    out
}

impl Sprite {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data, "SPR");
        if r.take(2)? != b"SP" {
            return Err(format_error("SPR", "firma inválida: no es un SPR"));
        }
        let minor = r.u8()?;
        let major = r.u8()?;
        let v = u16::from(major) << 8 | u16::from(minor);
        if !(0x0100..=0x0201).contains(&v) {
            return Err(Error::UnsupportedVersion {
                format: "SPR",
                version: format!("{major}.{minor}"),
            });
        }

        let indexed_count = r.u16()? as usize;
        let rgba_count = if v >= 0x0200 { r.u16()? as usize } else { 0 };

        let mut palette_len = if v >= 0x0101 { PALETTE_SIZE } else { 0 };
        // Sin imágenes con paleta, la paleta no se usa: algunos sprites no la
        // traen o la traen cortada (`소년모로크수하`, oficial). Se omite si tras
        // las imágenes RGBA queda menos de una paleta completa.
        if palette_len > 0
            && indexed_count == 0
            && rgba_end(data, r.pos(), rgba_count)
                .is_some_and(|end| data.len() - end < PALETTE_SIZE)
        {
            palette_len = 0;
        }
        if data.len() < r.pos() + palette_len {
            return Err(format_error("SPR", "falta la paleta al final del archivo"));
        }
        let body_end = data.len() - palette_len;
        let mut body = Reader::new(&data[..body_end], "SPR");
        body.seek(r.pos())?;

        let indexed_count = body.count(indexed_count, 4)?;
        let mut indexed = Vec::with_capacity(indexed_count);
        for _ in 0..indexed_count {
            let width = body.u16()?;
            let height = body.u16()?;
            let size = usize::from(width) * usize::from(height);
            let pixels = if v >= 0x0201 {
                let packed = body.u16()? as usize;
                decode_rle(body.take(packed)?, size)
            } else {
                body.take(size)?.to_vec()
            };
            indexed.push(IndexedFrame {
                width,
                height,
                pixels,
            });
        }

        let rgba_count = body.count(rgba_count, 4)?;
        let mut rgba = Vec::with_capacity(rgba_count);
        for _ in 0..rgba_count {
            let width = body.u16()?;
            let height = body.u16()?;
            let (w, h) = (usize::from(width), usize::from(height));
            let raw = body.take(w * h * 4)?;
            let mut pixels = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let row = h - 1 - y;
                for x in 0..w {
                    let p = &raw[(row * w + x) * 4..(row * w + x) * 4 + 4];
                    pixels.extend_from_slice(&[p[3], p[2], p[1], p[0]]);
                }
            }
            rgba.push(RgbaFrame {
                width,
                height,
                pixels,
            });
        }

        let palette = if palette_len > 0 {
            Some(Palette::parse(&data[body_end..])?)
        } else {
            None
        };
        Ok(Self {
            version: (major, minor),
            indexed,
            rgba,
            palette,
        })
    }

    /// Cantidad total de imágenes (primero las de paleta, luego las RGBA).
    pub fn frame_count(&self) -> usize {
        self.indexed.len() + self.rgba.len()
    }

    /// Imagen `index` en RGBA. Las imágenes con paleta usan `palette` si se
    /// indica (tinte), o la del propio sprite.
    pub fn image(&self, index: usize, palette: Option<&Palette>) -> Option<Image> {
        if let Some(frame) = self.indexed.get(index) {
            let pal = palette.or(self.palette.as_ref())?;
            let mut pixels = Vec::with_capacity(frame.pixels.len() * 4);
            for &i in &frame.pixels {
                pixels.extend_from_slice(&pal.color(i));
            }
            return Some(Image {
                width: frame.width.into(),
                height: frame.height.into(),
                pixels,
            });
        }
        let frame = self.rgba.get(index - self.indexed.len())?;
        Some(Image {
            width: frame.width.into(),
            height: frame.height.into(),
            pixels: frame.pixels.clone(),
        })
    }
}

/// Dónde terminan `count` imágenes RGBA que empiezan en `pos`, o `None` si no
/// caben en `data`.
fn rgba_end(data: &[u8], mut pos: usize, count: usize) -> Option<usize> {
    for _ in 0..count {
        let cab = data.get(pos..pos + 4)?;
        let w = usize::from(u16::from_le_bytes([cab[0], cab[1]]));
        let h = usize::from(u16::from_le_bytes([cab[2], cab[3]]));
        pos = pos.checked_add(4 + w * h * 4)?;
        if pos > data.len() {
            return None;
        }
    }
    Some(pos)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// SPR 2.1 de prueba: una imagen con paleta 3×2 (RLE) y una RGBA 1×2.
    pub(crate) fn build_spr() -> Vec<u8> {
        let mut d = b"SP".to_vec();
        d.extend_from_slice(&[1, 2]); // 2.1
        d.extend_from_slice(&1u16.to_le_bytes()); // con paleta
        d.extend_from_slice(&1u16.to_le_bytes()); // RGBA
                                                  // 3×2: índices [1, 0, 0, 0, 2, 3] → RLE [1, 0,3, 2, 3]
        d.extend_from_slice(&3u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        let rle = [1u8, 0, 3, 2, 3];
        d.extend_from_slice(&(rle.len() as u16).to_le_bytes());
        d.extend_from_slice(&rle);
        // RGBA 1×2, guardada de abajo hacia arriba en A, B, G, R.
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&[255, 30, 20, 10]); // fila de abajo: R10 G20 B30
        d.extend_from_slice(&[128, 3, 2, 1]); // fila de arriba: R1 G2 B3, alfa 128
        let mut pal = vec![0u8; PALETTE_SIZE];
        pal[4..8].copy_from_slice(&[255, 0, 0, 0]);
        pal[8..12].copy_from_slice(&[0, 255, 0, 0]);
        pal[12..16].copy_from_slice(&[0, 0, 255, 0]);
        d.extend_from_slice(&pal);
        d
    }

    #[test]
    fn lee_sprite_2_1() {
        let spr = Sprite::parse(&build_spr()).unwrap();
        assert_eq!(spr.version, (2, 1));
        assert_eq!(spr.frame_count(), 2);
        assert_eq!(spr.indexed[0].pixels, [1, 0, 0, 0, 2, 3]);

        let img = spr.image(0, None).unwrap();
        assert_eq!((img.width, img.height), (3, 2));
        assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255]); // índice 1: rojo
        assert_eq!(img.pixels[7], 0); // índice 0: transparente

        let rgba = spr.image(1, None).unwrap();
        assert_eq!(rgba.pixels, [1, 2, 3, 128, 10, 20, 30, 255]); // volteada a arriba-abajo
        assert!(spr.image(2, None).is_none());
    }

    /// SPR 2.1 solo RGBA (una imagen 1×2), con `paleta` bytes de paleta al
    /// final (completa, cortada o ninguna).
    fn build_spr_rgba(paleta: usize) -> Vec<u8> {
        let mut d = b"SP".to_vec();
        d.extend_from_slice(&[1, 2]); // 2.1
        d.extend_from_slice(&0u16.to_le_bytes()); // sin imágenes con paleta
        d.extend_from_slice(&1u16.to_le_bytes()); // RGBA
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&[255, 30, 20, 10]);
        d.extend_from_slice(&[128, 3, 2, 1]);
        d.extend_from_slice(&vec![0u8; paleta]);
        d
    }

    #[test]
    fn lee_sprite_solo_rgba_sin_paleta() {
        for paleta in [PALETTE_SIZE, 0, 822] {
            let spr = Sprite::parse(&build_spr_rgba(paleta)).unwrap();
            assert_eq!(spr.frame_count(), 1);
            assert_eq!(spr.palette.is_some(), paleta == PALETTE_SIZE);
            let img = spr.image(0, None).unwrap();
            assert_eq!(img.pixels, [1, 2, 3, 128, 10, 20, 30, 255]);
        }
    }

    #[test]
    fn con_imagenes_de_paleta_la_paleta_sigue_siendo_obligatoria() {
        let mut d = build_spr();
        d.truncate(d.len() - PALETTE_SIZE);
        assert!(Sprite::parse(&d).is_err());
    }

    #[test]
    fn no_se_cae_con_bytes_al_azar() {
        let base = build_spr();
        let mut s = 7u32;
        for _ in 0..2000 {
            let mut d = base.clone();
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            let pos = (s as usize) % d.len();
            d[pos] = (s >> 16) as u8;
            let corte = (s as usize >> 3) % (d.len() + 1);
            let _ = Sprite::parse(&d);
            let _ = Sprite::parse(&d[..corte]);
        }
    }
}
