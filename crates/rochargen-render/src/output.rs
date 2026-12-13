//! Salida: escalado y codificación a PNG, WebP, APNG y GIF.
//!
//! - **PNG y WebP** (sin pérdida) para imágenes quietas.
//! - **APNG** para animaciones: transparencia completa (la sombra y los
//!   bordes suaves se ven igual que en el juego).
//! - **GIF** para animaciones donde se necesite compatibilidad total. Su
//!   transparencia es de 1 bit: los píxeles semitransparentes (la sombra) se
//!   convierten en un punteado con un tramado ordenado 4×4. Como el patrón
//!   depende solo de la posición, no parpadea entre fotogramas.
//!
//! Todo es Rust puro, sin bibliotecas en C. El WebP animado necesitaría
//! libwebp, así que no está.

use std::io;

use rochargen_formats::spr::Image;

use crate::compose::Animation;

/// Factor máximo de escalado.
pub const MAX_SCALE: u32 = 8;

/// Escala por vecino más cercano (píxel a píxel, sin suavizar el pixel art).
/// El factor se limita a 1..=[`MAX_SCALE`].
pub fn scale(img: &Image, factor: u32) -> Image {
    let factor = factor.clamp(1, MAX_SCALE);
    if factor == 1 {
        return img.clone();
    }
    let (w, h) = (img.width * factor, img.height * factor);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let i = (((y / factor) * img.width + x / factor) * 4) as usize;
            pixels.extend_from_slice(&img.pixels[i..i + 4]);
        }
    }
    Image {
        width: w,
        height: h,
        pixels,
    }
}

