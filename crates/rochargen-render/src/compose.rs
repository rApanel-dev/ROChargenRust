//! Composición de un personaje: cuerpo + cabeza + accesorios.
//!
//! Cada parte tiene su SPR (imágenes) y su ACT (dónde va cada imagen en cada
//! fotograma). Las partes se encajan con los **puntos de anclaje**: la cabeza
//! y los accesorios se desplazan `anclaje del cuerpo − anclaje de la parte`.
//! Cada capa del ACT se dibuja centrada en su posición, con espejo, escala,
//! rotación y color.
//!
//! Orden de dibujo (de atrás hacia adelante): cuerpo, cabeza, accesorio bajo,
//! medio y alto. El orden especial de algunas direcciones (IMF y capas
//! detrás del cuerpo) llega en una fase posterior.

use std::collections::HashMap;

use rochargen_formats::act::{Act, Anchor, Layer, Motion};
use rochargen_formats::luatable::{Key, LuaTables};
use rochargen_formats::pal::Palette;
use rochargen_formats::spr::{Image, Sprite};
use rochargen_formats::vfs::Client;
use rochargen_formats::{Error, Result};

use crate::jobs;

/// Carpetas donde el cliente guarda sus tablas de datos, por prioridad.
const DATAINFO: [&str; 2] = [
    "data\\luafiles514\\lua files\\datainfo\\",
    "data\\lua files\\datainfo\\",
];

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
    accessories: HashMap<i64, String>,
}

impl Chargen {
    /// Abre el generador sobre un cliente: lee las tablas de accesorios.
    pub fn new(client: Client) -> Result<Self> {
        let accessories = load_accessories(&client)?;
        Ok(Self {
            client,
            accessories,
        })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Cantidad de accesorios con nombre de sprite en las tablas del cliente.
    pub fn accessory_count(&self) -> usize {
        self.accessories.len()
    }

    /// Nombre del sprite de un accesorio por su ID de vista.
    pub fn accessory_name(&self, view: u32) -> Option<&str> {
        self.accessories.get(&i64::from(view)).map(String::as_str)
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

    /// Dibuja el personaje. La imagen sale recortada a su contenido, con un
    /// píxel de margen.
    pub fn render(&self, a: &Appearance) -> Result<Image> {
        let job = jobs::sprite_name(a.job)
            .ok_or_else(|| Error::NotFound(format!("clase {} sin sprite conocido", a.job)))?;
        let s = a.sex.folder();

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
            let Some(name) = self.accessory_name(view) else {
                continue;
            };
            match self.part(&format!("data\\sprite\\악세사리\\{s}\\{s}{name}"), None) {
                Ok(part) => gears.push(part),
                Err(Error::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }

        let action = (a.action * 8 + u32::from(a.direction % 8)) as usize;
        let body_motion = pick_motion(&body.act, action, a.frame)?;
        let body_anchor = body_motion.anchors.first().copied();

        let mut placed = Vec::new();
        place(&mut placed, &body, body_motion, (0, 0));
        for part in std::iter::once(&head).chain(gears.iter()) {
            let motion = pick_motion(&part.act, action, a.frame)?;
            let offset = anchor_offset(body_anchor, motion.anchors.first().copied());
            place(&mut placed, part, motion, offset);
        }

        Ok(compose(&placed))
    }
}

fn load_accessories(client: &Client) -> Result<HashMap<i64, String>> {
    for dir in DATAINFO {
        let ids = format!("{dir}accessoryid.lub");
        let names = format!("{dir}accname.lub");
        if !(client.exists(&ids) && client.exists(&names)) {
            continue;
        }
        let mut lua = LuaTables::new();
        lua.load(&client.read(&ids)?)?;
        lua.load(&client.read(&names)?)?;
        let mut out = HashMap::new();
        if let Some(table) = lua.table("AccNameTable") {
            for (key, value) in table {
                if let (Key::Int(id), Some(name)) = (key, value.as_str()) {
                    out.insert(*id, name.to_string());
                }
            }
        }
        return Ok(out);
    }
    Ok(HashMap::new())
}

/// Fotograma de una acción. Si la parte no tiene esa acción, usa la misma
/// dirección de la acción de estar parado; el fotograma da la vuelta.
fn pick_motion(act: &Act, action: usize, frame: u32) -> Result<&Motion> {
    let a = act
        .actions
        .get(action)
        .or_else(|| act.actions.get(action % 8))
        .ok_or_else(|| Error::NotFound(format!("acción {action}")))?;
    if a.motions.is_empty() {
        return Err(Error::NotFound(format!("fotogramas de la acción {action}")));
    }
    Ok(&a.motions[frame as usize % a.motions.len()])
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

    /// SPR 1.1: una imagen 2×2 de un solo color (índice 1).
    fn spr(color: [u8; 3]) -> Vec<u8> {
        let mut d = b"SP".to_vec();
        d.extend_from_slice(&[1, 1]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&[1, 1, 1, 1]);
        let mut pal = vec![0u8; 1024];
        pal[4..7].copy_from_slice(&color);
        d.extend_from_slice(&pal);
        d
    }

    /// ACT 2.3: una acción, un fotograma, una capa en (0, 0) y un anclaje.
    fn act(anchor: (i32, i32)) -> Vec<u8> {
        let mut d = b"AC".to_vec();
        d.extend_from_slice(&[3, 2]);
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&[0u8; 10]);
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
        d.extend_from_slice(&0u32.to_le_bytes()); // eventos
        d.extend_from_slice(&4.0f32.to_le_bytes()); // demora
        d
    }

    fn grf(files: &[(&str, Vec<u8>)]) -> Grf {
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

    #[test]
    fn la_cabeza_se_encaja_en_el_anclaje_del_cuerpo() {
        let cliente = Client::from_grfs(
            vec![(
                "prueba.grf".into(),
                grf(&[
                    (
                        "data\\sprite\\인간족\\몸통\\남\\초보자_남.spr",
                        spr([255, 0, 0]),
                    ),
                    (
                        "data\\sprite\\인간족\\몸통\\남\\초보자_남.act",
                        act((0, -10)),
                    ),
                    (
                        "data\\sprite\\인간족\\머리통\\남\\1_남.spr",
                        spr([0, 0, 255]),
                    ),
                    ("data\\sprite\\인간족\\머리통\\남\\1_남.act", act((0, 0))),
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
        let cuerpo = fila_de([255, 0, 0]).expect("cuerpo dibujado");
        let cabeza = fila_de([0, 0, 255]).expect("cabeza dibujada");
        assert_eq!(
            cuerpo - cabeza,
            10,
            "la cabeza va 10 píxeles sobre el cuerpo"
        );
    }
}
