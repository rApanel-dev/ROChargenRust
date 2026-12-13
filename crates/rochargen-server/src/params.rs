//! Parámetros de `GET /character`, `GET /item` y `GET /mob`: lectura estricta
//! y normalización.
//!
//! En `/character` y `/mob` solo se aceptan números y valores de una lista
//! fija: ningún texto del usuario llega a una ruta del cliente. En `/item`, el único
//! texto es el nombre del sprite, que se valida aparte y solo puede apuntar a
//! dos carpetas fijas del cliente. Un parámetro desconocido, repetido o fuera
//! de rango es un error 400 con un mensaje claro.

use std::collections::HashSet;

use rochargen_render::{action, jobs, Appearance, Canvas, MobMotion, Sex};

/// Largo máximo de la consulta.
pub const MAX_QUERY: usize = 1024;

/// Formato de la respuesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Webp,
    Apng,
    Gif,
}

impl Format {
    pub fn content_type(self) -> &'static str {
        match self {
            // El APNG es un PNG: así lo muestran todos los navegadores.
            Format::Png | Format::Apng => "image/png",
            Format::Webp => "image/webp",
            Format::Gif => "image/gif",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Webp => "webp",
            Format::Apng => "apng",
            Format::Gif => "gif",
        }
    }
}

/// Límites que vienen de la configuración.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_scale: u32,
    pub max_side: u32,
}

/// Una petición ya validada.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub appearance: Appearance,
    pub canvas: Canvas,
    pub scale: u32,
    pub format: Format,
    pub animate: bool,
}

impl Request {
    /// Clave canónica: dos peticiones que dan la misma imagen tienen la
    /// misma clave (por ejemplo, `frame` no cuenta en una pose quieta).
    pub fn key(&self) -> String {
        let a = &self.appearance;
        let canvas = match self.canvas {
            Canvas::Crop => "crop".to_string(),
            Canvas::Fixed {
                width,
                height,
                feet_x,
                feet_y,
            } => format!("{width}x{height}@{feet_x},{feet_y}"),
        };
        format!(
            "j{}s{}h{}hc{}c{}t{}m{}b{}w{}sh{}r{}sd{}a{}d{}f{}hd{}v{}|{canvas}|x{}|{}|{}",
            a.job,
            match a.sex {
                Sex::Male => "m",
                Sex::Female => "f",
            },
            a.hair_style,
            a.hair_color,
            a.clothes_color,
            a.head_top,
            a.head_mid,
            a.head_bottom,
            a.weapon,
            a.shield,
            a.robe,
            u8::from(a.shadow),
            a.action,
            a.direction,
            a.frame,
            a.head_direction,
            if a.head_only { "head" } else { "full" },
            self.scale,
            self.format.name(),
            u8::from(self.animate),
        )
    }
}

fn number(name: &str, value: &str, min: u32, max: u32) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("«{name}» debe ser un número entre {min} y {max}"))
}

fn flag(name: &str, value: &str) -> Result<bool, String> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("«{name}» debe ser 0 o 1")),
    }
}

