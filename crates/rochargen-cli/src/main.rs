//! `rochargen`: inspeccionar el cliente de Ragnarok Online y convertir
//! sprites a PNG. Sirve para verificar los lectores con archivos reales.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rochargen_formats::act::Act;
use rochargen_formats::grf::{Grf, FLAG_DES, FLAG_MIXCRYPT};
use rochargen_formats::pal::Palette;
use rochargen_formats::spr::{Image, Sprite};
use rochargen_formats::vfs::{sanitize, Client};
use rochargen_render::output;
use rochargen_render::{Appearance, Canvas, Chargen, MobMotion, Sex};

type Res<T> = Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(
    name = "rochargen",
    version,
    about = "ROChargenRust: herramientas para el cliente de Ragnarok Online"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Resumen de un cliente: DATA.INI, sus GRF y la carpeta data/.
    Cliente { carpeta: PathBuf },
    /// Operaciones sobre un GRF.
    Grf {
        #[command(subcommand)]
        cmd: GrfCmd,
    },
    /// Sprites (.spr).
    Spr {
        #[command(subcommand)]
        cmd: SprCmd,
    },
    /// Animaciones (.act).
    Act {
        #[command(subcommand)]
        cmd: ActCmd,
    },
    /// Inicia el servicio HTTP (GET /character, /item, /mob y /health). La configuración
    /// sale del archivo TOML indicado y de las variables ROCHARGEN_*.
    Servir {
        /// Archivo de configuración (por ejemplo /srv/rochargen/rochargen.toml).
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Revisa qué clases tienen sprite de cuerpo en el cliente.
    Clases {
        /// Carpeta del cliente (con DATA.INI).
        cliente: PathBuf,
    },
    /// Dibuja un personaje completo. El formato sale de la extensión: .png,
    /// .webp o .gif (con --animar, .png da un APNG).
    Personaje {
        salida: PathBuf,
        /// Carpeta del cliente (con DATA.INI).
        #[arg(long)]
        cliente: PathBuf,
        /// ID de clase de rAthena (0 = Novice, 4008 = Lord Knight…).
        #[arg(long, default_value_t = 0)]
        clase: u32,
        /// Sexo: m o f.
        #[arg(long, default_value = "m")]
        sexo: String,
        #[arg(long, default_value_t = 1)]
        peinado: u32,
        #[arg(long, default_value_t = 0)]
        color_pelo: u32,
        #[arg(long, default_value_t = 0)]
        color_ropa: u32,
        /// ID de vista del accesorio alto.
        #[arg(long, default_value_t = 0)]
        arriba: u32,
        /// ID de vista del accesorio medio.
        #[arg(long, default_value_t = 0)]
        medio: u32,
        /// ID de vista del accesorio bajo.
        #[arg(long, default_value_t = 0)]
        abajo: u32,
        /// ID de vista del arma (columna `weapon` de rAthena).
        #[arg(long, default_value_t = 0)]
        arma: u32,
        /// ID de vista del escudo (columna `shield`).
        #[arg(long, default_value_t = 0)]
        escudo: u32,
        /// ID de vista de la capa o prenda de espalda (columna `robe`).
        #[arg(long, default_value_t = 0)]
        capa: u32,
        /// No dibujar la sombra.
        #[arg(long)]
        sin_sombra: bool,
        /// Acción: 0 parado, 1 caminando, 2 sentado, 3 recogiendo, 4 en
        /// guardia (muestra arma y escudo), 5 atacando… Por defecto, en
        /// guardia (o parado con --solo-cabeza).
        #[arg(long)]
        accion: Option<u32>,
        /// Solo la cabeza (peinado, tintes y accesorios), para avatares.
        #[arg(long)]
        solo_cabeza: bool,
        /// Dirección 0-7 (0 = de frente).
        #[arg(long, default_value_t = 0)]
        direccion: u8,
        #[arg(long, default_value_t = 0)]
        fotograma: u32,
        /// Hacia dónde mira la cabeza parado o sentado: 0 al frente, 1 y 2 a
        /// cada lado.
        #[arg(long, default_value_t = 0)]
        cabeza: u8,
        /// Lienzo fijo ANCHOxALTO (p. ej. 120x160), con los pies centrados, o
        /// ANCHOxALTO@X,Y con los pies en X,Y (p. ej. 290x205@145,155).
        /// Sin esto, la imagen se recorta al contenido.
        #[arg(long, conflicts_with = "podio")]
        lienzo: Option<String>,
        /// Lienzo del podio de rApanel (180x150, pies en 90,132).
        #[arg(long)]
        podio: bool,
        /// Todos los fotogramas de la acción (APNG en .png o GIF en .gif).
        #[arg(long)]
        animar: bool,
        /// Escala 1-8, píxel a píxel.
        #[arg(long, default_value_t = 1)]
        escala: u32,
    },
    /// Dibuja un monstruo de pie (GIF animado), por su ID de rAthena.
    Monstruo {
        /// Archivo de salida (.gif).
        salida: PathBuf,
        /// Carpeta del cliente (con DATA.INI).
        #[arg(long)]
        cliente: PathBuf,
        /// ID del monstruo (1002 = Poring).
        #[arg(long)]
        id: u32,
        /// Dirección 0-7 (0 = de frente).
        #[arg(long, default_value_t = 0)]
        direccion: u8,
        /// Escala 1-8, píxel a píxel.
        #[arg(long, default_value_t = 1)]
        escala: u32,
        /// espera (de pie), caminar o auto (camina si la espera está quieta).
        #[arg(long, default_value = "espera")]
        accion: String,
        /// Velocidad de rAthena (WalkSpeed, 150 = normal) para caminar.
        #[arg(long)]
        velocidad: Option<u32>,
    },
}

#[derive(Subcommand)]
enum GrfCmd {
    /// Versión y cantidad de archivos.
    Info { grf: PathBuf },
    /// Lista los archivos cuya ruta contiene el filtro.
    Listar {
        grf: PathBuf,
        filtro: Option<String>,
        /// Máximo de resultados.
        #[arg(long, default_value_t = 50)]
        limite: usize,
    },
    /// Extrae un archivo a una carpeta (conserva la ruta).
    Extraer {
        grf: PathBuf,
        ruta: String,
        destino: PathBuf,
    },
}

#[derive(Subcommand)]
enum SprCmd {
    /// Versión e imágenes de un sprite.
    Info {
        origen: String,
        /// Carpeta del cliente: `origen` es una ruta dentro del cliente.
        #[arg(long)]
        cliente: Option<PathBuf>,
    },
    /// Convierte una imagen del sprite a PNG.
    Png {
        origen: String,
        imagen: usize,
        salida: PathBuf,
        #[arg(long)]
        cliente: Option<PathBuf>,
        /// Paleta de tinte (.pal), dentro del cliente si se usa --cliente.
        #[arg(long)]
        pal: Option<String>,
        /// Escala entera (píxel a píxel).
        #[arg(long, default_value_t = 1)]
        escala: u32,
    },
}

#[derive(Subcommand)]
enum ActCmd {
    /// Acciones, fotogramas, demoras y anclajes de una animación.
    Info {
        origen: String,
        #[arg(long)]
        cliente: Option<PathBuf>,
    },
}

fn read_source(origen: &str, cliente: Option<&Path>) -> Res<Vec<u8>> {
    match cliente {
        Some(dir) => Ok(Client::open(dir)?.read(origen)?),
        None => Ok(fs::read(origen)?),
    }
}

fn flags(f: u8) -> &'static str {
    if f & FLAG_MIXCRYPT != 0 {
        "cifrado mezclado"
    } else if f & FLAG_DES != 0 {
        "cifrado cabecera"
    } else {
        ""
    }
}