/// Escala todos los fotogramas de una animación.
pub fn scale_animation(anim: &Animation, factor: u32) -> Animation {
    Animation {
        frames: anim.frames.iter().map(|f| scale(f, factor)).collect(),
        delays_ms: anim.delays_ms.clone(),
    }
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// PNG sin pérdida. Con 256 colores o menos (los íconos e ilustraciones de los
/// ítems salen de BMP con paleta) se guarda con paleta, que pesa menos de la
/// mitad; si no, RGBA de 8 bits. En los dos casos se decodifica a los mismos
/// píxeles.
pub fn encode_png(img: &Image) -> io::Result<Vec<u8>> {
    if let Some(png) = encode_png_paleta(img)? {
        return Ok(png);
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(other)?;
    w.write_image_data(&img.pixels).map_err(other)?;
    w.finish().map_err(other)?;
    Ok(out)
}

/// PNG con paleta (PLTE + tRNS), o `None` si la imagen tiene más de 256
/// colores. Los colores no opacos van primero, para que tRNS sea corto, y la
/// profundidad (1, 2, 4 u 8 bits) es la menor que alcanza.
fn encode_png_paleta(img: &Image) -> io::Result<Option<Vec<u8>>> {
    let mut colores: Vec<[u8; 4]> = Vec::new();
    let mut indice = std::collections::HashMap::new();
    for p in img.pixels.chunks_exact(4) {
        let c = [p[0], p[1], p[2], p[3]];
        if let std::collections::hash_map::Entry::Vacant(e) = indice.entry(c) {
            if colores.len() == 256 {
                return Ok(None);
            }
            e.insert(0u8);
            colores.push(c);
        }
    }
    colores.sort_by_key(|c| (c[3] == 255, *c));
    for (i, c) in colores.iter().enumerate() {
        indice.insert(*c, i as u8);
    }
    let bits: u8 = match colores.len() {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let (ancho, alto) = (img.width as usize, img.height as usize);
    let fila = (ancho * usize::from(bits)).div_ceil(8);
    let mut datos = vec![0u8; fila * alto];
    for y in 0..alto {
        for x in 0..ancho {
            let o = (y * ancho + x) * 4;
            let c = [
                img.pixels[o],
                img.pixels[o + 1],
                img.pixels[o + 2],
                img.pixels[o + 3],
            ];
            let i = indice[&c];
            let bit = x * usize::from(bits);
            let desplazamiento = 8 - usize::from(bits) - bit % 8;
            datos[y * fila + bit / 8] |= i << desplazamiento;
        }
    }
    let paleta: Vec<u8> = colores.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let trns: Vec<u8> = colores
        .iter()
        .take_while(|c| c[3] < 255)
        .map(|c| c[3])
        .collect();

    let profundidad = match bits {
        1 => png::BitDepth::One,
        2 => png::BitDepth::Two,
        4 => png::BitDepth::Four,
        _ => png::BitDepth::Eight,
    };
    // Sin filtro suele ganar con paleta, pero no siempre (las ilustraciones
    // grandes a veces comprimen mejor con filtro): se prueban los dos.
    let mut mejor: Option<Vec<u8>> = None;
    for adaptativo in [false, true] {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(profundidad);
        enc.set_palette(paleta.clone());
        if !trns.is_empty() {
            enc.set_trns(trns.clone());
        }
        enc.set_compression(png::Compression::Best);
        if adaptativo {
            enc.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
        } else {
            enc.set_filter(png::FilterType::NoFilter);
        }
        let mut w = enc.write_header().map_err(other)?;
        w.write_image_data(&datos).map_err(other)?;
        w.finish().map_err(other)?;
        if mejor.as_ref().is_none_or(|m| out.len() < m.len()) {
            mejor = Some(out);
        }
    }
    Ok(mejor)
}

/// WebP sin pérdida.
pub fn encode_webp(img: &Image) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(
            &img.pixels,
            img.width,
            img.height,
            image_webp::ColorType::Rgba8,
        )
        .map_err(other)?;
    Ok(out)
}

fn check_animation(anim: &Animation) -> io::Result<(u32, u32)> {
    let first = anim
        .frames
        .first()
        .ok_or_else(|| other("animación sin fotogramas"))?;
    let size = (first.width, first.height);
    if anim.frames.len() != anim.delays_ms.len()
        || anim.frames.iter().any(|f| (f.width, f.height) != size)
    {
        return Err(other(
            "los fotogramas deben tener el mismo tamaño y una demora cada uno",
        ));
    }
    Ok(size)
}

/// APNG que se repite sin fin. Cada fotograma reemplaza al anterior.
pub fn encode_apng(anim: &Animation) -> io::Result<Vec<u8>> {
    let (width, height) = check_animation(anim)?;
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_animated(anim.frames.len() as u32, 0)
        .map_err(other)?;
    enc.set_blend_op(png::BlendOp::Source).map_err(other)?;
    enc.set_dispose_op(png::DisposeOp::None).map_err(other)?;
    let mut w = enc.write_header().map_err(other)?;
    for (frame, &delay) in anim.frames.iter().zip(&anim.delays_ms) {
        w.set_frame_delay(delay.min(u32::from(u16::MAX)) as u16, 1000)
            .map_err(other)?;
        w.write_image_data(&frame.pixels).map_err(other)?;
    }
    w.finish().map_err(other)?;
    Ok(out)
}

/// Matriz de Bayer 4×4 para el tramado de la transparencia del GIF.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// GIF que se repite sin fin, con transparencia de 1 bit (tramada).
/// Quita la transparencia parcial: lo que se ve (alfa ≥ 16) queda opaco con su
/// color y lo demás, transparente. Para los monstruos semitransparentes
/// (fantasmas como Seyren): en un GIF, el tramado de `encode_gif` los deja
/// como un tablero de puntos; opacos se ven limpios, como en el paquete de
/// imágenes de siempre.
pub fn opaque_animation(anim: &Animation) -> Animation {
    let mut out = anim.clone();
    for f in &mut out.frames {
        for p in f.pixels.chunks_exact_mut(4) {
            if p[3] >= 16 {
                p[3] = 255;
            } else {
                p.copy_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    out
}

pub fn encode_gif(anim: &Animation) -> io::Result<Vec<u8>> {
    let (width, height) = check_animation(anim)?;
    let (w16, h16) = (
        u16::try_from(width).map_err(other)?,
        u16::try_from(height).map_err(other)?,
    );
    let mut out = Vec::new();
    {
        let mut enc = gif::Encoder::new(&mut out, w16, h16, &[]).map_err(other)?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(other)?;
        for (frame, &delay) in anim.frames.iter().zip(&anim.delays_ms) {
            let mut pixels = frame.pixels.clone();
            for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
                let (x, y) = (i % width as usize, i / width as usize);
                let umbral = BAYER[y % 4][x % 4] * 16 + 8;
                if p[3] > umbral {
                    p[3] = 255;
                } else {
                    p.copy_from_slice(&[0, 0, 0, 0]);
                }
            }
            let mut f = gif::Frame::from_rgba_speed(w16, h16, &mut pixels, 10);
            // El GIF mide en centésimas de segundo.
            f.delay = (delay / 10).clamp(2, u32::from(u16::MAX)) as u16;
            f.dispose = gif::DisposalMethod::Background;
            enc.write_frame(&f).map_err(other)?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: u32, h: u32, rgba: [u8; 4]) -> Image {
        Image {
            width: w,
            height: h,
            pixels: rgba.repeat((w * h) as usize),
        }
    }

    #[test]
    fn escala_pixel_a_pixel() {
        let mut i = img(2, 1, [0, 0, 0, 255]);
        i.pixels[4..8].copy_from_slice(&[255, 255, 255, 255]);
        let s = scale(&i, 3);
        assert_eq!((s.width, s.height), (6, 3));
        assert_eq!(&s.pixels[8..12], &[0, 0, 0, 255]); // x = 2: todavía el negro
        assert_eq!(&s.pixels[12..16], &[255, 255, 255, 255]); // x = 3: el blanco
        assert_eq!(scale(&i, 99).width, 2 * MAX_SCALE);
        assert_eq!(scale(&i, 0), i);
    }

    #[test]
    fn png_y_webp_bien_formados() {
        let i = img(3, 2, [10, 20, 30, 128]);
        let png = encode_png(&i).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(png_a_rgba(&png).1, i.pixels);

        let webp = encode_webp(&i).unwrap();
        assert_eq!(&webp[..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
        let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(&webp)).unwrap();
        let mut buf = vec![0; d.output_buffer_size().unwrap()];
        d.read_image(&mut buf).unwrap();
        assert_eq!(buf, i.pixels, "WebP sin pérdida");
    }

    /// Decodifica un PNG a RGBA de 8 bits (expande paleta, tRNS y bits).
    fn png_a_rgba(data: &[u8]) -> (png::ColorType, Vec<u8>) {
        let mut d = png::Decoder::new(std::io::Cursor::new(data));
        d.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut r = d.read_info().unwrap();
        let tipo = r.info().color_type;
        let mut buf = vec![0; r.output_buffer_size()];
        let f = r.next_frame(&mut buf).unwrap();
        buf.truncate(f.buffer_size());
        (tipo, buf)
    }

    #[test]
    fn png_con_paleta_si_alcanza_y_sin_perdida() {
        // Pocos colores, con transparencia total y parcial, y un ancho que no
        // llena el último byte de la fila.
        let mut i = img(7, 3, [0, 0, 0, 0]);
        for (n, p) in i.pixels.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(
                &[
                    [0, 0, 0, 0],
                    [255, 0, 0, 255],
                    [0, 255, 0, 128],
                    [9, 9, 9, 255],
                    [1, 2, 3, 255],
                ][n % 5],
            );
        }
        let data = encode_png(&i).unwrap();
        let (tipo, pix) = png_a_rgba(&data);
        assert_eq!(tipo, png::ColorType::Indexed);
        assert_eq!(pix, i.pixels);

        // Con 2, 3, 17 y 256 colores también (profundidades 1, 2, 8 y 8).
        for n in [2usize, 3, 17, 256] {
            let mut i = img(16, 16, [0, 0, 0, 255]);
            for (k, p) in i.pixels.chunks_exact_mut(4).enumerate() {
                let c = (k % n) as u8;
                p.copy_from_slice(&[c, 255 - c, c / 2, 255]);
            }
            let data = encode_png(&i).unwrap();
            let (tipo, pix) = png_a_rgba(&data);
            assert_eq!(tipo, png::ColorType::Indexed, "{n} colores");
            assert_eq!(pix, i.pixels, "{n} colores");
        }

        // Más de 256 colores: RGBA.
        let mut i = img(20, 20, [0, 0, 0, 255]);
        for (k, p) in i.pixels.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[(k % 256) as u8, (k / 256) as u8, 0, 255]);
        }
        let data = encode_png(&i).unwrap();
        let (tipo, pix) = png_a_rgba(&data);
        assert_eq!(tipo, png::ColorType::Rgba);
        assert_eq!(pix, i.pixels);
    }

    fn anim() -> Animation {
        Animation {
            frames: vec![img(4, 4, [255, 0, 0, 255]), img(4, 4, [0, 0, 255, 100])],
            delays_ms: vec![100, 250],
        }
    }

    #[test]
    fn apng_con_sus_fotogramas_y_demoras() {
        let data = encode_apng(&anim()).unwrap();
        let mut dec = png::Decoder::new(std::io::Cursor::new(&data))
            .read_info()
            .unwrap();
        let ctl = dec.info().animation_control().copied().unwrap();
        assert_eq!((ctl.num_frames, ctl.num_plays), (2, 0));
        let mut buf = vec![0; dec.output_buffer_size()];
        dec.next_frame(&mut buf).unwrap();
        assert_eq!(&buf[..4], &[255, 0, 0, 255]);
        dec.next_frame(&mut buf).unwrap();
        let fc = dec.info().frame_control().copied().unwrap();
        assert_eq!((fc.delay_num, fc.delay_den), (250, 1000));
        assert_eq!(
            &buf[..4],
            &[0, 0, 255, 100],
            "conserva la transparencia parcial"
        );
    }

    #[test]
    fn opaca_lo_semitransparente_y_borra_lo_casi_invisible() {
        let mut a = anim();
        a.frames[0].pixels[..8].copy_from_slice(&[10, 20, 30, 128, 1, 2, 3, 10]);
        let o = opaque_animation(&a);
        assert_eq!(&o.frames[0].pixels[..8], &[10, 20, 30, 255, 0, 0, 0, 0]);
        // El segundo fotograma (alfa 100) queda opaco con su color.
        assert_eq!(&o.frames[1].pixels[..4], &[0, 0, 255, 255]);
        assert_eq!(o.delays_ms, a.delays_ms);
    }

    #[test]
    fn gif_con_transparencia_de_un_bit() {
        let data = encode_gif(&anim()).unwrap();
        assert!(data.starts_with(b"GIF89a"));
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts.read_info(std::io::Cursor::new(&data)).unwrap();
        let f1 = dec.read_next_frame().unwrap().unwrap();
        assert_eq!(f1.delay, 10);
        assert_eq!(&f1.buffer[..4], &[255, 0, 0, 255]);
        let f2 = dec.read_next_frame().unwrap().unwrap();
        assert_eq!(f2.delay, 25);
        // Alfa 100 de 255: el tramado deja opacos 6 de cada 16 píxeles.
        let opacos = f2.buffer.chunks_exact(4).filter(|p| p[3] == 255).count();
        let transparentes = f2.buffer.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert_eq!((opacos, transparentes), (6, 10));
        assert!(dec.read_next_frame().unwrap().is_none());
    }

    #[test]
    fn rechaza_animaciones_malformadas() {
        let mut a = anim();
        a.frames[1] = img(5, 4, [0, 0, 0, 255]);
        assert!(encode_apng(&a).is_err());
        assert!(encode_gif(&a).is_err());
        let vacia = Animation {
            frames: vec![],
            delays_ms: vec![],
        };
        assert!(encode_apng(&vacia).is_err());
    }
}
