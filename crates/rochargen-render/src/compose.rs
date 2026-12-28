//! Composición de un personaje: sombra, capa, escudo, cuerpo, cabeza,
//! accesorios y arma. También dibuja monstruos (ver
//! [`Chargen::animate_monster`]).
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
//!
//! **Poses quietas:** en «parado» y «sentado» los fotogramas del ACT no son
//! una animación, sino hacia dónde mira la cabeza (al frente o a cada lado).
//! Por eso esas poses usan [`Appearance::head_direction`] y el cuerpo no se
//! anima. Los accesorios de cabeza sí, como en el cliente: si su acción trae
//! más de un fotograma por dirección de la cabeza, se reparten en tres grupos
//! y el de la dirección actual se repite en bucle con su propia demora.
//!
//! **Lienzo:** [`Canvas::Crop`] recorta al contenido; [`Canvas::Fixed`] deja
//! los pies siempre en el mismo punto, para que varias figuras (un podio)
//! queden alineadas. En una animación todos los fotogramas comparten el
//! lienzo, para que el personaje no «salte».

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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
    /// En guardia: la pose por defecto, porque muestra el arma y el escudo
    /// (el cliente los oculta con el personaje parado).
    pub const READY: u32 = 4;
    pub const ATTACK: u32 = 5;

    /// ¿Pose quieta, donde los fotogramas son la dirección de la cabeza?
    pub fn is_still(action: u32) -> bool {
        matches!(action, STAND | SIT)
    }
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
    /// Acción base (ver [`action`]). Por defecto, en guardia.
    pub action: u32,
    /// Dirección 0-7 (0 = mirando al frente).
    pub direction: u8,
    /// Fotograma dentro de la acción (no se usa en las poses quietas).
    pub frame: u32,
    /// Hacia dónde mira la cabeza en las poses quietas (parado y sentado):
    /// 0 = al frente, 1 y 2 = a cada lado.
    pub head_direction: u8,
    /// Solo la cabeza (peinado, tintes y accesorios), sin cuerpo, equipo ni
    /// sombra: para avatares. Conviene con la pose parado (`action::STAND`).
    pub head_only: bool,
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
            action: action::READY,
            direction: 0,
            frame: 0,
            head_direction: 0,
            head_only: false,
        }
    }
}

impl Appearance {
    /// Fotograma que se dibuja cuando no se anima.
    fn still_frame(&self) -> u32 {
        if action::is_still(self.action) {
            u32::from(self.head_direction % 3)
        } else {
            self.frame
        }
    }
}

/// Dónde se dibuja el personaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Canvas {
    /// Ajustado al contenido, con un píxel de margen.
    Crop,
    /// Tamaño fijo, con los pies (el origen del cuerpo) en `(feet_x, feet_y)`.
    /// Lo que quede fuera del lienzo se corta.
    Fixed {
        width: u32,
        height: u32,
        feet_x: i32,
        feet_y: i32,
    },
}

impl Canvas {
    /// Lado máximo de un lienzo fijo, en píxeles.
    pub const MAX_SIDE: u32 = 2048;

    /// Lienzo fijo con los pies centrados y a un octavo del alto desde abajo
    /// (deja lugar para la sombra).
    pub fn fixed(width: u32, height: u32) -> Self {
        Canvas::Fixed {
            width,
            height,
            feet_x: (width / 2) as i32,
            feet_y: (height - height / 8) as i32,
        }
    }

    /// Lienzo del podio de rApanel (180×150, pies en 90, 132). Medido con el
    /// cliente real: en guardia, una lanza llega a ±85 px de los pies y un
    /// sombrero a 92 px hacia arriba; queda margen para accesorios altos.
    pub fn podium() -> Self {
        Canvas::fixed(PODIUM_WIDTH, PODIUM_HEIGHT)
    }

    /// Lee un lienzo fijo escrito como texto:
    /// - `ANCHOxALTO`: pies centrados, como [`Canvas::fixed`].
    /// - `ANCHOxALTO@X,Y`: pies en `(X, Y)`, que debe quedar dentro del
    ///   lienzo. Sirve para dejar más lugar abajo (un personaje caído) o a los
    ///   lados (una montura) sin agrandar todo el lienzo.
    ///
    /// No revisa el lado máximo: cada uso tiene el suyo (ver [`Canvas::MAX_SIDE`]).
    pub fn parse_fixed(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        let (size, feet) = match text.split_once('@') {
            Some((size, feet)) => (size, Some(feet)),
            None => (text.as_str(), None),
        };
        let (w, h) = size.split_once('x')?;
        let (width, height): (u32, u32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
        let Some(feet) = feet else {
            return Some(Canvas::fixed(width, height));
        };
        let (x, y) = feet.split_once(',')?;
        let (feet_x, feet_y): (u32, u32) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
        if feet_x > width || feet_y > height {
            return None;
        }
        Some(Canvas::Fixed {
            width,
            height,
            feet_x: feet_x as i32,
            feet_y: feet_y as i32,
        })
    }

    fn check(self) -> Result<()> {
        if let Canvas::Fixed { width, height, .. } = self {
            if !(1..=Self::MAX_SIDE).contains(&width) || !(1..=Self::MAX_SIDE).contains(&height) {
                return Err(Error::Format {
                    format: "LIENZO",
                    detail: format!(
                        "{width}×{height}: cada lado debe ir de 1 a {}",
                        Self::MAX_SIDE
                    ),
                });
            }
        }
        Ok(())
    }
}

/// Tamaño del lienzo del podio (ver [`Canvas::podium`]).
pub const PODIUM_WIDTH: u32 = 180;
pub const PODIUM_HEIGHT: u32 = 150;

/// Máximo de fotogramas de una animación.
pub const MAX_FRAMES: usize = 64;

/// Qué animación de un monstruo dibujar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MobMotion {
    /// De pie (acciones 0-7 del ACT).
    #[default]
    Idle,
    /// Caminando (acciones 8-15); si el ACT no la trae, de pie.
    Walk,
    /// De pie, salvo que esa animación sea de un solo fotograma (quieta):
    /// entonces caminando.
    Auto,
}

/// Una animación: fotogramas del mismo tamaño y la demora de cada uno.
#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub frames: Vec<Image>,
    pub delays_ms: Vec<u32>,
}

struct Part {
    sprite: Sprite,
    act: Act,
    palette: Option<Palette>,
}

