//! Composición de un personaje: sombra, capa, escudo, cuerpo, cabeza,
//! accesorios y arma.
//!
//! Cada parte tiene su SPR (imágenes) y su ACT (dónde va cada imagen en cada
//! fotograma). Las partes se encajan con los **puntos de anclaje**: cada parte
//! se desplaza `anclaje del cuerpo − anclaje de la parte` (si no tiene
//! anclaje, va en el origen del cuerpo). Cada capa del ACT se dibuja centrada
//! en su posición, con espejo, escala, rotación y color.
//!
//! Orden de dibujo, de atrás hacia adelante:
//!
//! 1. Sombra.
//! 2. Capa, si en este fotograma va detrás (tablas `_new_*layerdir`).
//! 3. Escudo, si el personaje mira hacia atrás (direcciones 2 a 5).
//! 4. Cabeza y accesorios, si el IMF de la clase los manda detrás del cuerpo.
//! 5. Cuerpo.
//! 6. Capa, si va delante.
//! 7. Cabeza y accesorios (bajo, medio y alto), si van delante.
//! 8. Arma.
//! 9. Escudo, si el personaje mira hacia adelante.

use rochargen_formats::act::{Act, Anchor, Layer, Motion};
use rochargen_formats::imf::Imf;
use rochargen_formats::pal::Palette;
use rochargen_formats::spr::{Image, Sprite};
use rochargen_formats::vfs::Client;
use rochargen_formats::{Error, Result};

use crate::jobs;
use crate::tables::Tables;

/// Sexo del personaje (define las carpetas de los sprites).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    fn folder(self) -> &'static str {
        match self {
            Sex::Male => "남",
            Sex::Female => "여",
        }
    }
}

/// Acciones base. Cada una tiene 8 direcciones (0 = sur, en sentido horario).
pub mod action {
    pub const STAND: u32 = 0;
    pub const WALK: u32 = 1;
    pub const SIT: u32 = 2;
    pub const PICKUP: u32 = 3;
}

/// Apariencia de un personaje: lo que guarda la tabla `char` de rAthena.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Appearance {
    pub job: u32,
    pub sex: Sex,
    pub hair_style: u32,
    pub hair_color: u32,
    pub clothes_color: u32,
    /// IDs de vista de los accesorios (0 = ninguno).
    pub head_top: u32,
    pub head_mid: u32,
    pub head_bottom: u32,
    /// ID de vista del arma (columna `weapon`; 0 = sin arma).
    pub weapon: u32,
    /// ID de vista del escudo (columna `shield`; 0 = sin escudo).
    pub shield: u32,
    /// ID de vista de la capa o prenda de espalda (columna `robe`; 0 = ninguna).
    pub robe: u32,
    /// Dibujar la sombra bajo los pies.
    pub shadow: bool,
    /// Acción base (ver [`action`]).
    pub action: u32,
    /// Dirección 0-7 (0 = mirando al frente).
    pub direction: u8,
    /// Fotograma dentro de la acción.
    pub frame: u32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            job: 0,
            sex: Sex::Male,
            hair_style: 1,
            hair_color: 0,
            clothes_color: 0,
            head_top: 0,
            head_mid: 0,
            head_bottom: 0,
            weapon: 0,
            shield: 0,
            robe: 0,
            shadow: true,
            action: action::STAND,
            direction: 0,
            frame: 0,
        }
    }
}

struct Part {
    sprite: Sprite,
    act: Act,
    palette: Option<Palette>,
}

/// Una capa lista para dibujar.
struct Placed {
    image: Image,
    cx: f32,
    cy: f32,
    sx: f32,
    sy: f32,
    mirror: bool,
    angle: f32,
    color: [f32; 4],
}

/// El generador: un cliente abierto y sus tablas ya leídas.
pub struct Chargen {
    client: Client,
    tables: Tables,
}