/// Lee la consulta de `GET /character`.
pub fn parse(query: &str, limits: Limits) -> Result<Request, String> {
    if query.len() > MAX_QUERY {
        return Err(format!("la consulta pasa de {MAX_QUERY} caracteres"));
    }
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_str(query).map_err(|_| "consulta mal formada".to_string())?;

    let mut a = Appearance::default();
    let mut canvas = Canvas::Crop;
    let mut scale = 1;
    let mut format = Format::Png;
    let mut animate = false;
    let mut seen = HashSet::new();
    let mut action_given = false;
    const ID: u32 = u32::MAX;

    for (name, value) in &pairs {
        if !seen.insert(name.as_str()) {
            return Err(format!("parámetro repetido: «{name}»"));
        }
        let v = value.trim();
        match name.as_str() {
            "job" => {
                a.job = number(name, v, 0, ID)?;
                if jobs::sprite_name(a.job).is_none() {
                    return Err(format!("clase {} desconocida", a.job));
                }
            }
            "sex" => {
                a.sex = match v.to_ascii_lowercase().as_str() {
                    "m" => Sex::Male,
                    "f" => Sex::Female,
                    _ => return Err("«sex» debe ser m o f".into()),
                }
            }
            "hair" => a.hair_style = number(name, v, 0, 10_000)?,
            "hair_color" => a.hair_color = number(name, v, 0, 10_000)?,
            "clothes" => a.clothes_color = number(name, v, 0, 10_000)?,
            "top" => a.head_top = number(name, v, 0, ID)?,
            "mid" => a.head_mid = number(name, v, 0, ID)?,
            "bottom" => a.head_bottom = number(name, v, 0, ID)?,
            "weapon" => a.weapon = number(name, v, 0, ID)?,
            "shield" => a.shield = number(name, v, 0, ID)?,
            "robe" => a.robe = number(name, v, 0, ID)?,
            "shadow" => a.shadow = flag(name, v)?,
            "action" => {
                a.action = number(name, v, 0, 12)?;
                action_given = true;
            }
            "view" => {
                a.head_only = match v.to_ascii_lowercase().as_str() {
                    "full" => false,
                    "head" => true,
                    _ => return Err("«view» debe ser full o head".into()),
                }
            }
            "dir" => a.direction = number(name, v, 0, 7)? as u8,
            "frame" => a.frame = number(name, v, 0, 63)?,
            "head" => a.head_direction = number(name, v, 0, 2)? as u8,
            "scale" => scale = number(name, v, 1, limits.max_scale)?,
            "anim" => animate = flag(name, v)?,
            "format" => {
                format = match v.to_ascii_lowercase().as_str() {
                    "png" => Format::Png,
                    "webp" => Format::Webp,
                    "apng" => Format::Apng,
                    "gif" => Format::Gif,
                    _ => return Err("«format» debe ser png, webp, apng o gif".into()),
                }
            }
            "canvas" => {
                canvas = match v.to_ascii_lowercase().as_str() {
                    "crop" => Canvas::Crop,
                    "podium" => Canvas::podium(),
                    // ANCHOxALTO (pies centrados) o ANCHOxALTO@X,Y (pies en X,Y).
                    other => Canvas::parse_fixed(other)
                        .filter(|c| match *c {
                            Canvas::Fixed { width, height, .. } => {
                                (1..=limits.max_side).contains(&width)
                                    && (1..=limits.max_side).contains(&height)
                            }
                            Canvas::Crop => false,
                        })
                        .ok_or_else(|| {
                            let max = limits.max_side;
                            format!(
                                "«canvas» debe ser crop, podium, ANCHOxALTO o ANCHOxALTO@X,Y \
                                 (cada lado de 1 a {max}; los pies X,Y dentro del lienzo)"
                            )
                        })?,
                }
            }
            _ => return Err(format!("parámetro desconocido: «{name}»")),
        }
    }

    match (format, animate) {
        (Format::Apng, _) => animate = true,
        (Format::Png, true) => format = Format::Apng,
        (Format::Webp, true) => {
            return Err("WebP animado no está soportado: usa format=apng o format=gif".into())
        }
        _ => {}
    }

    // La cabeza sola va parada y de frente, salvo que se pida otra pose.
    if a.head_only && !action_given {
        a.action = action::STAND;
    }
    if a.head_only {
        a.weapon = 0;
        a.shield = 0;
        a.robe = 0;
        a.shadow = false;
    }

    // Normalizar lo que no cambia la imagen, para aprovechar la caché.
    if action::is_still(a.action) {
        a.frame = 0;
    } else {
        a.head_direction = 0;
        if animate {
            a.frame = 0;
        }
    }

    Ok(Request {
        appearance: a,
        canvas,
        scale,
        format,
        animate,
    })
}

/// Qué imagen del ítem se pide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// El ícono del inventario (`texture\유저인터페이스\item\`).
    Icon,
    /// La imagen grande de la descripción (`texture\유저인터페이스\collection\`).
    Large,
}

impl ItemKind {
    /// Carpeta del cliente donde está la imagen.
    pub fn folder(self) -> &'static str {
        match self {
            ItemKind::Icon => "data\\texture\\유저인터페이스\\item\\",
            ItemKind::Large => "data\\texture\\유저인터페이스\\collection\\",
        }
    }

    fn name(self) -> &'static str {
        match self {
            ItemKind::Icon => "icono",
            ItemKind::Large => "grande",
        }
    }
}

/// Largo máximo del nombre del sprite, en caracteres.
pub const MAX_SPRITE: usize = 100;

