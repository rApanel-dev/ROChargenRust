//! Imágenes BMP del cliente (íconos de ítems, ilustraciones), sin compresión.
//!
//! El cliente usa BMP de 8 bits con paleta y de 24 bits; también se aceptan 1,
//! 4 y 32 bits. El magenta (`#FF00FF` y los tonos casi iguales que dejan
//! algunos editores) es el fondo transparente, como en el juego.

use crate::error::{format_error, Result};
use crate::spr::Image;

const FORMAT: &str = "BMP";

/// Lado máximo que se acepta (los íconos miden 24×24 y las imágenes grandes
/// 75×100; algunos servidores usan íconos más grandes).
pub const MAX_SIDE: u32 = 1024;

/// ¿Es magenta (fondo transparente)?
pub fn is_magenta(r: u8, g: u8, b: u8) -> bool {
    r >= 0xF8 && g <= 0x08 && b >= 0xF8
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// Decodifica un BMP a RGBA (de arriba hacia abajo), con el magenta transparente.
pub fn decode(data: &[u8]) -> Result<Image> {
    if data.len() < 54 || &data[..2] != b"BM" {
        return Err(format_error(FORMAT, "no es un BMP (falta la firma «BM»)"));
    }
    let pixels_at = u32_at(data, 10) as usize;
    let header_size = u32_at(data, 14) as usize;
    if header_size < 40 || 14 + header_size > data.len() {
        return Err(format_error(
            FORMAT,
            format!("cabecera no soportada ({header_size} bytes)"),
        ));
    }
    let width = u32_at(data, 18) as i32;
    let raw_height = u32_at(data, 22) as i32;
    let bpp = u16_at(data, 28);
    let compression = u32_at(data, 30);
    let colors_used = u32_at(data, 46) as usize;

    // Altura negativa = filas de arriba hacia abajo (lo normal es al revés).
    let top_down = raw_height < 0;
    let height = raw_height.unsigned_abs();
    if width <= 0 || height == 0 {
        return Err(format_error(
            FORMAT,
            format!("tamaño inválido {width}×{raw_height}"),
        ));
    }
    let width = width as u32;
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(format_error(
            FORMAT,
            format!("{width}×{height} pasa del máximo de {MAX_SIDE} píxeles por lado"),
        ));
    }
    // 0 = sin compresión; 3 = campos de bits (en 32 bits se asume BGRA).
    if !(compression == 0 || (compression == 3 && bpp == 32)) {
        return Err(format_error(
            FORMAT,
            format!("compresión {compression} no soportada"),
        ));
    }
    if !matches!(bpp, 1 | 4 | 8 | 24 | 32) {
        return Err(format_error(
            FORMAT,
            format!("{bpp} bits por píxel no soportados"),
        ));
    }

    // Paleta (solo hasta 8 bits): BGRx justo después de la cabecera.
    let palette: Vec<[u8; 3]> = if bpp <= 8 {
        let max = 1usize << bpp;
        let count = if colors_used == 0 {
            max
        } else {
            colors_used.min(max)
        };
        let start = 14 + header_size;
        let end = start + count * 4;
        if end > data.len() {
            return Err(format_error(FORMAT, "paleta truncada"));
        }
        data[start..end]
            .chunks_exact(4)
            .map(|c| [c[2], c[1], c[0]])
            .collect()
    } else {
        Vec::new()
    };

    let row_bytes = ((width as usize * bpp as usize).div_ceil(32)) * 4;
    let needed = row_bytes * height as usize;
    if pixels_at > data.len() || data.len() - pixels_at < needed {
        return Err(format_error(
            FORMAT,
            format!(
                "datos truncados: faltan {} bytes",
                needed.saturating_sub(data.len().saturating_sub(pixels_at))
            ),
        ));
    }

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for y in 0..height as usize {
        let src_row = if top_down { y } else { height as usize - 1 - y };
        let row = &data[pixels_at + src_row * row_bytes..][..row_bytes];
        for x in 0..width as usize {
            let (r, g, b) = match bpp {
                24 => (row[x * 3 + 2], row[x * 3 + 1], row[x * 3]),
                32 => (row[x * 4 + 2], row[x * 4 + 1], row[x * 4]),
                _ => {
                    let bits = bpp as usize;
                    let bit = x * bits;
                    let byte = row[bit / 8];
                    let shift = 8 - bits - (bit % 8);
                    let index = (usize::from(byte) >> shift) & ((1 << bits) - 1);
                    // Un índice fuera de la paleta se toma como transparente.
                    match palette.get(index) {
                        Some(&[r, g, b]) => (r, g, b),
                        None => (0xFF, 0x00, 0xFF),
                    }
                }
            };
            let out = &mut pixels[(y * width as usize + x) * 4..][..4];
            if !is_magenta(r, g, b) {
                out.copy_from_slice(&[r, g, b, 0xFF]);
            }
        }
    }
    Ok(Image {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Arma un BMP sin compresión. `pixels` son índices (≤ 8 bits) o BGR(A),
    /// fila por fila de arriba hacia abajo; se guardan de abajo hacia arriba
    /// salvo `top_down`.
    pub(crate) fn build_bmp(
        width: u32,
        height: u32,
        bpp: u16,
        palette: &[[u8; 3]],
        rows: &[Vec<u8>],
        top_down: bool,
    ) -> Vec<u8> {
        let row_bytes = ((width as usize * bpp as usize).div_ceil(32)) * 4;
        let pal_bytes = palette.len() * 4;
        let pixels_at = 54 + pal_bytes;
        let mut d = Vec::new();
        d.extend_from_slice(b"BM");
        d.extend_from_slice(&((pixels_at + row_bytes * height as usize) as u32).to_le_bytes());
        d.extend_from_slice(&[0; 4]);
        d.extend_from_slice(&(pixels_at as u32).to_le_bytes());
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&width.to_le_bytes());
        let h = if top_down {
            -(height as i32)
        } else {
            height as i32
        };
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&bpp.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(&(palette.len() as u32).to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        for [r, g, b] in palette {
            d.extend_from_slice(&[*b, *g, *r, 0]);
        }
        let order: Vec<&Vec<u8>> = if top_down {
            rows.iter().collect()
        } else {
            rows.iter().rev().collect()
        };
        for row in order {
            let mut r = row.clone();
            r.resize(row_bytes, 0);
            d.extend_from_slice(&r);
        }
        d
    }

    fn px(img: &Image, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        img.pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn ocho_bits_con_paleta_y_magenta() {
        let pal = [[255, 0, 255], [10, 20, 30], [250, 4, 252]];
        // 3×2: el ancho de 3 obliga a rellenar la fila a 4 bytes.
        let bmp = build_bmp(3, 2, 8, &pal, &[vec![1, 0, 2], vec![2, 1, 1]], false);
        let img = decode(&bmp).unwrap();
        assert_eq!((img.width, img.height), (3, 2));
        assert_eq!(px(&img, 0, 0), [10, 20, 30, 255], "fila de arriba");
        assert_eq!(px(&img, 1, 0), [0, 0, 0, 0], "magenta = transparente");
        assert_eq!(px(&img, 2, 0), [0, 0, 0, 0], "casi magenta también");
        assert_eq!(px(&img, 1, 1), [10, 20, 30, 255], "fila de abajo");
    }

    #[test]
    fn veinticuatro_bits_y_filas_invertidas() {
        // BGR; ancho 3 → 9 bytes por fila, relleno a 12.
        let rows = vec![
            vec![30, 20, 10, 255, 0, 255, 0, 0, 255],
            vec![0, 255, 0, 1, 2, 3, 9, 8, 7],
        ];
        for top_down in [false, true] {
            let img = decode(&build_bmp(3, 2, 24, &[], &rows, top_down)).unwrap();
            assert_eq!(px(&img, 0, 0), [10, 20, 30, 255], "top_down={top_down}");
            assert_eq!(px(&img, 1, 0), [0, 0, 0, 0]);
            assert_eq!(px(&img, 2, 0), [255, 0, 0, 255]);
            assert_eq!(px(&img, 2, 1), [7, 8, 9, 255]);
        }
    }

    #[test]
    fn cuatro_y_un_bit() {
        let pal = [[255, 0, 255], [1, 1, 1], [2, 2, 2]];
        let img = decode(&build_bmp(3, 1, 4, &pal, &[vec![0x12, 0x00]], false)).unwrap();
        assert_eq!(px(&img, 0, 0), [1, 1, 1, 255]);
        assert_eq!(px(&img, 1, 0), [2, 2, 2, 255]);
        assert_eq!(px(&img, 2, 0)[3], 0);
        let img = decode(&build_bmp(3, 1, 1, &pal[..2], &[vec![0b0100_0000]], false)).unwrap();
        assert_eq!(px(&img, 0, 0)[3], 0);
        assert_eq!(px(&img, 1, 0), [1, 1, 1, 255]);
    }

    #[test]
    fn rechaza_archivos_malos() {
        assert!(decode(b"no es bmp").is_err());
        let bueno = build_bmp(2, 2, 24, &[], &[vec![0; 6], vec![0; 6]], false);
        assert!(decode(&bueno[..bueno.len() - 3]).is_err(), "truncado");
        let mut rle = bueno.clone();
        rle[30] = 1;
        assert!(decode(&rle).is_err(), "comprimido");
        let mut enorme = bueno.clone();
        enorme[18..22].copy_from_slice(&5000u32.to_le_bytes());
        assert!(decode(&enorme).is_err(), "demasiado grande");
        let mut cero = bueno;
        cero[18..22].copy_from_slice(&0u32.to_le_bytes());
        assert!(decode(&cero).is_err(), "ancho cero");
    }
}