impl Chargen {
    /// Abre el generador sobre un cliente y lee sus tablas. Las tablas que no
    /// se puedan leer quedan en [`warnings`](Self::warnings).
    pub fn new(client: Client) -> Result<Self> {
        let tables = Tables::load(&client);
        Ok(Self { client, tables })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Avisos de tablas del cliente que no se pudieron leer (por ejemplo,
    /// compiladas): la parte que dependía de ellas no se dibuja.
    pub fn warnings(&self) -> &[String] {
        self.tables.warnings()
    }

    /// Cantidad de accesorios con nombre de sprite en las tablas del cliente.
    pub fn accessory_count(&self) -> usize {
        self.tables.accessory_count()
    }

    /// Nombre del sprite de un accesorio por su ID de vista.
    pub fn accessory_name(&self, view: u32) -> Option<&str> {
        self.tables.accessory(view)
    }

    fn part(&self, base: &str, palette: Option<String>) -> Result<Part> {
        let sprite = Sprite::parse(&self.client.read(&format!("{base}.spr"))?)?;
        let act = Act::parse(&self.client.read(&format!("{base}.act"))?)?;
        let palette = match palette {
            Some(path) if self.client.exists(&path) => {
                Some(Palette::parse(&self.client.read(&path)?)?)
            }
            _ => None,
        };
        Ok(Part {
            sprite,
            act,
            palette,
        })
    }

    /// Una parte que puede no existir en el cliente (equipo, sombra).
    fn optional_part(&self, base: Option<String>) -> Result<Option<Part>> {
        let Some(base) = base else {
            return Ok(None);
        };
        match self.part(&base, None) {
            Ok(part) => Ok(Some(part)),
            Err(Error::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Dibuja el personaje. La imagen sale recortada a su contenido, con un
    /// píxel de margen.
    pub fn render(&self, a: &Appearance) -> Result<Image> {
        let job = jobs::sprite_name(a.job)
            .ok_or_else(|| Error::NotFound(format!("clase {} sin sprite conocido", a.job)))?;
        let s = a.sex.folder();
        let direction = a.direction % 8;
        let action = (a.action * 8 + u32::from(direction)) as usize;

        let body_palette = (a.clothes_color > 0)
            .then(|| format!("data\\palette\\몸\\{job}_{s}_{}.pal", a.clothes_color));
        let body = self.part(
            &format!("data\\sprite\\인간족\\몸통\\{s}\\{job}_{s}"),
            body_palette,
        )?;
        let head = self.part(
            &format!("data\\sprite\\인간족\\머리통\\{s}\\{}_{s}", a.hair_style),
            Some(format!(
                "data\\palette\\머리\\머리{}_{s}_{}.pal",
                a.hair_style, a.hair_color
            )),
        )?;

        // Accesorios de atrás hacia adelante. Uno que ocupa dos lugares (mismo
        // ID arriba y al medio) se dibuja una sola vez.
        let mut gears = Vec::new();
        let mut seen = Vec::new();
        for view in [a.head_bottom, a.head_mid, a.head_top] {
            if view == 0 || seen.contains(&view) {
                continue;
            }
            seen.push(view);
            let name = self
                .accessory_name(view)
                .map(|n| format!("data\\sprite\\악세사리\\{s}\\{s}{n}"));
            gears.extend(self.optional_part(name)?);
        }

        let weapon = self.optional_part(
            (a.weapon > 0)
                .then(|| Some((jobs::weapon_folder(a.job)?, self.tables.weapon(a.weapon)?)))
                .flatten()
                .map(|(dir, suffix)| format!("data\\sprite\\인간족\\{dir}\\{dir}_{s}{suffix}")),
        )?;
        let shield = self.optional_part(
            (a.shield > 0)
                .then(|| jobs::shield_folder(a.job))
                .flatten()
                .map(|dir| {
                    format!(
                        "data\\sprite\\방패\\{dir}\\{dir}_{s}{}",
                        shield_suffix(a.shield)
                    )
                }),
        )?;
        let robe = self.optional_part(
            (a.robe > 0)
                .then(|| self.tables.robe(a.robe))
                .flatten()
                .map(|name| format!("data\\sprite\\로브\\{name}\\{s}\\{job}_{s}")),
        )?;
        let shadow = self.optional_part(a.shadow.then(|| "data\\sprite\\shadow".to_string()))?;

        let (body_motion, body_frame) = pick_motion(&body.act, action, a.frame)?;
        let body_anchor = body_motion.anchors.first().copied();

        // ¿Cabeza detrás del cuerpo? El IMF da una prioridad por capa (0 =
        // cuerpo, 1 = cabeza): la de mayor prioridad se dibuja primero.
        let imf_path = format!("data\\imf\\{job}_{s}.imf");
        let head_behind = if self.client.exists(&imf_path) {
            let imf = Imf::parse(&self.client.read(&imf_path)?)?;
            match (
                imf.entry(0, action, body_frame),
                imf.entry(1, action, body_frame),
            ) {
                (Some(b), Some(h)) => h.priority > b.priority,
                _ => false,
            }
        } else {
            false
        };
        let shield_behind = (2..=5).contains(&direction);
        let robe_on_top =
            self.tables
                .robe_on_top(a.robe, a.sex == Sex::Female, a.job, action, body_frame);

        let mut placed = Vec::new();
        let put = |out: &mut Vec<Placed>, part: &Part, action: usize, frame: u32| {
            let (motion, _) = pick_motion(&part.act, action, frame)?;
            let offset = anchor_offset(body_anchor, motion.anchors.first().copied());
            place(out, part, motion, offset);
            Ok::<(), Error>(())
        };
        let heads = std::iter::once(&head).chain(gears.iter());

        if let Some(p) = &shadow {
            put(&mut placed, p, 0, 0)?;
        }
        if let Some(p) = robe.as_ref().filter(|_| !robe_on_top) {
            put(&mut placed, p, action, a.frame)?;
        }
        if let Some(p) = shield.as_ref().filter(|_| shield_behind) {
            put(&mut placed, p, action, a.frame)?;
        }
        if head_behind {
            for p in heads.clone() {
                put(&mut placed, p, action, a.frame)?;
            }
        }
        place(&mut placed, &body, body_motion, (0, 0));
        if let Some(p) = robe.as_ref().filter(|_| robe_on_top) {
            put(&mut placed, p, action, a.frame)?;
        }
        if !head_behind {
            for p in heads {
                put(&mut placed, p, action, a.frame)?;
            }
        }
        if let Some(p) = &weapon {
            put(&mut placed, p, action, a.frame)?;
        }
        if let Some(p) = shield.as_ref().filter(|_| !shield_behind) {
            put(&mut placed, p, action, a.frame)?;
        }

        Ok(compose(&placed))
    }
}

/// Sufijo del sprite de un escudo: los cuatro clásicos tienen nombre propio;
/// los demás usan su ID de vista (`_2189_방패`).
fn shield_suffix(view: u32) -> String {
    match view {
        1 => "_가드".into(),
        2 => "_버클러".into(),
        3 => "_쉴드".into(),
        4 => "_미러쉴드".into(),
        n => format!("_{n}_방패"),
    }
}

/// Fotograma de una acción y su índice. Si la parte no tiene esa acción, usa
/// la misma dirección de la acción de estar parado; el fotograma da la vuelta.
fn pick_motion(act: &Act, action: usize, frame: u32) -> Result<(&Motion, usize)> {
    let a = act
        .actions
        .get(action)
        .or_else(|| act.actions.get(action % 8))
        .ok_or_else(|| Error::NotFound(format!("acción {action}")))?;
    if a.motions.is_empty() {
        return Err(Error::NotFound(format!("fotogramas de la acción {action}")));
    }
    let index = frame as usize % a.motions.len();
    Ok((&a.motions[index], index))
}

fn anchor_offset(body: Option<Anchor>, part: Option<Anchor>) -> (i32, i32) {
    match (body, part) {
        (Some(b), Some(p)) => (b.x - p.x, b.y - p.y),
        _ => (0, 0),
    }
}

fn place(out: &mut Vec<Placed>, part: &Part, motion: &Motion, (dx, dy): (i32, i32)) {
    for layer in &motion.layers {
        if layer.sprite < 0 {
            continue;
        }
        let index = layer.sprite as usize
            + if layer.sprite_type == 1 {
                part.sprite.indexed.len()
            } else {
                0
            };
        let Some(image) = part.sprite.image(index, part.palette.as_ref()) else {
            continue;
        };
        out.push(placed(image, layer, dx, dy));
    }
}

fn placed(image: Image, l: &Layer, dx: i32, dy: i32) -> Placed {
    let scale = |v: f32| {
        if v.is_finite() && v.abs() > 0.001 {
            v.abs()
        } else {
            1.0
        }
    };
    Placed {
        image,
        cx: (l.x + dx) as f32,
        cy: (l.y + dy) as f32,
        sx: scale(l.scale[0]),
        sy: scale(l.scale[1]),
        mirror: l.mirror,
        angle: (l.angle as f32).to_radians(),
        color: l.color.map(|c| f32::from(c) / 255.0),
    }
}

/// Esquinas del rectángulo de una capa ya transformada.
fn bounds(p: &Placed) -> (f32, f32, f32, f32) {
    let (hw, hh) = (
        p.image.width as f32 * p.sx / 2.0,
        p.image.height as f32 * p.sy / 2.0,
    );
    let (sin, cos) = p.angle.sin_cos();
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in [(-hw, -hh), (hw, -hh), (-hw, hh), (hw, hh)] {
        let (rx, ry) = (x * cos - y * sin + p.cx, x * sin + y * cos + p.cy);
        b = (b.0.min(rx), b.1.min(ry), b.2.max(rx), b.3.max(ry));
    }
    b
}

/// Dibuja todas las capas en un lienzo del tamaño justo.
fn compose(layers: &[Placed]) -> Image {
    if layers.is_empty() {
        return Image {
            width: 1,
            height: 1,
            pixels: vec![0; 4],
        };
    }
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in layers {
        let (x0, y0, x1, y1) = bounds(p);
        b = (b.0.min(x0), b.1.min(y0), b.2.max(x1), b.3.max(y1));
    }
    let (ox, oy) = (b.0.floor() - 1.0, b.1.floor() - 1.0);
    let width = (b.2.ceil() - ox + 1.0) as u32;
    let height = (b.3.ceil() - oy + 1.0) as u32;
    let mut canvas = vec![0f32; (width * height * 4) as usize];

    for p in layers {
        let (x0, y0, x1, y1) = bounds(p);
        let (sin, cos) = p.angle.sin_cos();
        let (w, h) = (p.image.width as f32, p.image.height as f32);
        let (cx0, cy0) = (
            (x0 - ox).floor().max(0.0) as u32,
            (y0 - oy).floor().max(0.0) as u32,
        );
        let (cx1, cy1) = (
            ((x1 - ox).ceil() as u32).min(width),
            ((y1 - oy).ceil() as u32).min(height),
        );

        for y in cy0..cy1 {
            for x in cx0..cx1 {
                // Del píxel del lienzo al píxel de la imagen (transformación inversa).
                let (px, py) = (x as f32 + 0.5 + ox - p.cx, y as f32 + 0.5 + oy - p.cy);
                let (mut u, v) = ((px * cos + py * sin) / p.sx, (-px * sin + py * cos) / p.sy);
                if p.mirror {
                    u = -u;
                }
                let (sx, sy) = ((u + w / 2.0).floor(), (v + h / 2.0).floor());
                if sx < 0.0 || sy < 0.0 || sx >= w || sy >= h {
                    continue;
                }
                let si = ((sy as u32 * p.image.width + sx as u32) * 4) as usize;
                let src = &p.image.pixels[si..si + 4];
                let sa = f32::from(src[3]) / 255.0 * p.color[3];
                if sa <= 0.0 {
                    continue;
                }
                let di = ((y * width + x) * 4) as usize;
                let da = canvas[di + 3];
                let out_a = sa + da * (1.0 - sa);
                for c in 0..3 {
                    let sc = f32::from(src[c]) / 255.0 * p.color[c];
                    canvas[di + c] = (sc * sa + canvas[di + c] * da * (1.0 - sa)) / out_a;
                }
                canvas[di + 3] = out_a;
            }
        }
    }

    let pixels = canvas
        .iter()
        .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    Image {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use rochargen_formats::grf::Grf;
    use std::io::{Cursor, Write};

    const ROJO: [u8; 3] = [255, 0, 0];
    const AZUL: [u8; 3] = [0, 0, 255];
    const VERDE: [u8; 3] = [0, 255, 0];
    const AMARILLO: [u8; 3] = [255, 255, 0];
    const MAGENTA: [u8; 3] = [255, 0, 255];
    const GRIS: [u8; 3] = [90, 90, 90];

    const DATAINFO: &str = "data\\luafiles514\\lua files\\datainfo\\";
    const SPREDITINFO: &str = "data\\luafiles514\\lua files\\spreditinfo\\";

    /// SPR 1.1: una imagen de `w`×`h` de un solo color (índice 1).
    fn spr_de(color: [u8; 3], w: u16, h: u16) -> Vec<u8> {
        let mut d = b"SP".to_vec();
        d.extend_from_slice(&[1, 1]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend(std::iter::repeat_n(1u8, usize::from(w) * usize::from(h)));
        let mut pal = vec![0u8; 1024];
        pal[4..7].copy_from_slice(&color);
        d.extend_from_slice(&pal);
        d
    }

    fn spr(color: [u8; 3]) -> Vec<u8> {
        spr_de(color, 2, 2)
    }

    /// ACT 2.3 con `n` acciones; cada una con un fotograma, una capa en
    /// (0, 0) y un anclaje.
    fn act_n(anchor: (i32, i32), n: u16) -> Vec<u8> {
        let mut d = b"AC".to_vec();
        d.extend_from_slice(&[3, 2]);
        d.extend_from_slice(&n.to_le_bytes());
        d.extend_from_slice(&[0u8; 10]);
        for _ in 0..n {
            d.extend_from_slice(&1u32.to_le_bytes());
            d.extend_from_slice(&[0u8; 32]);
            d.extend_from_slice(&1u32.to_le_bytes());
            for v in [0i32, 0, 0, 0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend_from_slice(&[255, 255, 255, 255]);
            d.extend_from_slice(&1.0f32.to_le_bytes());
            for v in [0i32, 0, -1, 1, 0, anchor.0, anchor.1, 0] {
                d.extend_from_slice(&v.to_le_bytes()); // ángulo, tipo, evento, 1 anclaje (relleno, x, y, atributo)
            }
        }
        d.extend_from_slice(&0u32.to_le_bytes()); // eventos
        for _ in 0..n {
            d.extend_from_slice(&4.0f32.to_le_bytes()); // demora
        }
        d
    }

    fn act(anchor: (i32, i32)) -> Vec<u8> {
        act_n(anchor, 1)
    }

    /// IMF de dos capas (cuerpo, cabeza) con una acción y un fotograma.
    fn imf(cuerpo: i32, cabeza: i32) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&1.01f32.to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        for prioridad in [cuerpo, cabeza] {
            d.extend_from_slice(&1u32.to_le_bytes());
            d.extend_from_slice(&1u32.to_le_bytes());
            for v in [prioridad, 0, 0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        d
    }

    fn lua(texto: &str) -> Vec<u8> {
        encoding_rs::EUC_KR.encode(texto).0.into_owned()
    }

    fn grf(files: &[(String, Vec<u8>)]) -> Grf {
        let zlib = |data: &[u8]| {
            let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
            e.write_all(data).unwrap();
            e.finish().unwrap()
        };
        let (mut body, mut table) = (Vec::new(), Vec::new());
        for (name, content) in files {
            let packed = zlib(content);
            let aligned = (packed.len() as u32 + 7) & !7;
            let offset = body.len() as u32;
            body.extend_from_slice(&packed);
            body.resize(offset as usize + aligned as usize, 0);
            let (n, _, _) = encoding_rs::EUC_KR.encode(name);
            table.extend_from_slice(&n);
            table.push(0);
            for v in [packed.len() as u32, aligned, content.len() as u32] {
                table.extend_from_slice(&v.to_le_bytes());
            }
            table.push(1);
            table.extend_from_slice(&offset.to_le_bytes());
        }
        let packed_table = zlib(&table);
        let mut out = b"Master of Magic".to_vec();
        out.extend_from_slice(&[0u8; 15]);
        for v in [body.len() as u32, 0, files.len() as u32 + 7, 0x200] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&body);
        out.extend_from_slice(&(packed_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&(table.len() as u32).to_le_bytes());
        out.extend_from_slice(&packed_table);
        Grf::from_source(Box::new(Cursor::new(out))).unwrap()
    }

    /// Cuerpo rojo (anclaje 0, -10) y cabeza azul con el anclaje dado. Con
    /// (0, 0) la cabeza queda 10 píxeles más arriba, sin tapar el cuerpo.
    fn base(cabeza: (i32, i32)) -> Vec<(String, Vec<u8>)> {
        vec![
            (
                "data\\sprite\\인간족\\몸통\\남\\초보자_남.spr".into(),
                spr(ROJO),
            ),
            (
                "data\\sprite\\인간족\\몸통\\남\\초보자_남.act".into(),
                act_n((0, -10), 8),
            ),
            (
                "data\\sprite\\인간족\\머리통\\남\\1_남.spr".into(),
                spr(AZUL),
            ),
            (
                "data\\sprite\\인간족\\머리통\\남\\1_남.act".into(),
                act_n(cabeza, 8),
            ),
        ]
    }

    /// Una parte del equipo, con el mismo anclaje del cuerpo (cae encima).
    fn parte(files: &mut Vec<(String, Vec<u8>)>, base: &str, color: [u8; 3]) {
        files.push((format!("{base}.spr"), spr(color)));
        files.push((format!("{base}.act"), act_n((0, -10), 8)));
    }

    fn generador(files: Vec<(String, Vec<u8>)>) -> Chargen {
        Chargen::new(Client::from_grfs(
            vec![("prueba.grf".into(), grf(&files))],
            None,
        ))
        .unwrap()
    }

    /// ¿Hay algún píxel opaco de ese color?
    fn tiene(img: &Image, rgb: [u8; 3]) -> bool {
        img.pixels
            .chunks_exact(4)
            .any(|p| p[..3] == rgb && p[3] == 255)
    }

    #[test]
    fn la_cabeza_se_encaja_en_el_anclaje_del_cuerpo() {
        let cliente = Client::from_grfs(
            vec![(
                "prueba.grf".into(),
                grf(&[
                    (
                        "data\\sprite\\인간족\\몸통\\남\\초보자_남.spr".into(),
                        spr(ROJO),
                    ),
                    (
                        "data\\sprite\\인간족\\몸통\\남\\초보자_남.act".into(),
                        act((0, -10)),
                    ),
                    (
                        "data\\sprite\\인간족\\머리통\\남\\1_남.spr".into(),
                        spr(AZUL),
                    ),
                    (
                        "data\\sprite\\인간족\\머리통\\남\\1_남.act".into(),
                        act((0, 0)),
                    ),
                ]),
            )],
            None,
        );
        let chargen = Chargen::new(cliente).unwrap();
        let img = chargen.render(&Appearance::default()).unwrap();

        let fila_de = |rgb: [u8; 3]| {
            (0..img.height).find(|&y| {
                (0..img.width).any(|x| {
                    let i = ((y * img.width + x) * 4) as usize;
                    img.pixels[i..i + 3] == rgb && img.pixels[i + 3] == 255
                })
            })
        };
        let cuerpo = fila_de(ROJO).expect("cuerpo dibujado");
        let cabeza = fila_de(AZUL).expect("cabeza dibujada");
        assert_eq!(
            cuerpo - cabeza,
            10,
            "la cabeza va 10 píxeles sobre el cuerpo"
        );
    }

    #[test]
    fn el_arma_sale_de_la_tabla_y_va_encima_del_cuerpo() {
        let mut files = base((0, 0));
        files.push((
            format!("{DATAINFO}weapontable.lub"),
            lua("Weapon_IDs = { WEAPONTYPE_SWORD = 2, WEAPONTYPE_Saber = 60 }\n\
                 WeaponNameTable = { [Weapon_IDs.WEAPONTYPE_SWORD] = \"_검\" }\n\
                 Expansion_Weapon_IDs = { [Weapon_IDs.WEAPONTYPE_Saber] = Weapon_IDs.WEAPONTYPE_SWORD }\n\
                 function GetRealWeaponId(id) return id end\n"),
        ));
        parte(
            &mut files,
            "data\\sprite\\인간족\\초보자\\초보자_남_검",
            VERDE,
        );
        let g = generador(files);
        assert!(g.warnings().iter().all(|w| !w.starts_with("weapontable")));

        for vista in [2, 60] {
            let img = g
                .render(&Appearance {
                    weapon: vista,
                    ..Appearance::default()
                })
                .unwrap();
            assert!(tiene(&img, VERDE) && !tiene(&img, ROJO), "vista {vista}");
        }
        // Un arma que no está en la tabla no se dibuja ni falla.
        let img = g
            .render(&Appearance {
                weapon: 7,
                ..Appearance::default()
            })
            .unwrap();
        assert!(tiene(&img, ROJO) && !tiene(&img, VERDE));
    }

    #[test]
    fn el_escudo_va_detras_si_el_personaje_mira_hacia_atras() {
        let mut files = base((0, 0));
        parte(
            &mut files,
            "data\\sprite\\방패\\초보자\\초보자_남_가드",
            AMARILLO,
        );
        parte(
            &mut files,
            "data\\sprite\\방패\\초보자\\초보자_남_2189_방패",
            AMARILLO,
        );
        let g = generador(files);
        for (escudo, direccion, delante) in [(1, 0, true), (1, 4, false), (2189, 7, true)] {
            let img = g
                .render(&Appearance {
                    shield: escudo,
                    direction: direccion,
                    ..Appearance::default()
                })
                .unwrap();
            assert_eq!(tiene(&img, AMARILLO), delante, "dirección {direccion}");
            assert_eq!(tiene(&img, ROJO), !delante, "dirección {direccion}");
        }
    }

    #[test]
    fn la_capa_va_detras_en_los_fotogramas_de_la_tabla() {
        let mut files = base((0, 0));
        files.push((
            format!("{DATAINFO}spriterobeid.lub"),
            lua("SPRITE_ROBE_IDs = { ROBE_WINGS = 1 }\n"),
        ));
        files.push((
            format!("{DATAINFO}spriterobename.lub"),
            lua("RobeNameTable = { [SPRITE_ROBE_IDs.ROBE_WINGS] = \"천사날개\" }\n"),
        ));
        files.push((
            format!("{SPREDITINFO}2dlayerdir_f.lub"),
            lua("LAYER_BIG = 0\nLAYER_SMALL = 1\n\
                 LayerSizeTypeList = { [SPRITE_ROBE_IDs.ROBE_WINGS] = LAYER_BIG }\n\
                 function GetLayerSizeType(id) if LayerSizeTypeList[id] == nil then return LAYER_BIG end return 0 end\n"),
        ));
        // Novice, acción 0 (parado mirando al sur), fotograma 0: detrás.
        files.push((
            format!("{SPREDITINFO}_new_biglayerdir_male.lub"),
            lua("_New_BigLayerDir_M = { [0] = { [0] = { 0 } } }\n"),
        ));
        parte(
            &mut files,
            "data\\sprite\\로브\\천사날개\\남\\초보자_남",
            MAGENTA,
        );
        let g = generador(files);

        for (direccion, delante) in [(0, false), (1, true)] {
            let img = g
                .render(&Appearance {
                    robe: 1,
                    direction: direccion,
                    ..Appearance::default()
                })
                .unwrap();
            assert_eq!(tiene(&img, MAGENTA), delante, "dirección {direccion}");
            assert_eq!(tiene(&img, ROJO), !delante, "dirección {direccion}");
        }
    }

    #[test]
    fn el_imf_manda_la_cabeza_detras_del_cuerpo() {
        for (cabeza, detras) in [(0, false), (1, true)] {
            // Cabeza con el mismo anclaje del cuerpo: se tapan entre sí.
            let mut files = base((0, -10));
            files.push(("data\\imf\\초보자_남.imf".into(), imf(1 - cabeza, cabeza)));
            let img = generador(files).render(&Appearance::default()).unwrap();
            assert_eq!(tiene(&img, ROJO), detras);
            assert_eq!(tiene(&img, AZUL), !detras);
        }
    }

    #[test]
    fn la_sombra_va_debajo_y_se_puede_quitar() {
        let mut files = base((0, 0));
        files.push(("data\\sprite\\shadow.spr".into(), spr_de(GRIS, 4, 4)));
        files.push(("data\\sprite\\shadow.act".into(), act((0, -10))));
        let g = generador(files);
        let img = g.render(&Appearance::default()).unwrap();
        assert!(
            tiene(&img, GRIS) && tiene(&img, ROJO),
            "sombra bajo el cuerpo"
        );
        let img = g
            .render(&Appearance {
                shadow: false,
                ..Appearance::default()
            })
            .unwrap();
        assert!(!tiene(&img, GRIS));
    }

    #[test]
    fn una_tabla_compilada_da_un_aviso_y_no_impide_dibujar() {
        let mut files = base((0, 0));
        files.push((
            format!("{DATAINFO}weapontable.lub"),
            b"\x1bLuaQ\x00\x01\x04".to_vec(),
        ));
        parte(
            &mut files,
            "data\\sprite\\인간족\\초보자\\초보자_남_검",
            VERDE,
        );
        let g = generador(files);
        assert!(g
            .warnings()
            .iter()
            .any(|w| w.starts_with("weapontable.lub") && w.contains("compilada")));
        let img = g
            .render(&Appearance {
                weapon: 2,
                ..Appearance::default()
            })
            .unwrap();
        assert!(tiene(&img, ROJO) && !tiene(&img, VERDE));
    }

    #[test]
    fn si_la_version_en_texto_esta_en_la_otra_carpeta_se_usa_esa() {
        let mut files = base((0, 0));
        files.push((
            format!("{DATAINFO}weapontable.lub"),
            b"\x1bLuaQ\x00\x01\x04".to_vec(),
        ));
        files.push((
            "data\\lua files\\datainfo\\weapontable.lub".into(),
            lua("WeaponNameTable = { [2] = \"_검\" }\n"),
        ));
        parte(
            &mut files,
            "data\\sprite\\인간족\\초보자\\초보자_남_검",
            VERDE,
        );
        let g = generador(files);
        let img = g
            .render(&Appearance {
                weapon: 2,
                ..Appearance::default()
            })
            .unwrap();
        assert!(tiene(&img, VERDE));
    }
}