/// Una petición de `GET /item` ya validada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRequest {
    /// `identifiedResourceName` del itemInfo, en UTF-8.
    pub sprite: String,
    pub kind: ItemKind,
    pub scale: u32,
    pub format: Format,
}

impl ItemRequest {
    /// Ruta del BMP dentro del cliente.
    pub fn path(&self) -> String {
        format!("{}{}.bmp", self.kind.folder(), self.sprite)
    }

    /// Clave canónica (el sprite sin distinguir mayúsculas ASCII, como el cliente).
    pub fn key(&self) -> String {
        format!(
            "item|{}|{}|x{}|{}",
            self.kind.name(),
            self.sprite.to_ascii_lowercase(),
            self.scale,
            self.format.name()
        )
    }
}

/// Lee la consulta de `GET /item?sprite=빨간포션&tipo=icono&format=png&scale=1`.
pub fn parse_item(query: &str, limits: Limits) -> Result<ItemRequest, String> {
    if query.len() > MAX_QUERY {
        return Err(format!("la consulta pasa de {MAX_QUERY} caracteres"));
    }
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_str(query).map_err(|_| "consulta mal formada".to_string())?;
    let mut sprite = None;
    let mut kind = ItemKind::Icon;
    let mut scale = 1;
    let mut format = Format::Png;
    let mut seen = HashSet::new();
    for (name, value) in &pairs {
        if !seen.insert(name.as_str()) {
            return Err(format!("parámetro repetido: «{name}»"));
        }
        let v = value.trim();
        match name.as_str() {
            "sprite" => sprite = Some(v.to_string()),
            "tipo" => {
                kind = match v.to_ascii_lowercase().as_str() {
                    "icono" => ItemKind::Icon,
                    "grande" => ItemKind::Large,
                    _ => return Err("«tipo» debe ser icono o grande".into()),
                }
            }
            "scale" => scale = number(name, v, 1, limits.max_scale)?,
            "format" => {
                format = match v.to_ascii_lowercase().as_str() {
                    "png" => Format::Png,
                    "webp" => Format::Webp,
                    _ => return Err("«format» debe ser png o webp".into()),
                }
            }
            _ => return Err(format!("parámetro desconocido: «{name}»")),
        }
    }
    let sprite = sprite.ok_or("falta «sprite»: el identifiedResourceName del ítem")?;
    let bad = sprite.is_empty()
        || sprite.chars().count() > MAX_SPRITE
        || sprite.contains("..")
        || sprite
            .chars()
            .any(|c| matches!(c, '\\' | '/' | ':' | '\0') || c.is_control());
    if bad {
        return Err(format!(
            "«sprite» inválido: hasta {MAX_SPRITE} caracteres, sin \\ / : ni .."
        ));
    }
    Ok(ItemRequest {
        sprite,
        kind,
        scale,
        format,
    })
}

/// Una petición de `/mob` ya validada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobRequest {
    /// ID del monstruo en rAthena (el mismo que usa el cliente).
    pub id: u32,
    /// Dirección 0-7 (0 = de frente).
    pub direction: u8,
    pub scale: u32,
    /// Espera (por defecto), caminar o auto (camina si la espera está quieta).
    pub motion: MobMotion,
    /// Velocidad de rAthena (`WalkSpeed`, 150 = normal): ajusta la demora al caminar.
    pub walk_speed: Option<u32>,
}

impl MobRequest {
    pub fn key(&self) -> String {
        format!(
            "mob|{}|d{}|x{}|{:?}|v{}|gif",
            self.id,
            self.direction,
            self.scale,
            self.motion,
            self.walk_speed.unwrap_or(0)
        )
    }
}

