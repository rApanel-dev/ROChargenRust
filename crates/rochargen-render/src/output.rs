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

/// PNG RGBA de 8 bits.
pub fn encode_png(img: &Image) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(other)?;
    w.write_image_data(&img.pixels).map_err(other)?;
    w.finish().map_err(other)?;
    Ok(out)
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
        let mut dec = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .unwrap();
        let mut buf = vec![0; dec.output_buffer_size()];
        dec.next_frame(&mut buf).unwrap();
        assert_eq!(buf, i.pixels);

        let webp = encode_webp(&i).unwrap();
        assert_eq!(&webp[..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");
        let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(&webp)).unwrap();
        let mut buf = vec![0; d.output_buffer_size().unwrap()];
        d.read_image(&mut buf).unwrap();
        assert_eq!(buf, i.pixels, "WebP sin pérdida");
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