/// Las partes de un personaje ya leídas del cliente.
struct Loaded {
    body: Arc<Part>,
    head: Arc<Part>,
    gears: Vec<Arc<Part>>,
    weapon: Option<Arc<Part>>,
    shield: Option<Arc<Part>>,
    robe: Option<Arc<Part>>,
    shadow: Option<Arc<Part>>,
    imf: Option<Imf>,
    /// Índice de acción en el ACT: acción base × 8 + dirección.
    action: usize,
    direction: u8,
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
///
/// Se puede compartir entre hilos (`Arc<Chargen>`): el cliente protege sus
/// archivos y la caché de partes tiene su propio candado.
pub struct Chargen {
    client: Client,
    tables: Tables,
    parts: Mutex<PartCache>,
}

/// Partes ya leídas y decodificadas, por ruta. Al llenarse se descarta la
/// que se usó hace más tiempo.
struct PartCache {
    map: HashMap<String, (Arc<Part>, u64)>,
    tick: u64,
    capacity: usize,
}

/// Partes que guarda la caché por defecto.
pub const DEFAULT_PART_CACHE: usize = 256;

impl Chargen {
    /// Abre el generador sobre un cliente y lee sus tablas. Las tablas que no
    /// se puedan leer quedan en [`warnings`](Self::warnings).
    pub fn new(client: Client) -> Result<Self> {
        let tables = Tables::load(&client);
        Ok(Self {
            client,
            tables,
            parts: Mutex::new(PartCache {
                map: HashMap::new(),
                tick: 0,
                capacity: DEFAULT_PART_CACHE,
            }),
        })
    }

    /// Cambia cuántas partes leídas se guardan en memoria (0 = ninguna).
    pub fn with_part_cache(self, capacity: usize) -> Self {
        if let Ok(mut c) = self.parts.lock() {
            c.capacity = capacity;
            c.map.clear();
        }
        self
    }