/// Lee la consulta de `GET /mob?id=1002&direccion=0&scale=1&accion=espera&velocidad=150`.
/// Siempre responde un GIF animado.
pub fn parse_mob(query: &str, limits: Limits) -> Result<MobRequest, String> {
    if query.len() > MAX_QUERY {
        return Err(format!("la consulta pasa de {MAX_QUERY} caracteres"));
    }
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_str(query).map_err(|_| "consulta mal formada".to_string())?;
    let mut id = None;
    let mut direction = 0;
    let mut scale = 1;
    let mut motion = MobMotion::Idle;
    let mut walk_speed = None;
    let mut seen = HashSet::new();
    for (name, value) in &pairs {
        if !seen.insert(name.as_str()) {
            return Err(format!("parámetro repetido: «{name}»"));
        }
        let v = value.trim();
        match name.as_str() {
            "id" => id = Some(number(name, v, 1, 999_999_999)?),
            "direccion" => direction = number(name, v, 0, 7)? as u8,
            "scale" => scale = number(name, v, 1, limits.max_scale)?,
            "accion" => {
                motion = match v {
                    "espera" => MobMotion::Idle,
                    "caminar" => MobMotion::Walk,
                    "auto" => MobMotion::Auto,
                    _ => return Err("«accion» va de espera, caminar o auto".into()),
                }
            }
            "velocidad" => walk_speed = Some(number(name, v, 20, 1000)?),
            _ => return Err(format!("parámetro desconocido: «{name}»")),
        }
    }
    let id = id.ok_or("falta «id»: el ID del monstruo")?;
    Ok(MobRequest {
        id,
        direction,
        scale,
        motion,
        walk_speed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits {
        max_scale: 4,
        max_side: 512,
    };

    #[test]
    fn lee_una_peticion_completa() {
        let r = parse(
            "job=4008&sex=f&hair=5&hair_color=3&top=706&weapon=2&shield=1&robe=1&dir=1&scale=2&canvas=podium&format=webp",
            L,
        )
        .unwrap();
        let a = &r.appearance;
        assert_eq!(
            (a.job, a.sex, a.hair_style, a.head_top),
            (4008, Sex::Female, 5, 706)
        );
        assert_eq!(a.action, action::READY, "guardia por defecto");
        assert_eq!((r.scale, r.format, r.animate), (2, Format::Webp, false));
        assert_eq!(r.canvas, Canvas::podium());
        assert_eq!(parse("", L).unwrap().format, Format::Png);
        assert_eq!(
            parse("canvas=290x205@145,155", L).unwrap().canvas,
            Canvas::Fixed {
                width: 290,
                height: 205,
                feet_x: 145,
                feet_y: 155,
            }
        );
    }

    #[test]
    fn rechaza_lo_desconocido_repetido_o_fuera_de_rango() {
        for (q, texto) in [
            ("jobb=1", "desconocido"),
            ("job=1&job=2", "repetido"),
            ("job=99999", "desconocida"),
            ("dir=8", "«dir»"),
            ("scale=5", "«scale»"),
            ("canvas=0x10", "«canvas»"),
            ("canvas=600x10", "«canvas»"),
            ("canvas=../../etc", "«canvas»"),
            ("canvas=10x10@11,5", "«canvas»"),
            ("canvas=600x10@1,1", "«canvas»"),
            ("canvas=10x10@5", "«canvas»"),
            ("sex=x", "«sex»"),
            ("format=bmp", "«format»"),
            ("format=webp&anim=1", "WebP animado"),
            ("hair=-1", "«hair»"),
            ("shadow=si", "«shadow»"),
        ] {
            let e = parse(q, L).unwrap_err();
            assert!(e.contains(texto), "{q}: {e}");
        }
        assert!(parse(&"a".repeat(MAX_QUERY + 1), L).is_err());
    }

    #[test]
    fn normaliza_para_la_cache() {
        let k = |q: &str| parse(q, L).unwrap().key();
        // Pose quieta: el fotograma no cuenta.
        assert_eq!(k("action=0&frame=1"), k("action=0&frame=2"));
        // En movimiento: la dirección de la cabeza no cuenta.
        assert_eq!(k("action=1&head=2"), k("action=1"));
        // Animada: el fotograma no cuenta; png + anim = apng.
        assert_eq!(k("anim=1&frame=3"), k("format=apng"));
        assert_ne!(k("dir=1"), k("dir=2"));
        // Los pies explícitos en el lugar de siempre dan la misma imagen.
        assert_eq!(k("canvas=160x170"), k("canvas=160x170@80,149"));
        assert_ne!(k("canvas=160x170"), k("canvas=160x170@80,140"));
        // Cabeza sola: parada por defecto, y el equipo no cuenta.
        let r = parse("view=head&weapon=2", L).unwrap();
        assert!(r.appearance.head_only);
        assert_eq!(r.appearance.action, action::STAND);
        assert_eq!(k("view=head&weapon=2&robe=1"), k("view=head"));
        assert_eq!(parse("view=head&action=2", L).unwrap().appearance.action, 2);
        assert_ne!(k("view=head"), k("action=0"));
        assert!(parse("view=torso", L).is_err());
    }
}
