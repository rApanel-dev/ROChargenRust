//! Paletas: 256 colores de 4 bytes (R, G, B y un byte sin uso).
//!
//! Están al final de cada SPR con paleta y en archivos `.pal` sueltos (tintes
//! de pelo y de ropa). El índice 0 es siempre transparente.

use crate::error::{format_error, Result};

/// Tamaño de una paleta en bytes.
pub const PALETTE_SIZE: usize = 1024;

/// Paleta de 256 colores RGBA. El índice 0 tiene alfa 0 (transparente).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette(pub [[u8; 4]; 256]);

impl Palette {
    /// Lee una paleta (usa los primeros 1024 bytes).
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < PALETTE_SIZE {
            return Err(format_error(
                "PAL",
                format!("se esperaban {PALETTE_SIZE} bytes y hay {}", data.len()),
            ));
        }
        let mut colors = [[0u8; 4]; 256];
        for (i, color) in colors.iter_mut().enumerate() {
            let c = &data[i * 4..i * 4 + 4];
            *color = [c[0], c[1], c[2], if i == 0 { 0 } else { 255 }];
        }
        Ok(Self(colors))
    }

    pub fn color(&self, index: u8) -> [u8; 4] {
        self.0[index as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indice_cero_transparente() {
        let mut datos = vec![0u8; PALETTE_SIZE];
        datos[4..8].copy_from_slice(&[10, 20, 30, 0]);
        let pal = Palette::parse(&datos).unwrap();
        assert_eq!(pal.color(0)[3], 0);
        assert_eq!(pal.color(1), [10, 20, 30, 255]);
        assert!(Palette::parse(&datos[..100]).is_err());
    }
}