    /// Partes guardadas ahora en la caché.
    pub fn cached_parts(&self) -> usize {
        self.parts.lock().map(|c| c.map.len()).unwrap_or(0)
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

    /// Cantidad de IDs con nombre de sprite en las tablas de monstruos.
    pub fn monster_count(&self) -> usize {
        self.tables.monster_count()
    }

    /// Nombre del sprite de un monstruo por su ID (`JobNameTable`).
    pub fn monster_name(&self, id: u32) -> Option<&str> {
        self.tables.monster(id)
    }

    /// Una parte, desde la caché o leída del cliente.
    fn part(&self, base: &str, palette: Option<String>) -> Result<Arc<Part>> {
        self.part_from(base, &format!("{base}.spr"), palette)
    }

    /// Una parte con el `.act` de `base` y el sprite `spr`.
    fn part_from(&self, base: &str, spr: &str, palette: Option<String>) -> Result<Arc<Part>> {
        let key = format!("{base}|{spr}|{}", palette.as_deref().unwrap_or(""));
        if let Ok(mut c) = self.parts.lock() {
            c.tick += 1;
            let tick = c.tick;
            if let Some((part, used)) = c.map.get_mut(&key) {
                *used = tick;
                return Ok(Arc::clone(part));
            }
        }
        let part = Arc::new(self.read_part(base, spr, palette)?);
        if let Ok(mut c) = self.parts.lock() {
            if c.capacity > 0 {
                if c.map.len() >= c.capacity {
                    let oldest = c
                        .map
                        .iter()
                        .min_by_key(|(_, (_, used))| *used)
                        .map(|(k, _)| k.clone());
                    if let Some(k) = oldest {
                        c.map.remove(&k);
                    }
                }
                let tick = c.tick;
                c.map.insert(key, (Arc::clone(&part), tick));
            }
        }
        Ok(part)
    }

    fn read_part(&self, base: &str, spr: &str, palette: Option<String>) -> Result<Part> {
        let sprite = Sprite::parse(&self.client.read(spr)?)?;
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
    fn optional_part(&self, base: Option<String>) -> Result<Option<Arc<Part>>> {
        let Some(base) = base else {
            return Ok(None);
        };
        match self.part(&base, None) {
            Ok(part) => Ok(Some(part)),
            Err(Error::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// La capa de una clase. Las capas nuevas de Gravity traen un solo
    /// `.spr` común en la carpeta de la capa (`<capa>_doram.spr` para los
    /// Doram) y un `.act` por clase: si falta el `.spr` de la clase, se usa
    /// el común.
    fn robe_part(
        &self,
        name: &str,
        job: &str,
        s: &str,
        race: jobs::Race,
    ) -> Result<Option<Arc<Part>>> {
        let base = format!("data\\sprite\\로브\\{name}\\{s}\\{job}_{s}");
        let own = format!("{base}.spr");
        let spr = if self.client.exists(&own) {
            own
        } else {
            let suffix = if race == jobs::Race::Doram {
                "_doram"
            } else {
                ""
            };
            format!("data\\sprite\\로브\\{name}\\{name}{suffix}.spr")
        };
        match self.part_from(&base, &spr, None) {
            Ok(part) => Ok(Some(part)),
            Err(Error::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Dibuja el personaje recortado a su contenido, con un píxel de margen.
    pub fn render(&self, a: &Appearance) -> Result<Image> {
        self.render_on(a, Canvas::Crop)
    }

    /// Dibuja un fotograma del personaje en el lienzo indicado.
    pub fn render_on(&self, a: &Appearance, canvas: Canvas) -> Result<Image> {
        canvas.check()?;
        let loaded = self.load(a)?;
        let layers = self.layers(&loaded, a, a.still_frame(), 0)?;
        Ok(draw_all(&[layers], canvas).remove(0))
    }

    /// Dibuja todos los fotogramas de la acción, con sus demoras (las del
    /// ACT del cuerpo) y un lienzo común. En las poses quietas el cuerpo no se
    /// mueve: la animación es la de los accesorios animados (la del más largo,
    /// con su demora) o, si no hay ninguno, un solo fotograma.
    pub fn animate(&self, a: &Appearance, canvas: Canvas) -> Result<Animation> {
        canvas.check()?;
        let loaded = self.load(a)?;
        if action::is_still(a.action) {
            let mut count = 1;
            let mut delay = 0.0;
            for part in std::iter::once(&loaded.head).chain(loaded.gears.iter()) {
                if let Some(act) = act_action(&part.act, loaded.action) {
                    let per = still_group(act.motions.len());
                    if per > count {
                        count = per;
                        delay = act.delay_ms;
                    }
                }
            }
            let count = count.clamp(1, MAX_FRAMES) as u32;
            let sets = (0..count)
                .map(|tick| self.layers(&loaded, a, a.still_frame(), tick))
                .collect::<Result<Vec<_>>>()?;
            let images = draw_all(&sets, canvas);
            let delay = if count > 1 { delay_ms(delay) } else { 0 };
            return Ok(Animation {
                delays_ms: vec![delay; images.len()],
                frames: images,
            });
        }
        let (frames, delay): (Vec<u32>, f32) = {
            let act = &loaded.body.act;
            let body = act
                .actions
                .get(loaded.action)
                .or_else(|| act.actions.get(loaded.action % 8))
                .ok_or_else(|| Error::NotFound(format!("acción {}", loaded.action)))?;
            let count = body.motions.len().clamp(1, MAX_FRAMES) as u32;
            ((0..count).collect(), body.delay_ms)
        };
        let sets = frames
            .iter()
            .map(|&f| self.layers(&loaded, a, f, f))
            .collect::<Result<Vec<_>>>()?;
        let images = draw_all(&sets, canvas);
        let delay = delay_ms(delay);
        Ok(Animation {
            delays_ms: vec![delay; images.len()],
            frames: images,
        })
    }

    /// Dibuja un monstruo de pie (su animación de espera) mirando hacia
    /// `direction` (0-7, 0 = de frente). Igual que
    /// [`Chargen::animate_monster_as`] con [`MobMotion::Idle`].
    pub fn animate_monster(&self, id: u32, direction: u8, canvas: Canvas) -> Result<Animation> {
        self.animate_monster_as(id, direction, MobMotion::Idle, None, canvas)
    }

    /// Dibuja un monstruo animado mirando hacia `direction` (0-7, 0 = de
    /// frente). El sprite sale de las tablas del cliente (`npcidentity.lub` +
    /// `jobname.lub`) y se busca en `data\sprite\몬스터\` y, si no está, en
    /// `data\sprite\npc\`. Sin sombra: el cliente la dibuja aparte.
    ///
    /// En el ACT de un monstruo, las acciones 0-7 son la espera y 8-15
    /// caminar. Al caminar, `walk_speed` (la velocidad de rAthena, 150 =
    /// normal) ajusta la demora de cada fotograma como lo hace el cliente:
    /// demora × velocidad / 150. Sin ella se usa la demora del ACT.
    pub fn animate_monster_as(
        &self,
        id: u32,
        direction: u8,
        motion: MobMotion,
        walk_speed: Option<u32>,
        canvas: Canvas,
    ) -> Result<Animation> {
        canvas.check()?;
        let name = self
            .monster_name(id)
            .ok_or_else(|| Error::NotFound(format!("monstruo {id} (sin sprite en jobname.lub)")))?
            .to_ascii_lowercase();
        if name.ends_with(".gr2") {
            return Err(Error::Model3d(format!("monstruo {id} ({name})")));
        }
        let mut found = None;
        for dir in MONSTER_FOLDERS {
            found = self.optional_part(Some(format!("data\\sprite\\{dir}\\{name}")))?;
            if found.is_some() {
                break;
            }
        }
        let part =
            found.ok_or_else(|| Error::NotFound(format!("sprite del monstruo {id} ({name})")))?;
        let actions = &part.act.actions;
        if actions.is_empty() {
            return Err(Error::NotFound(format!(
                "acciones del monstruo {id} ({name})"
            )));
        }
        let dir = usize::from(direction % 8);
        let idle = if dir < actions.len() { dir } else { 0 };
        let walk = (8 + dir < actions.len()).then_some(8 + dir);
        let walking = match motion {
            MobMotion::Idle => None,
            MobMotion::Walk => walk,
            MobMotion::Auto => walk.filter(|_| actions[idle].motions.len() <= 1),
        };
        let action = walking.unwrap_or(idle);
        let chosen = &actions[action];
        let count = chosen.motions.len().clamp(1, MAX_FRAMES) as u32;
        let mut delay = chosen.delay_ms;
        if let (Some(_), Some(speed)) = (walking, walk_speed) {
            delay *= speed as f32 / 150.0;
        }
        let delay = delay_ms(delay);
        let sets = (0..count)
            .map(|f| {
                let (m, _) = pick_motion(&part.act, action, f)?;
                let mut out = Vec::new();
                place(&mut out, &part, m, (0, 0));
                Ok(out)
            })
            .collect::<Result<Vec<_>>>()?;
        let images = draw_all(&sets, canvas);
        Ok(Animation {
            delays_ms: vec![delay; images.len()],
            frames: images,
        })
    }

    /// Lee del cliente todas las partes del personaje.
    fn load(&self, a: &Appearance) -> Result<Loaded> {
        let job = jobs::sprite_name(a.job)
            .ok_or_else(|| Error::NotFound(format!("clase {} sin sprite conocido", a.job)))?;
        let s = a.sex.folder();
        let direction = a.direction % 8;
        let race = jobs::race(a.job);
        let r = race.folder();

        let body_palette =
            (a.clothes_color > 0).then(|| race.body_palette(job, s, a.clothes_color));
        let body = self.part(
            &format!("data\\sprite\\{r}\\몸통\\{s}\\{job}_{s}"),
            body_palette,
        )?;
        let head = self.part(
            &format!("data\\sprite\\{r}\\머리통\\{s}\\{}_{s}", a.hair_style),
            Some(race.hair_palette(a.hair_style, s, a.hair_color)),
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
            (a.weapon > 0 && !a.head_only)
                .then(|| Some((jobs::weapon_folder(a.job)?, self.tables.weapon(a.weapon)?)))
                .flatten()
                .map(|(dir, suffix)| format!("data\\sprite\\{r}\\{dir}\\{dir}_{s}{suffix}")),
        )?;
        // El escudo: en la carpeta de la clase y, si no está, en la de su
        // clase base (ver `jobs::shield_folders`).
        let mut shield = None;
        if a.shield > 0 && !a.head_only {
            for dir in jobs::shield_folders(a.job) {
                shield = self.optional_part(Some(format!(
                    "data\\sprite\\방패\\{dir}\\{dir}_{s}{}",
                    shield_suffix(a.shield)
                )))?;
                if shield.is_some() {
                    break;
                }
            }
        }
        let robe = match (a.robe > 0 && !a.head_only)
            .then(|| self.tables.robe(a.robe))
            .flatten()
        {
            Some(name) => self.robe_part(name, job, s, race)?,
            None => None,
        };
        let shadow = self.optional_part(
            (a.shadow && !a.head_only).then(|| "data\\sprite\\shadow".to_string()),
        )?;

        let imf_path = format!("data\\imf\\{job}_{s}.imf");
        let imf = if self.client.exists(&imf_path) {
            Some(Imf::parse(&self.client.read(&imf_path)?)?)
        } else {
            None
        };

        Ok(Loaded {
            body,
            head,
            gears,
            weapon,
            shield,
            robe,
            shadow,
            imf,
            action: (a.action * 8 + u32::from(direction)) as usize,
            direction,
        })
    }

    /// Las capas de un fotograma, en orden de dibujo. `tick` es el paso de la
    /// animación de los accesorios en las poses quietas (ahí `frame` es la
    /// dirección de la cabeza); en las demás poses no se usa.
    fn layers(&self, l: &Loaded, a: &Appearance, frame: u32, tick: u32) -> Result<Vec<Placed>> {
        let action = l.action;
        let still = action::is_still(a.action);
        // Fotograma de la cabeza o de un accesorio: en las poses quietas, el
        // del grupo de la dirección de la cabeza, que avanza con `tick`.
        let head_frame = |part: &Part| -> u32 {
            if !still {
                return frame;
            }
            let n = act_action(&part.act, action).map_or(0, |x| x.motions.len());
            let per = still_group(n) as u32;
            if per <= 1 {
                return frame;
            }
            let dir = frame.min(n as u32 - 1);
            (tick % per + per * dir) % n as u32
        };
        let (body_motion, body_frame) = pick_motion(&l.body.act, action, frame)?;
        let body_anchor = body_motion.anchors.first().copied();

        // ¿Cabeza detrás del cuerpo? El IMF da una prioridad por capa (0 =
        // cuerpo, 1 = cabeza): la de mayor prioridad se dibuja primero.
        let head_behind = l.imf.as_ref().is_some_and(|imf| {
            match (
                imf.entry(0, action, body_frame),
                imf.entry(1, action, body_frame),
            ) {
                (Some(b), Some(h)) => h.priority > b.priority,
                _ => false,
            }
        });
        let shield_behind = (2..=5).contains(&l.direction);
        let robe_on_top =
            self.tables
                .robe_on_top(a.robe, a.sex == Sex::Female, a.job, action, body_frame);
        // Las de `RobeTopLayer`, cuando van delante, quedan sobre la cabeza y el pelo.
        let robe_over_head = robe_on_top && self.tables.robe_over_head(a.robe);

        let mut placed = Vec::new();
        let put = |out: &mut Vec<Placed>, part: &Part, action: usize, frame: u32| {
            // Un accesorio o una capa puede traer acciones sin fotogramas (los
            // que solo sostienen un efecto): en esa acción no se dibuja.
            if without_motions(&part.act, action) {
                return Ok(());
            }
            let (motion, _) = pick_motion(&part.act, action, frame)?;
            let offset = anchor_offset(body_anchor, motion.anchors.first().copied());
            place(out, part, motion, offset);
            Ok::<(), Error>(())
        };
        let heads = std::iter::once(&l.head).chain(l.gears.iter());

        // Solo la cabeza: en su lugar sobre el cuerpo (que no se dibuja).
        if a.head_only {
            for p in heads {
                put(&mut placed, p, action, head_frame(p))?;
            }
            return Ok(placed);
        }

        if let Some(p) = &l.shadow {
            put(&mut placed, p, 0, 0)?;
        }
        if let Some(p) = l.robe.as_ref().filter(|_| !robe_on_top) {
            put(&mut placed, p, action, frame)?;
        }
        if let Some(p) = l.shield.as_ref().filter(|_| shield_behind) {
            put(&mut placed, p, action, frame)?;
        }
        if head_behind {
            for p in heads.clone() {
                put(&mut placed, p, action, head_frame(p))?;
            }
        }
        place(&mut placed, &l.body, body_motion, (0, 0));
        if let Some(p) = l.robe.as_ref().filter(|_| robe_on_top && !robe_over_head) {
            put(&mut placed, p, action, frame)?;
        }
        if !head_behind {
            for p in heads {
                put(&mut placed, p, action, head_frame(p))?;
            }
        }
        if let Some(p) = l.robe.as_ref().filter(|_| robe_over_head) {
            put(&mut placed, p, action, frame)?;
        }
        if let Some(p) = &l.weapon {
            put(&mut placed, p, action, frame)?;
        }
        if let Some(p) = l.shield.as_ref().filter(|_| !shield_behind) {
            put(&mut placed, p, action, frame)?;
        }
        Ok(placed)
    }
}

/// Carpetas donde se busca el sprite de un monstruo, por prioridad.
const MONSTER_FOLDERS: [&str; 2] = ["몬스터", "npc"];

/// Demora de un fotograma en milisegundos, a partir de la del ACT.
fn delay_ms(delay: f32) -> u32 {
    if delay.is_finite() {
        delay.round().clamp(10.0, 10_000.0) as u32
    } else {
        100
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

/// La acción del ACT (o la de estar parado en la misma dirección, si no la trae).
fn act_action(act: &Act, action: usize) -> Option<&rochargen_formats::act::Action> {
    act.actions
        .get(action)
        .or_else(|| act.actions.get(action % 8))
}

/// Fotogramas por dirección de la cabeza en una pose quieta: el cliente
/// reparte la acción en tres grupos (al frente y a cada lado).
fn still_group(motions: usize) -> usize {
    (motions / 3).max(1)
}

/// ¿La acción (o la de estar parado que la reemplaza) existe sin fotogramas?
fn without_motions(act: &Act, action: usize) -> bool {
    act.actions
        .get(action)
        .or_else(|| act.actions.get(action % 8))
        .is_some_and(|a| a.motions.is_empty())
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

/// Dibuja varios fotogramas en un lienzo común. Con [`Canvas::Crop`] el
/// lienzo se ajusta a los píxeles visibles de todos los fotogramas (con un
/// píxel de margen): los sprites del cliente traen márgenes transparentes y,
/// sin esto, la figura quedaría chica dentro de una caja vacía.
fn draw_all(sets: &[Vec<Placed>], canvas: Canvas) -> Vec<Image> {
    let (ox, oy, width, height) = match canvas {
        Canvas::Fixed {
            width,
            height,
            feet_x,
            feet_y,
        } => (-(feet_x as f32), -(feet_y as f32), width, height),
        Canvas::Crop => {
            let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for p in sets.iter().flatten() {
                let (x0, y0, x1, y1) = bounds(p);
                b = (b.0.min(x0), b.1.min(y0), b.2.max(x1), b.3.max(y1));
            }
            if b.0 > b.2 {
                (0.0, 0.0, 1, 1)
            } else {
                let (ox, oy) = (b.0.floor() - 1.0, b.1.floor() - 1.0);
                (
                    ox,
                    oy,
                    (b.2.ceil() - ox + 1.0) as u32,
                    (b.3.ceil() - oy + 1.0) as u32,
                )
            }
        }
    };
    let images: Vec<Image> = sets
        .iter()
        .map(|layers| draw(layers, ox, oy, width, height))
        .collect();
    match canvas {
        Canvas::Crop => trim(images),
        Canvas::Fixed { .. } => images,
    }
}

/// Recorta todas las imágenes (del mismo tamaño) al rectángulo de píxeles
/// visibles de todas ellas, con un píxel de margen.
fn trim(images: Vec<Image>) -> Vec<Image> {
    let Some(first) = images.first() else {
        return images;
    };
    let (w, h) = (first.width, first.height);
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for img in &images {
        for y in 0..h {
            for x in 0..w {
                if img.pixels[((y * w + x) * 4 + 3) as usize] > 0 {
                    b = Some(match b {
                        None => (x, y, x, y),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    });
                }
            }
        }
    }
    let Some((x0, y0, x1, y1)) = b else {
        return images; // nada visible: se deja como está
    };
    let (x0, y0) = (x0.saturating_sub(1), y0.saturating_sub(1));
    let (x1, y1) = ((x1 + 1).min(w - 1), (y1 + 1).min(h - 1));
    if (x0, y0, x1, y1) == (0, 0, w - 1, h - 1) {
        return images;
    }
    let (nw, nh) = (x1 - x0 + 1, y1 - y0 + 1);
    images
        .into_iter()
        .map(|img| {
            let mut pixels = Vec::with_capacity((nw * nh * 4) as usize);
            for y in y0..=y1 {
                let start = ((y * w + x0) * 4) as usize;
                pixels.extend_from_slice(&img.pixels[start..start + (nw * 4) as usize]);
            }
            Image {
                width: nw,
                height: nh,
                pixels,
            }
        })
        .collect()
}

/// Dibuja las capas en un lienzo de `width`×`height` cuyo píxel (0, 0)
/// corresponde al punto (`ox`, `oy`) del personaje. Lo que cae fuera se corta.
fn draw(layers: &[Placed], ox: f32, oy: f32, width: u32, height: u32) -> Image {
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
            ((x1 - ox).ceil().max(0.0) as u32).min(width),
            ((y1 - oy).ceil().max(0.0) as u32).min(height),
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

    /// ACT 2.3 con `n` acciones de `m` fotogramas; en el fotograma `k` la
    /// capa va en (`k × paso`, 0). Demora: 100 ms.
    fn act_m(anchor: (i32, i32), n: u16, m: u32, paso: i32) -> Vec<u8> {
        let mut d = b"AC".to_vec();
        d.extend_from_slice(&[3, 2]);
        d.extend_from_slice(&n.to_le_bytes());
        d.extend_from_slice(&[0u8; 10]);
        for _ in 0..n {
            d.extend_from_slice(&m.to_le_bytes());
            for k in 0..m as i32 {
                d.extend_from_slice(&[0u8; 32]);
                d.extend_from_slice(&1u32.to_le_bytes());
                for v in [k * paso, 0, 0, 0] {
                    d.extend_from_slice(&v.to_le_bytes());
                }
                d.extend_from_slice(&[255, 255, 255, 255]);
                d.extend_from_slice(&1.0f32.to_le_bytes());
                for v in [0i32, 0, -1, 1, 0, anchor.0, anchor.1, 0] {
                    d.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        d.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..n {
            d.extend_from_slice(&4.0f32.to_le_bytes());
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
    fn una_trascendida_sin_el_escudo_usa_el_de_su_clase_base() {
        let mut files = base((0, 0));
        parte(
            &mut files,
            "data\\sprite\\인간족\\몸통\\남\\로드나이트_남",
            ROJO,
        );
        // Como en los clientes recientes: la carpeta de Lord Knight solo tiene
        // un escudo de ítem; el Guard está en la de Knight.
        parte(
            &mut files,
            "data\\sprite\\방패\\로드나이트\\로드나이트_남_2189_방패",
            VERDE,
        );
        parte(
            &mut files,
            "data\\sprite\\방패\\기사\\기사_남_가드",
            AMARILLO,
        );
        let g = generador(files);
        let lk = |shield| {
            g.render(&Appearance {
                job: 4008,
                shield,
                ..Appearance::default()
            })
            .unwrap()
        };
        let guard = lk(1);
        assert!(tiene(&guard, AMARILLO) && !tiene(&guard, VERDE));
        let propio = lk(2189);
        assert!(tiene(&propio, VERDE) && !tiene(&propio, AMARILLO));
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
                    action: action::STAND,
                    direction: direccion,
                    ..Appearance::default()
                })
                .unwrap();
            assert_eq!(tiene(&img, MAGENTA), delante, "dirección {direccion}");
            assert_eq!(tiene(&img, ROJO), !delante, "dirección {direccion}");
        }
    }

    #[test]
    fn la_capa_de_robe_top_layer_va_sobre_la_cabeza() {
        // Cabeza con el mismo anclaje que el cuerpo: tapa la capa.
        let render = |top_layer: &str, direccion: u8| {
            let mut files = base((0, -10));
            files.push((
                format!("{DATAINFO}spriterobeid.lub"),
                lua("SPRITE_ROBE_IDs = { ROBE_WINGS = 1 }\n"),
            ));
            files.push((
                format!("{DATAINFO}spriterobename.lub"),
                lua(&format!(
                    "RobeNameTable = {{ [SPRITE_ROBE_IDs.ROBE_WINGS] = \"천사날개\" }}\n\
                     RobeTopLayer = {{ {top_layer} }}\n"
                )),
            ));
            // Detrás del cuerpo solo en la acción 0, fotograma 0 (dirección 0).
            files.push((
                format!("{SPREDITINFO}_new_biglayerdir_male.lub"),
                lua("_New_BigLayerDir_M = { [0] = { [0] = { 0 } } }\n"),
            ));
            parte(
                &mut files,
                "data\\sprite\\로브\\천사날개\\남\\초보자_남",
                MAGENTA,
            );
            generador(files)
                .render(&Appearance {
                    robe: 1,
                    action: action::STAND,
                    direction: direccion,
                    ..Appearance::default()
                })
                .unwrap()
        };
        // Sin RobeTopLayer, la cabeza tapa la capa; con ella, la capa queda encima.
        let normal = render("", 1);
        assert!(tiene(&normal, AZUL) && !tiene(&normal, MAGENTA));
        let encima = render("SPRITE_ROBE_IDs.ROBE_WINGS", 1);
        assert!(tiene(&encima, MAGENTA) && !tiene(&encima, AZUL));
        // Cuando la capa va detrás del cuerpo, sigue detrás aunque esté en la lista.
        let detras = render("SPRITE_ROBE_IDs.ROBE_WINGS", 0);
        assert!(!tiene(&detras, MAGENTA));
    }

    /// Tablas de capas con la capa 1 = `carpeta`.
    fn tablas_capa(files: &mut Vec<(String, Vec<u8>)>, carpeta: &str) {
        files.push((
            format!("{DATAINFO}spriterobeid.lub"),
            lua("SPRITE_ROBE_IDs = { ROBE_WINGS = 1 }\n"),
        ));
        files.push((
            format!("{DATAINFO}spriterobename.lub"),
            lua(&format!(
                "RobeNameTable = {{ [SPRITE_ROBE_IDs.ROBE_WINGS] = \"{carpeta}\" }}\n"
            )),
        ));
    }

    #[test]
    fn la_capa_sin_spr_de_la_clase_usa_el_comun() {
        let mut files = base((0, 0));
        tablas_capa(&mut files, "c_ice_wing");
        files.push((
            "data\\sprite\\로브\\c_ice_wing\\c_ice_wing.spr".into(),
            spr(MAGENTA),
        ));
        files.push((
            "data\\sprite\\로브\\c_ice_wing\\남\\초보자_남.act".into(),
            act_n((0, -10), 8),
        ));
        let img = generador(files)
            .render(&Appearance {
                robe: 1,
                action: action::STAND,
                direction: 1,
                ..Appearance::default()
            })
            .unwrap();
        assert!(tiene(&img, MAGENTA));
    }

    #[test]
    fn la_parte_sin_fotogramas_no_impide_dibujar() {
        let mut files = base((0, 0));
        tablas_capa(&mut files, "vacia");
        files.push((
            "data\\sprite\\로브\\vacia\\남\\초보자_남.spr".into(),
            spr(MAGENTA),
        ));
        files.push((
            "data\\sprite\\로브\\vacia\\남\\초보자_남.act".into(),
            act_v(8, |_| 0),
        ));
        let img = generador(files)
            .render(&Appearance {
                robe: 1,
                action: action::STAND,
                ..Appearance::default()
            })
            .unwrap();
        assert!(tiene(&img, ROJO) && !tiene(&img, MAGENTA));
    }

    #[test]
    fn el_imf_manda_la_cabeza_detras_del_cuerpo() {
        for (cabeza, detras) in [(0, false), (1, true)] {
            // Cabeza con el mismo anclaje del cuerpo: se tapan entre sí.
            let mut files = base((0, -10));
            files.push(("data\\imf\\초보자_남.imf".into(), imf(1 - cabeza, cabeza)));
            let img = generador(files)
                .render(&Appearance {
                    action: action::STAND,
                    ..Appearance::default()
                })
                .unwrap();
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
    fn una_tabla_compilada_danada_da_un_aviso_y_no_impide_dibujar() {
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
            .any(|w| w.starts_with("weapontable.lub") && w.contains("LUAC")));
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

    /// Cuerpo que se mueve 3 píxeles a la derecha en cada uno de sus 4
    /// fotogramas, en las 40 acciones (5 poses × 8 direcciones).
    fn base_animada() -> Vec<(String, Vec<u8>)> {
        let mut files = base((0, 0));
        files[1].1 = act_m((0, -10), 40, 4, 3);
        files[3].1 = act_m((0, 0), 40, 4, 3);
        files
    }

    #[test]
    fn la_animacion_tiene_todos_los_fotogramas_en_un_lienzo_comun() {
        let g = generador(base_animada());
        let anim = g.animate(&Appearance::default(), Canvas::Crop).unwrap();
        assert_eq!(anim.frames.len(), 4);
        assert_eq!(anim.delays_ms, vec![100; 4]);
        let (w, h) = (anim.frames[0].width, anim.frames[0].height);
        assert!(anim.frames.iter().all(|f| (f.width, f.height) == (w, h)));
        // 2 px de cuerpo + 9 px de recorrido + 2 de margen.
        assert_eq!(w, 13);
        // El cuerpo avanza: la primera columna roja cambia de fotograma a fotograma.
        let columna = |img: &Image| {
            (0..img.width).find(|&x| {
                (0..img.height).any(|y| {
                    let i = ((y * img.width + x) * 4) as usize;
                    img.pixels[i..i + 3] == ROJO && img.pixels[i + 3] == 255
                })
            })
        };
        let cols: Vec<_> = anim.frames.iter().map(|f| columna(f).unwrap()).collect();
        assert_eq!(cols, vec![1, 4, 7, 10]);
    }

    #[test]
    fn las_poses_quietas_no_se_animan_y_usan_la_direccion_de_la_cabeza() {
        let g = generador(base_animada());
        let quieto = Appearance {
            action: action::STAND,
            head_direction: 2,
            ..Appearance::default()
        };
        let anim = g.animate(&quieto, Canvas::Crop).unwrap();
        assert_eq!(anim.frames.len(), 1);
        // La dirección de la cabeza elige el fotograma 2, igual que frame = 2.
        let esperado = g
            .render(&Appearance {
                action: action::WALK,
                frame: 2,
                ..Appearance::default()
            })
            .unwrap();
        assert_eq!(anim.frames[0], esperado);
        // En las poses quietas, `frame` no cuenta.
        let otro = g
            .render(&Appearance {
                frame: 1,
                ..quieto.clone()
            })
            .unwrap();
        assert_eq!(otro, esperado);
    }

    #[test]
    fn el_lienzo_fijo_deja_los_pies_en_su_lugar_y_corta_lo_que_sobra() {
        let g = generador(base((0, 0)));
        let lienzo = Canvas::Fixed {
            width: 10,
            height: 20,
            feet_x: 5,
            feet_y: 15,
        };
        let img = g.render_on(&Appearance::default(), lienzo).unwrap();
        assert_eq!((img.width, img.height), (10, 20));
        // El cuerpo (2×2, centrado en el origen) ocupa los píxeles 4-5.
        let px = |x: u32, y: u32| {
            let i = ((y * img.width + x) * 4) as usize;
            img.pixels[i..i + 4].to_vec()
        };
        assert_eq!(px(4, 14), vec![255, 0, 0, 255]);
        assert_eq!(px(5, 15), vec![255, 0, 0, 255]);
        assert_eq!(px(6, 16)[3], 0);

        // Con los pies fuera del lienzo no se dibuja nada, y no falla.
        let fuera = Canvas::Fixed {
            width: 10,
            height: 10,
            feet_x: -500,
            feet_y: 900,
        };
        let img = g.render_on(&Appearance::default(), fuera).unwrap();
        assert!(img.pixels.chunks_exact(4).all(|p| p[3] == 0));

        for malo in [Canvas::fixed(0, 10), Canvas::fixed(10, 4096)] {
            assert!(g.render_on(&Appearance::default(), malo).is_err());
        }
        assert_eq!(
            Canvas::podium(),
            Canvas::Fixed {
                width: PODIUM_WIDTH,
                height: PODIUM_HEIGHT,
                feet_x: (PODIUM_WIDTH / 2) as i32,
                feet_y: (PODIUM_HEIGHT - PODIUM_HEIGHT / 8) as i32,
            }
        );
    }

    #[test]
    fn lee_el_lienzo_con_y_sin_la_posicion_de_los_pies() {
        assert_eq!(
            Canvas::parse_fixed("120x160"),
            Some(Canvas::fixed(120, 160))
        );
        assert_eq!(
            Canvas::parse_fixed(" 290X205@145, 155 "),
            Some(Canvas::Fixed {
                width: 290,
                height: 205,
                feet_x: 145,
                feet_y: 155,
            })
        );
        // Los pies pueden ir en el borde, pero no fuera.
        assert!(Canvas::parse_fixed("10x20@10,20").is_some());
        for malo in [
            "10x20@11,5",
            "10x20@5,21",
            "10x20@-1,5",
            "10x20@",
            "10x20@5",
            "10x20@5,",
            "x20",
            "10x",
            "10",
            "",
            "10x20@5,5@1,1",
            "10x20@a,b",
        ] {
            assert_eq!(Canvas::parse_fixed(malo), None, "{malo}");
        }

        // Los pies quedan donde se pidió: el cuerpo (2×2 centrado en el
        // origen) ocupa los píxeles 6-7 × 2-3 con los pies en (7, 3).
        let g = generador(base((0, 0)));
        let lienzo = Canvas::parse_fixed("12x8@7,3").unwrap();
        let img = g.render_on(&Appearance::default(), lienzo).unwrap();
        assert_eq!((img.width, img.height), (12, 8));
        let alfa = |x: u32, y: u32| img.pixels[((y * img.width + x) * 4 + 3) as usize];
        assert_eq!((alfa(6, 2), alfa(7, 3)), (255, 255));
        assert_eq!(alfa(8, 4), 0);
    }

    #[test]
    fn la_cache_de_partes_reutiliza_y_respeta_su_limite() {
        let g = generador(base((0, 0)));
        let a = Appearance::default();
        let primero = g.render(&a).unwrap();
        assert_eq!(g.cached_parts(), 2, "cuerpo y cabeza");
        assert_eq!(g.render(&a).unwrap(), primero, "igual desde la caché");

        let g = generador(base((0, 0))).with_part_cache(1);
        g.render(&a).unwrap();
        assert_eq!(g.cached_parts(), 1);
        let g = generador(base((0, 0))).with_part_cache(0);
        assert_eq!(g.render(&a).unwrap(), primero);
        assert_eq!(g.cached_parts(), 0);
    }

    #[test]
    fn el_generador_se_comparte_entre_hilos() {
        fn es_sync<T: Send + Sync>() {}
        es_sync::<Chargen>();
        let g = std::sync::Arc::new(generador(base((0, 0))));
        let hilos: Vec<_> = (0..4)
            .map(|_| {
                let g = std::sync::Arc::clone(&g);
                std::thread::spawn(move || g.render(&Appearance::default()).unwrap())
            })
            .collect();
        let imgs: Vec<_> = hilos.into_iter().map(|h| h.join().unwrap()).collect();
        assert!(imgs.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn solo_la_cabeza_sin_cuerpo_ni_equipo() {
        let mut files = base((0, 0));
        parte(
            &mut files,
            "data\\sprite\\방패\\초보자\\초보자_남_가드",
            AMARILLO,
        );
        files.push(("data\\sprite\\shadow.spr".into(), spr_de(GRIS, 4, 4)));
        files.push(("data\\sprite\\shadow.act".into(), act((0, -10))));
        let g = generador(files);
        let a = Appearance {
            shield: 1,
            head_only: true,
            action: action::STAND,
            ..Appearance::default()
        };
        let img = g.render(&a).unwrap();
        assert!(tiene(&img, AZUL));
        assert!(!tiene(&img, ROJO) && !tiene(&img, AMARILLO) && !tiene(&img, GRIS));
        assert_eq!(
            (img.width, img.height),
            (4, 4),
            "recortada a la cabeza (2×2 + margen)"
        );
    }

    #[test]
    fn el_recorte_quita_los_margenes_transparentes_del_sprite() {
        // Cuerpo de 6×6 con solo el centro de 2×2 visible (índice 0 = transparente).
        let mut cuerpo = b"SP".to_vec();
        cuerpo.extend_from_slice(&[1, 1]);
        cuerpo.extend_from_slice(&1u16.to_le_bytes());
        cuerpo.extend_from_slice(&6u16.to_le_bytes());
        cuerpo.extend_from_slice(&6u16.to_le_bytes());
        for y in 0..6 {
            for x in 0..6 {
                cuerpo.push(u8::from((2..4).contains(&x) && (2..4).contains(&y)));
            }
        }
        let mut pal = vec![0u8; 1024];
        pal[4..7].copy_from_slice(&ROJO);
        cuerpo.extend_from_slice(&pal);

        let mut files = base((0, -10)); // cabeza encima del cuerpo, sin sobresalir
        files[0].1 = cuerpo;
        let g = generador(files);
        let img = g
            .render(&Appearance {
                action: action::STAND,
                ..Appearance::default()
            })
            .unwrap();
        // 2×2 visibles + 1 píxel de margen por lado (antes: 6×6 + margen = 8×8).
        assert_eq!((img.width, img.height), (4, 4));
        assert!(tiene(&img, ROJO) || tiene(&img, AZUL));
        // Con lienzo fijo no se recorta.
        let fijo = g
            .render_on(&Appearance::default(), Canvas::fixed(20, 20))
            .unwrap();
        assert_eq!((fijo.width, fijo.height), (20, 20));
    }

    /// Tablas de monstruos: Poring (1002) y un NPC (1003) sin sprite en
    /// 몬스터, que está en la carpeta npc.
    fn tablas_monstruos(files: &mut Vec<(String, Vec<u8>)>) {
        files.push((
            format!("{DATAINFO}npcidentity.lub"),
            lua("jobtbl = { JT_PORING = 1002, JT_TABLERO = 1003, JT_FANTASMA = 1004, JT_EMPELIUM = 1288 }\n"),
        ));
        files.push((
            format!("{DATAINFO}jobname.lub"),
            lua(concat!(
                "JobNameTable = {\n",
                "  [jobtbl.JT_PORING] = \"PORING\",\n",
                "  [jobtbl.JT_TABLERO] = \"Tablero\",\n",
                "  [jobtbl.JT_FANTASMA] = \"fantasma\",\n",
                "  [jobtbl.JT_EMPELIUM] = \"empelium90_0.gr2\",\n",
                "}\n"
            )),
        ));
    }

    #[test]
    fn el_monstruo_sale_de_las_tablas_y_se_anima_de_pie() {
        let mut files = Vec::new();
        tablas_monstruos(&mut files);
        files.push(("data\\sprite\\몬스터\\poring.spr".into(), spr(ROJO)));
        files.push((
            "data\\sprite\\몬스터\\poring.act".into(),
            act_m((0, 0), 40, 3, 2),
        ));
        let g = generador(files);
        assert_eq!(g.monster_count(), 4);
        assert_eq!(g.monster_name(1002), Some("PORING"));
        for direccion in [0, 5, 13] {
            let anim = g.animate_monster(1002, direccion, Canvas::Crop).unwrap();
            assert_eq!(anim.frames.len(), 3);
            assert_eq!(anim.delays_ms, vec![100; 3]);
            let (w, h) = (anim.frames[0].width, anim.frames[0].height);
            assert!(anim.frames.iter().all(|f| (f.width, f.height) == (w, h)));
            // 2 px de cuerpo + 4 px de recorrido + 2 de margen.
            assert_eq!(w, 8);
            assert!(anim.frames.iter().all(|f| tiene(f, ROJO)));
        }
    }

    /// ACT con `n` acciones y `motions(i)` fotogramas en la acción `i`
    /// (cada fotograma corre la capa 2 px, para que sean distintos).
    fn act_v(n: u16, motions: impl Fn(usize) -> u32) -> Vec<u8> {
        let mut d = b"AC".to_vec();
        d.extend_from_slice(&[3, 2]);
        d.extend_from_slice(&n.to_le_bytes());
        d.extend_from_slice(&[0u8; 10]);
        for i in 0..usize::from(n) {
            let m = motions(i);
            d.extend_from_slice(&m.to_le_bytes());
            for k in 0..m as i32 {
                d.extend_from_slice(&[0u8; 32]);
                d.extend_from_slice(&1u32.to_le_bytes());
                for v in [k * 2, 0, 0, 0] {
                    d.extend_from_slice(&v.to_le_bytes());
                }
                d.extend_from_slice(&[255, 255, 255, 255]);
                d.extend_from_slice(&1.0f32.to_le_bytes());
                for v in [0i32, 0, -1, 1, 0, 0, 0, 0] {
                    d.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        d.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..n {
            d.extend_from_slice(&4.0f32.to_le_bytes());
        }
        d
    }

    #[test]
    fn el_monstruo_camina_con_su_velocidad_o_solo_si_esta_quieto() {
        let mut files = Vec::new();
        tablas_monstruos(&mut files);
        // Espera quieta (1 fotograma) y caminar de 3.
        files.push(("data\\sprite\\몬스터\\poring.spr".into(), spr(ROJO)));
        files.push((
            "data\\sprite\\몬스터\\poring.act".into(),
            act_v(40, |i| if i < 8 { 1 } else { 3 }),
        ));
        // Espera de 3 fotogramas: «auto» la deja.
        files.push(("data\\sprite\\몬스터\\fantasma.spr".into(), spr(AZUL)));
        files.push((
            "data\\sprite\\몬스터\\fantasma.act".into(),
            act_m((0, 0), 40, 3, 2),
        ));
        let g = generador(files);
        let anim = |id, m, v| g.animate_monster_as(id, 0, m, v, Canvas::Crop).unwrap();

        let a = anim(1002, MobMotion::Idle, Some(300));
        assert_eq!(
            (a.frames.len(), a.delays_ms[0]),
            (1, 100),
            "espera: la velocidad no cuenta"
        );
        let a = anim(1002, MobMotion::Walk, None);
        assert_eq!(
            (a.frames.len(), a.delays_ms[0]),
            (3, 100),
            "caminar con la demora del ACT"
        );
        let a = anim(1002, MobMotion::Walk, Some(300));
        assert_eq!(
            a.delays_ms,
            vec![200; 3],
            "300 es el doble de lento que 150"
        );
        let a = anim(1002, MobMotion::Auto, Some(75));
        assert_eq!(
            (a.frames.len(), a.delays_ms[0]),
            (3, 50),
            "auto: espera quieta → camina"
        );
        let a = anim(1004, MobMotion::Auto, Some(300));
        assert_eq!(
            (a.frames.len(), a.delays_ms[0]),
            (3, 100),
            "auto: espera animada → espera"
        );
        assert_eq!(
            g.animate_monster(1002, 0, Canvas::Crop)
                .unwrap()
                .frames
                .len(),
            1
        );
    }

    #[test]
    fn el_monstruo_se_busca_tambien_en_la_carpeta_npc() {
        let mut files = Vec::new();
        tablas_monstruos(&mut files);
        files.push(("data\\sprite\\npc\\tablero.spr".into(), spr(AZUL)));
        files.push(("data\\sprite\\npc\\tablero.act".into(), act_n((0, 0), 8)));
        let g = generador(files);
        let anim = g.animate_monster(1003, 0, Canvas::Crop).unwrap();
        // Sin acciones de caminar (solo 8), «caminar» deja la espera.
        let camina = g
            .animate_monster_as(1003, 0, MobMotion::Walk, Some(300), Canvas::Crop)
            .unwrap();
        assert_eq!(camina, anim);
        assert_eq!(anim.frames.len(), 1);
        assert!(tiene(&anim.frames[0], AZUL));
    }

    #[test]
    fn un_monstruo_sin_tabla_o_sin_sprite_no_esta_en_el_cliente() {
        let mut files = Vec::new();
        tablas_monstruos(&mut files);
        let g = generador(files);
        // Sin nombre en jobname.lub.
        let e = g.animate_monster(1999, 0, Canvas::Crop).unwrap_err();
        assert!(
            matches!(e, Error::NotFound(ref m) if m.contains("1999")),
            "{e}"
        );
        // Con nombre, pero sin sprite.
        let e = g.animate_monster(1004, 0, Canvas::Crop).unwrap_err();
        assert!(
            matches!(e, Error::NotFound(ref m) if m.contains("fantasma")),
            "{e}"
        );
        // Un modelo 3D (.gr2) no es un sprite: error propio, no «falta».
        let e = g.animate_monster(1288, 0, Canvas::Crop).unwrap_err();
        assert!(
            matches!(e, Error::Model3d(ref m) if m.contains("empelium90_0.gr2")),
            "{e}"
        );
        // Sin las tablas: un aviso, y los personajes se dibujan igual.
        let g = generador(base((0, 0)));
        assert_eq!(g.monster_count(), 0);
        assert!(g
            .warnings()
            .iter()
            .any(|w| w.starts_with("npcidentity.lub")));
        assert!(g.render(&Appearance::default()).is_ok());
    }
    /// Accesorio de cabeza (vista 1) con `m` fotogramas en cada acción; en el
    /// fotograma `k` va en (`k × 3`, 0). Cuerpo y cabeza quietos (1 fotograma).
    fn base_con_accesorio(m: u32) -> Vec<(String, Vec<u8>)> {
        let mut files = base((0, 0));
        files.push((
            format!("{DATAINFO}accessoryid.lub"),
            lua("ACCESSORY_IDs = { ACCESSORY_PRUEBA = 1 }\n"),
        ));
        files.push((
            format!("{DATAINFO}accname.lub"),
            lua("AccNameTable = { [ACCESSORY_IDs.ACCESSORY_PRUEBA] = \"_prueba\" }\n"),
        ));
        files.push((
            "data\\sprite\\악세사리\\남\\남_prueba.spr".into(),
            spr(VERDE),
        ));
        files.push((
            "data\\sprite\\악세사리\\남\\남_prueba.act".into(),
            act_m((0, -10), 8, m, 3),
        ));
        files
    }

    #[test]
    fn en_las_poses_quietas_los_accesorios_animados_se_mueven() {
        // 12 fotogramas = 4 por dirección de la cabeza: el grupo de la
        // dirección 1 (fotogramas 4 a 7) se repite con la demora del accesorio.
        let g = generador(base_con_accesorio(12));
        let quieto = Appearance {
            action: action::STAND,
            head_direction: 1,
            head_top: 1,
            ..Appearance::default()
        };
        let lienzo = Canvas::Fixed {
            width: 80,
            height: 40,
            feet_x: 10,
            feet_y: 30,
        };
        let anim = g.animate(&quieto, lienzo).unwrap();
        assert_eq!(anim.frames.len(), 4);
        assert_eq!(anim.delays_ms, vec![100; 4]);
        let columna = |img: &Image| {
            (0..img.width).find(|&x| {
                (0..img.height).any(|y| {
                    let i = ((y * img.width + x) * 4) as usize;
                    img.pixels[i..i + 3] == VERDE && img.pixels[i + 3] == 255
                })
            })
        };
        let cols: Vec<u32> = anim.frames.iter().map(|f| columna(f).unwrap()).collect();
        // Fotogramas 4 a 7 del accesorio: 12, 15, 18 y 21 px a la derecha del
        // origen (x = 10); el sprite de 2 px va centrado, 1 px a la izquierda.
        assert_eq!(cols, vec![9 + 12, 9 + 15, 9 + 18, 9 + 21]);
    }

    #[test]
    fn en_las_poses_quietas_un_accesorio_de_tres_fotogramas_sigue_quieto() {
        let g = generador(base_con_accesorio(3));
        let quieto = Appearance {
            action: action::STAND,
            head_top: 1,
            ..Appearance::default()
        };
        let anim = g.animate(&quieto, Canvas::Crop).unwrap();
        assert_eq!(anim.frames.len(), 1);
    }
}