fn save_png(path: &Path, img: &Image) -> Res<()> {
    fs::write(path, output::encode_png(img)?)?;
    Ok(())
}

/// `ANCHOxALTO` o `ANCHOxALTO@X,Y` → lienzo fijo (el lado máximo lo revisa el dibujo).
fn parse_canvas(text: &str) -> Res<Canvas> {
    Canvas::parse_fixed(text).ok_or_else(|| {
        format!(
            "lienzo «{text}» inválido: usa ANCHOxALTO (p. ej. 120x160) o ANCHOxALTO@X,Y \
             con los pies dentro del lienzo (p. ej. 290x205@145,155)"
        )
        .into()
    })
}

fn run(cli: Cli) -> Res<()> {
    match cli.cmd {
        Cmd::Cliente { carpeta } => {
            let c = Client::open(&carpeta)?;
            println!("Cliente: {}", carpeta.display());
            println!(
                "Carpeta data/ suelta: {}",
                if c.has_loose_data() { "sí" } else { "no" }
            );
            for (i, (name, grf)) in c.grfs().iter().enumerate() {
                println!(
                    "  {i}. {name}: versión 0x{:x}, {} archivos{}",
                    grf.version(),
                    grf.entries().len(),
                    if c.is_encrypted(i) {
                        " · CIFRADO con una clave propia: se omite (sube la copia descifrada)"
                    } else {
                        ""
                    }
                );
            }
        }

        Cmd::Grf {
            cmd: GrfCmd::Info { grf },
        } => {
            let g = Grf::open(&grf)?;
            let cifrados = g.entries().iter().filter(|e| e.is_encrypted()).count();
            println!("{}: versión 0x{:x}", grf.display(), g.version());
            println!("  archivos: {} ({cifrados} cifrados)", g.entries().len());
            if g.find(rochargen_formats::vfs::ENCRYPTION_MARK).is_some() {
                println!("  CIFRADO con una clave propia (GRF Editor u otro): el contenido no se puede leer");
            }
            if g.skipped() > 0 {
                println!(
                    "  entradas descartadas por posición inválida: {}",
                    g.skipped()
                );
            }
        }

        Cmd::Grf {
            cmd:
                GrfCmd::Listar {
                    grf,
                    filtro,
                    limite,
                },
        } => {
            let g = Grf::open(&grf)?;
            let filtro = filtro.map(|f| f.replace('/', "\\").to_ascii_lowercase());
            let mut total = 0;
            for e in g.entries() {
                if let Some(f) = &filtro {
                    if !e.name.to_ascii_lowercase().contains(f.as_str()) {
                        continue;
                    }
                }
                total += 1;
                if total <= limite {
                    println!("{:>10}  {}  {}", e.size, e.name, flags(e.flags));
                }
            }
            println!(
                "— {total} coincidencias{}",
                if total > limite {
                    format!(" (mostradas {limite})")
                } else {
                    String::new()
                }
            );
        }

        Cmd::Grf {
            cmd: GrfCmd::Extraer { grf, ruta, destino },
        } => {
            let g = Grf::open(&grf)?;
            let datos = g.read(&ruta)?;
            let relativa = sanitize(&ruta)?.replace('\\', "/");
            let salida = destino.join(relativa);
            if let Some(dir) = salida.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&salida, &datos)?;
            println!("{} ({} bytes)", salida.display(), datos.len());
        }

        Cmd::Spr {
            cmd: SprCmd::Info { origen, cliente },
        } => {
            let spr = Sprite::parse(&read_source(&origen, cliente.as_deref())?)?;
            println!(
                "SPR {}.{}: {} con paleta, {} RGBA, paleta propia: {}",
                spr.version.0,
                spr.version.1,
                spr.indexed.len(),
                spr.rgba.len(),
                if spr.palette.is_some() { "sí" } else { "no" }
            );
            for (i, f) in spr.indexed.iter().enumerate().take(10) {
                println!("  {i}: {}×{}", f.width, f.height);
            }
            if spr.indexed.len() > 10 {
                println!("  …");
            }
        }

        Cmd::Spr {
            cmd:
                SprCmd::Png {
                    origen,
                    imagen,
                    salida,
                    cliente,
                    pal,
                    escala,
                },
        } => {
            let spr = Sprite::parse(&read_source(&origen, cliente.as_deref())?)?;
            let paleta = match pal {
                Some(p) => Some(Palette::parse(&read_source(&p, cliente.as_deref())?)?),
                None => None,
            };
            let img = spr.image(imagen, paleta.as_ref()).ok_or_else(|| {
                format!(
                    "el sprite tiene {} imágenes; no existe la {imagen}",
                    spr.frame_count()
                )
            })?;
            let img = output::scale(&img, escala);
            save_png(&salida, &img)?;
            println!("{} ({}×{})", salida.display(), img.width, img.height);
        }

        Cmd::Act {
            cmd: ActCmd::Info { origen, cliente },
        } => {
            let act = Act::parse(&read_source(&origen, cliente.as_deref())?)?;
            println!(
                "ACT {}.{}: {} acciones, {} eventos",
                act.version.0,
                act.version.1,
                act.actions.len(),
                act.events.len()
            );
            for (i, a) in act.actions.iter().enumerate().take(16) {
                let capas: usize = a.motions.iter().map(|m| m.layers.len()).sum();
                let anclaje = a.motions.first().and_then(|m| m.anchors.first());
                println!(
                    "  acción {i:>2}: {} fotogramas, {capas} capas, {:.0} ms{}",
                    a.motions.len(),
                    a.delay_ms,
                    anclaje
                        .map(|p| format!(", anclaje ({}, {})", p.x, p.y))
                        .unwrap_or_default()
                );
            }
            if act.actions.len() > 16 {
                println!("  …");
            }
        }

        Cmd::Servir { config } => {
            let cfg = rochargen_server::config::Config::load(config.as_deref())?;
            rochargen_server::run(cfg)?;
        }

        Cmd::Clases { cliente } => {
            let c = Client::open(&cliente)?;
            let (mut si, mut no) = (0, Vec::new());
            for (id, nombre, ingles) in rochargen_render::jobs::JOBS {
                let r = rochargen_render::jobs::race(*id).folder();
                let m = format!("data\\sprite\\{r}\\몸통\\남\\{nombre}_남.spr");
                let f = format!("data\\sprite\\{r}\\몸통\\여\\{nombre}_여.spr");
                let (hm, hf) = (c.exists(&m), c.exists(&f));
                if hm || hf {
                    si += 1;
                    println!(
                        "  {id:>5} {ingles:<20} {nombre}  {}{}",
                        if hm { "M" } else { "-" },
                        if hf { "F" } else { "-" }
                    );
                } else {
                    no.push(format!("{id} {ingles} ({nombre})"));
                }
            }
            println!(
                "— {si} clases con sprite; sin sprite: {}",
                if no.is_empty() {
                    "ninguna".into()
                } else {
                    no.join(", ")
                }
            );
        }

        Cmd::Personaje {
            salida,
            cliente,
            clase,
            sexo,
            peinado,
            color_pelo,
            color_ropa,
            arriba,
            medio,
            abajo,
            arma,
            escudo,
            capa,
            sin_sombra,
            accion,
            solo_cabeza,
            direccion,
            fotograma,
            cabeza,
            lienzo,
            podio,
            animar,
            escala,
        } => {
            let sex = match sexo.to_ascii_lowercase().as_str() {
                "m" | "h" | "male" => Sex::Male,
                "f" | "female" => Sex::Female,
                otro => return Err(format!("sexo «{otro}» inválido: usa m o f").into()),
            };
            let extension = salida
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if !matches!(extension.as_str(), "png" | "webp" | "gif") {
                return Err("la salida debe terminar en .png, .webp o .gif".into());
            }
            if animar && extension == "webp" {
                return Err("WebP animado no está soportado: usa .png (APNG) o .gif".into());
            }
            let canvas = match (podio, lienzo) {
                (true, _) => Canvas::podium(),
                (false, Some(t)) => parse_canvas(&t)?,
                (false, None) => Canvas::Crop,
            };
            let chargen = Chargen::new(Client::open(&cliente)?)?;
            for aviso in chargen.warnings() {
                eprintln!("aviso: {aviso}");
            }
            let apariencia = Appearance {
                job: clase,
                sex,
                hair_style: peinado,
                hair_color: color_pelo,
                clothes_color: color_ropa,
                head_top: arriba,
                head_mid: medio,
                head_bottom: abajo,
                weapon: arma,
                shield: escudo,
                robe: capa,
                shadow: !sin_sombra,
                action: accion.unwrap_or(if solo_cabeza {
                    rochargen_render::action::STAND
                } else {
                    rochargen_render::action::READY
                }),
                direction: direccion,
                frame: fotograma,
                head_direction: cabeza,
                head_only: solo_cabeza,
            };
            let (datos, ancho, alto, fotogramas) = if animar || extension == "gif" {
                let anim = if animar {
                    chargen.animate(&apariencia, canvas)?
                } else {
                    let img = chargen.render_on(&apariencia, canvas)?;
                    rochargen_render::Animation {
                        frames: vec![img],
                        delays_ms: vec![100],
                    }
                };
                let anim = output::scale_animation(&anim, escala);
                let (w, h) = (anim.frames[0].width, anim.frames[0].height);
                let datos = if extension == "gif" {
                    output::encode_gif(&anim)?
                } else {
                    output::encode_apng(&anim)?
                };
                (datos, w, h, anim.frames.len())
            } else {
                let img = output::scale(&chargen.render_on(&apariencia, canvas)?, escala);
                let datos = if extension == "webp" {
                    output::encode_webp(&img)?
                } else {
                    output::encode_png(&img)?
                };
                (datos, img.width, img.height, 1)
            };
            fs::write(&salida, &datos)?;
            println!(
                "{} ({}×{}, {} fotograma{}, {} bytes) · {} · {} accesorios en las tablas",
                salida.display(),
                ancho,
                alto,
                fotogramas,
                if fotogramas == 1 { "" } else { "s" },
                datos.len(),
                rochargen_render::jobs::display_name(clase).unwrap_or("?"),
                chargen.accessory_count()
            );
        }

        Cmd::Monstruo {
            salida,
            cliente,
            id,
            direccion,
            escala,
            accion,
            velocidad,
        } => {
            if !(1..=8).contains(&escala) {
                return Err("la escala va de 1 a 8".into());
            }
            let movimiento = match accion.as_str() {
                "espera" => MobMotion::Idle,
                "caminar" => MobMotion::Walk,
                "auto" => MobMotion::Auto,
                _ => return Err("--accion va de espera, caminar o auto".into()),
            };
            let chargen = Chargen::new(Client::open(&cliente)?)?;
            for aviso in chargen.warnings() {
                eprintln!("aviso: {aviso}");
            }
            let anim =
                chargen.animate_monster_as(id, direccion, movimiento, velocidad, Canvas::Crop)?;
            let anim = output::scale_animation(&output::opaque_animation(&anim), escala);
            let datos = output::encode_gif(&anim)?;
            fs::write(&salida, &datos)?;
            println!(
                "{} ({}×{}, {} fotogramas de {} ms, {} bytes) · sprite «{}» · {} IDs en jobname.lub",
                salida.display(),
                anim.frames[0].width,
                anim.frames[0].height,
                anim.frames.len(),
                anim.delays_ms[0],
                datos.len(),
                chargen.monster_name(id).unwrap_or("?"),
                chargen.monster_count()
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
