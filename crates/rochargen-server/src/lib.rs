//! Servicio HTTP de ROChargenRust: imágenes de personajes, ítems y monstruos para
//! cualquier web.
//!
//! - `GET /character?job=4008&hair=5&weapon=2&canvas=podium&scale=2`: la
//!   imagen (ver [`params`] para todos los parámetros).
//! - `GET /item?sprite=빨간포션&tipo=icono`: el ícono (`tipo=icono`) o la imagen
//!   grande (`tipo=grande`) de un ítem, por su nombre de sprite
//!   (`identifiedResourceName` del itemInfo).
//! - `GET /mob?id=1002&direccion=0`: GIF animado de un monstruo de pie, por
//!   su ID (el sprite sale de `npcidentity.lub` + `jobname.lub`).
//! - `GET /health`: estado, versión, carpeta del cliente, GRF y avisos.
//!
//! No usa base de datos: recibe la apariencia por parámetros. Cada respuesta
//! lleva un `ETag` (los parámetros normalizados + la huella del cliente + la
//! versión), así el navegador o un proxy pueden guardarla y preguntar si
//! cambió (`304`). Las imágenes generadas también se guardan en memoria.
//!
//! Los dibujos corren fuera de los hilos de red, con un máximo de dibujos
//! simultáneos y un tiempo máximo por petición.
//!
//! El cliente puede estar en varias carpetas posibles (ver [`config`]): se usa
//! la primera que tenga uno. Cada `recargar_s` segundos se revisa si cambiaron
//! los GRF; si cambiaron y siguen igual en la revisión siguiente (para no
//! abrir un GRF a medio subir), el cliente se vuelve a abrir sin reiniciar.

pub mod cache;
pub mod config;
pub mod params;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{RawQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rochargen_formats::vfs::Client;
use rochargen_formats::{bmp, Error as FormatError};
use rochargen_render::{output, Animation, Canvas, Chargen};
use tokio::sync::Semaphore;

use crate::cache::ByteCache;
use crate::config::Config;
use crate::params::{Format, ItemRequest, Limits, MobRequest, Request};

/// Versión del servicio (cambia el ETag al actualizar).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Un GRF del cliente en uso, para `/health`.
#[derive(Debug, Clone)]
pub struct GrfInfo {
    pub name: String,
    pub bytes: u64,
    pub version: u32,
    pub files: usize,
    /// Cifrado con una clave propia (GRF Editor u otro): se omite al leer.
    pub encrypted: bool,
}

/// Una carpeta de la lista que no se usó, y por qué.
#[derive(Debug, Clone)]
pub struct Skipped {
    pub dir: PathBuf,
    pub reason: String,
}

/// El cliente abierto y lo que se sabe de él. Se reemplaza entero al recargar.
pub struct Loaded {
    chargen: Arc<Chargen>,
    dir: PathBuf,
    skipped: Vec<Skipped>,
    grfs: Vec<GrfInfo>,
    loose: bool,
    fingerprint: String,
    /// Firma del disco (todas las carpetas) cuando se abrió.
    disk: String,
}

impl Loaded {
    /// Avisos del cliente: tablas que no se pudieron leer y GRF cifrados con
    /// una clave propia (se omiten).
    pub fn warnings(&self) -> Vec<String> {
        let mut avisos = self.chargen.warnings().to_vec();
        for g in self.grfs.iter().filter(|g| g.encrypted) {
            avisos.push(format!(
                "{} está cifrado con una clave propia (GRF Editor u otro programa): no se puede leer y se omite; sube la copia descifrada",
                g.name
            ));
        }
        avisos
    }

    /// Abre la primera carpeta de la lista que tenga un cliente.
    pub fn open(dirs: &[PathBuf], part_cache: usize) -> Result<Self, String> {
        let disk = disk_signature(dirs);
        let mut skipped = Vec::new();
        for dir in dirs {
            if !dir.is_dir() {
                skipped.push(Skipped {
                    dir: dir.clone(),
                    reason: "la carpeta no existe o no se puede leer".into(),
                });
                continue;
            }
            let client = match Client::open(dir) {
                Ok(c) => c,
                Err(e) => {
                    skipped.push(Skipped {
                        dir: dir.clone(),
                        reason: e.to_string(),
                    });
                    continue;
                }
            };
            let grfs: Vec<GrfInfo> = client
                .grfs()
                .iter()
                .enumerate()
                .map(|(i, (name, grf))| GrfInfo {
                    name: name.clone(),
                    bytes: file_meta(dir, name).map_or(0, |m| m.len()),
                    version: grf.version(),
                    files: grf.entries().len(),
                    encrypted: client.is_encrypted(i),
                })
                .collect();
            let loose = client.has_loose_data();
            let fingerprint = fingerprint(dir, &client);
            let chargen = Chargen::new(client)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .with_part_cache(part_cache);
            return Ok(Self {
                chargen: Arc::new(chargen),
                dir: dir.clone(),
                skipped,
                grfs,
                loose,
                fingerprint,
                disk,
            });
        }
        let detail: Vec<String> = skipped
            .iter()
            .map(|s| format!("{} ({})", s.dir.display(), s.reason))
            .collect();
        Err(format!(
            "no se pudo abrir el cliente: ninguna carpeta tiene uno: {}",
            detail.join("; ")
        ))
    }

    /// Carpeta del cliente en uso.
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

/// Cómo va la revisión de cambios en los GRF.
#[derive(Default)]
struct Watch {
    /// Firma vista en la revisión anterior, distinta de la del cliente abierto.
    pending: Option<String>,
    /// Firma con la que el último intento de abrir falló (no se reintenta
    /// hasta que el disco cambie otra vez).
    failed: Option<String>,
    /// Segundos Unix de la última recarga hecha.
    last_reload: Option<u64>,
    last_error: Option<String>,
}

/// Estado compartido del servicio.
pub struct AppState {
    current: RwLock<Arc<Loaded>>,
    dirs: Vec<PathBuf>,
    part_cache: usize,
    cache: Mutex<ByteCache>,
    limits: Limits,
    permits: Arc<Semaphore>,
    timeout: Duration,
    max_age: u64,
    reload_every: u64,
    watch: Mutex<Watch>,
}

impl AppState {
    /// Abre el cliente de la configuración y prepara el servicio.
    pub fn new(cfg: &Config) -> Result<Self, String> {
        let loaded = Loaded::open(&cfg.cliente, cfg.cache_partes)?;
        Ok(Self {
            current: RwLock::new(Arc::new(loaded)),
            dirs: cfg.cliente.clone(),
            part_cache: cfg.cache_partes,
            cache: Mutex::new(ByteCache::new(cfg.cache_mb * 1024 * 1024)),
            limits: Limits {
                max_scale: cfg.max_escala,
                max_side: cfg.max_lado,
            },
            permits: Arc::new(Semaphore::new(cfg.threads())),
            timeout: Duration::from_secs(cfg.tiempo_max_s),
            max_age: cfg.cache_navegador_s,
            reload_every: cfg.recargar_s,
            watch: Mutex::new(Watch::default()),
        })
    }

    /// El cliente en uso.
    pub fn current(&self) -> Arc<Loaded> {
        match self.current.read() {
            Ok(c) => Arc::clone(&c),
            Err(p) => Arc::clone(&p.into_inner()),
        }
    }

    /// Avisos del cliente en uso (ver [`Loaded::warnings`]).
    pub fn warnings(&self) -> Vec<String> {
        self.current().warnings()
    }

    pub fn grfs(&self) -> Vec<String> {
        self.current().grfs.iter().map(|g| g.name.clone()).collect()
    }

    /// Una revisión de cambios en los GRF (bloquea: abre GRF). Devuelve
    /// `Some(true)` si recargó, `Some(false)` si intentó y falló, `None` si no
    /// hizo nada. Recarga solo cuando la firma del disco cambió y es la misma
    /// que en la revisión anterior: un GRF que se está subiendo no se abre.
    pub fn check_reload(&self) -> Option<bool> {
        let now = disk_signature(&self.dirs);
        let cur = self.current();
        let mut w = self.watch.lock().ok()?;
        if now == cur.disk {
            w.pending = None;
            return None;
        }
        if w.failed.as_deref() == Some(now.as_str()) {
            return None;
        }
        if w.pending.as_deref() != Some(now.as_str()) {
            w.pending = Some(now);
            return None;
        }
        w.pending = None;
        drop(w);
        let result = Loaded::open(&self.dirs, self.part_cache);
        let mut w = self.watch.lock().ok()?;
        match result {
            Ok(new) => {
                let new = Arc::new(new);
                let before = cur.dir.display().to_string();
                if let Ok(mut c) = self.current.write() {
                    *c = Arc::clone(&new);
                }
                if let Ok(mut c) = self.cache.lock() {
                    c.clear();
                }
                w.failed = None;
                w.last_error = None;
                w.last_reload = Some(unix_now());
                println!(
                    "cliente recargado: {} ({} GRF: {}){}",
                    new.dir.display(),
                    new.grfs.len(),
                    new.grfs
                        .iter()
                        .map(|g| g.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    if before == new.dir.display().to_string() {
                        String::new()
                    } else {
                        format!(" · antes: {before}")
                    }
                );
                for aviso in new.warnings() {
                    println!("aviso: {aviso}");
                }
                Some(true)
            }
            Err(e) => {
                eprintln!("no se pudo recargar el cliente (sigue el anterior): {e}");
                w.failed = Some(now);
                w.last_error = Some(e);
                Some(false)
            }
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn secs(t: std::io::Result<SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Metadatos de un archivo de la carpeta, sin distinguir mayúsculas.
fn file_meta(dir: &Path, name: &str) -> Option<std::fs::Metadata> {
    if let Ok(m) = std::fs::metadata(dir.join(name)) {
        return Some(m);
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|f| f.eq_ignore_ascii_case(name))
        })
        .and_then(|e| std::fs::metadata(e.path()).ok())
}

/// Firma barata del disco: nombre, tamaño y fecha de cada GRF y DATA.INI, y
/// la fecha de `data/`, en todas las carpetas de la lista. Solo hace `stat`.
pub fn disk_signature(dirs: &[PathBuf]) -> String {
    let mut text = String::new();
    for dir in dirs {
        text.push_str(&dir.display().to_string());
        text.push('|');
        let Ok(entries) = std::fs::read_dir(dir) else {
            text.push_str("-;");
            continue;
        };
        let mut items: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_string();
                let lower = name.to_ascii_lowercase();
                if !(lower.ends_with(".grf") || lower == "data.ini" || lower == "data") {
                    return None;
                }
                let m = std::fs::metadata(e.path()).ok()?;
                Some(format!("{name}:{}:{}", m.len(), secs(m.modified())))
            })
            .collect();
        items.sort();
        text.push_str(&items.join(","));
        text.push(';');
    }
    format!("{:016x}", fnv1a(text.as_bytes()))
}

/// Huella del cliente: la carpeta, nombre, tamaño y fecha de cada GRF, y si
/// hay carpeta `data/`. Si cambia el cliente (un parche, u otra carpeta de la
/// lista), cambian los ETag.
fn fingerprint(dir: &Path, client: &Client) -> String {
    let mut text = format!("{}|", dir.display());
    for (name, grf) in client.grfs() {
        let meta = file_meta(dir, name);
        let size = meta.as_ref().map_or(0, |m| m.len());
        let modified = meta.map_or(0, |m| secs(m.modified()));
        text.push_str(&format!(
            "{name}:{size}:{modified}:{};",
            grf.entries().len()
        ));
    }
    let data = dir.join("data");
    if let Ok(m) = std::fs::metadata(&data) {
        text.push_str(&format!("data:{}", secs(m.modified())));
    }
    format!("{:016x}", fnv1a(text.as_bytes()))
}

/// FNV-1a de 64 bits: estable entre versiones y reinicios.
fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Las rutas del servicio.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/character", get(character))
        .route("/item", get(item))
        .route("/mob", get(mob))
        .route("/health", get(health))
        .with_state(state)
}

async fn health(State(st): State<Arc<AppState>>) -> Response {
    let cur = st.current();
    let (entries, bytes) = st
        .cache
        .lock()
        .map(|c| (c.len(), c.bytes()))
        .unwrap_or((0, 0));
    let (last_reload, last_error) = st
        .watch
        .lock()
        .map(|w| (w.last_reload, w.last_error.clone()))
        .unwrap_or((None, None));
    let mut avisos: Vec<String> = cur.warnings();
    if let Some(e) = &last_error {
        avisos.push(format!(
            "no se pudo recargar el cliente (sigue el anterior): {e}"
        ));
    }
    Json(serde_json::json!({
        "estado": "ok",
        "version": VERSION,
        "grf": cur.grfs.iter().map(|g| g.name.clone()).collect::<Vec<_>>(),
        "avisos": avisos,
        "cache": { "imagenes": entries, "bytes": bytes, "partes": cur.chargen.cached_parts() },
        "cliente": {
            "carpeta": cur.dir.display().to_string(),
            "carpetas": st.dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>(),
            "saltadas": cur.skipped.iter().map(|s| serde_json::json!({
                "carpeta": s.dir.display().to_string(),
                "motivo": s.reason,
            })).collect::<Vec<_>>(),
            "huella": cur.fingerprint,
            "grf_detalle": cur.grfs.iter().map(|g| serde_json::json!({
                "nombre": g.name,
                "bytes": g.bytes,
                "version": format!("0x{:x}", g.version),
                "archivos": g.files,
                "cifrado": g.encrypted,
            })).collect::<Vec<_>>(),
            "data_suelta": cur.loose,
            "monstruos": cur.chargen.monster_count(),
        },
        "recarga": {
            "cada_s": st.reload_every,
            "ultima": last_reload,
            "error": last_error,
        },
    }))
    .into_response()
}

fn text(status: StatusCode, msg: impl Into<String>) -> Response {
    let mut r = (status, msg.into()).into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    r
}

enum Failure {
    NotFound(String),
    /// Un modelo 3D (.gr2): está en el cliente, pero no se puede dibujar.
    Model3d(String),
    Internal(String),
}

fn format_failure(e: FormatError) -> Failure {
    match e {
        FormatError::NotFound(what) => Failure::NotFound(what),
        FormatError::Model3d(what) => Failure::Model3d(what),
        other => Failure::Internal(other.to_string()),
    }
}

/// Dibuja y codifica una petición (corre en un hilo aparte).
fn produce(chargen: &Chargen, req: &Request) -> Result<Vec<u8>, Failure> {
    let fail = format_failure;
    let io = |e: std::io::Error| Failure::Internal(e.to_string());
    let a = &req.appearance;
    if req.animate {
        let anim = chargen.animate(a, req.canvas).map_err(fail)?;
        let anim = output::scale_animation(&anim, req.scale);
        match req.format {
            Format::Gif => output::encode_gif(&anim).map_err(io),
            _ => output::encode_apng(&anim).map_err(io),
        }
    } else {
        let img = output::scale(&chargen.render_on(a, req.canvas).map_err(fail)?, req.scale);
        match req.format {
            Format::Webp => output::encode_webp(&img).map_err(io),
            Format::Gif => output::encode_gif(&Animation {
                frames: vec![img],
                delays_ms: vec![100],
            })
            .map_err(io),
            Format::Png | Format::Apng => output::encode_png(&img).map_err(io),
        }
    }
}

/// Lee el BMP de un ítem y lo convierte (corre en un hilo aparte).
fn produce_item(chargen: &Chargen, req: &ItemRequest) -> Result<Vec<u8>, Failure> {
    let io = |e: std::io::Error| Failure::Internal(e.to_string());
    let data = chargen.client().read(&req.path()).map_err(format_failure)?;
    let img = bmp::decode(&data).map_err(|e| Failure::Internal(e.to_string()))?;
    let img = output::scale(&img, req.scale);
    match req.format {
        Format::Webp => output::encode_webp(&img).map_err(io),
        _ => output::encode_png(&img).map_err(io),
    }
}

/// Dibuja un monstruo de pie y lo codifica en GIF (corre en un hilo aparte).
fn produce_mob(chargen: &Chargen, req: &MobRequest) -> Result<Vec<u8>, Failure> {
    let io = |e: std::io::Error| Failure::Internal(e.to_string());
    let anim = chargen
        .animate_monster_as(
            req.id,
            req.direction,
            req.motion,
            req.walk_speed,
            Canvas::Crop,
        )
        .map_err(format_failure)?;
    let anim = output::opaque_animation(&anim);
    output::encode_gif(&output::scale_animation(&anim, req.scale)).map_err(io)
}

async fn character(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let req = match params::parse(query.as_deref().unwrap_or(""), st.limits) {
        Ok(r) => r,
        Err(msg) => return text(StatusCode::BAD_REQUEST, msg),
    };
    let key = req.key();
    let content_type = req.format.content_type();
    serve(
        st,
        &headers,
        key,
        content_type,
        "dibujar el personaje",
        move |c| produce(c, &req),
    )
    .await
}

async fn item(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let req = match params::parse_item(query.as_deref().unwrap_or(""), st.limits) {
        Ok(r) => r,
        Err(msg) => return text(StatusCode::BAD_REQUEST, msg),
    };
    let key = req.key();
    let content_type = req.format.content_type();
    serve(
        st,
        &headers,
        key,
        content_type,
        "leer la imagen del ítem",
        move |c| produce_item(c, &req),
    )
    .await
}

async fn mob(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let req = match params::parse_mob(query.as_deref().unwrap_or(""), st.limits) {
        Ok(r) => r,
        Err(msg) => return text(StatusCode::BAD_REQUEST, msg),
    };
    let key = req.key();
    serve(
        st,
        &headers,
        key,
        Format::Gif.content_type(),
        "dibujar el monstruo",
        move |c| produce_mob(c, &req),
    )
    .await
}

/// Lo común de las rutas de imagen: ETag y 304, caché en memoria, un máximo
/// de trabajos simultáneos y un tiempo máximo.
async fn serve(
    st: Arc<AppState>,
    headers: &HeaderMap,
    key: String,
    content_type: &'static str,
    what: &'static str,
    make: impl FnOnce(&Chargen) -> Result<Vec<u8>, Failure> + Send + 'static,
) -> Response {
    let cur = st.current();
    // La huella va en la clave: una imagen hecha con el cliente anterior a una
    // recarga no se confunde con una del cliente nuevo.
    let key = format!("{}|{key}", cur.fingerprint);
    let etag = format!("\"{:016x}\"", fnv1a(format!("{VERSION}|{key}").as_bytes()));
    let cache_control = format!("public, max-age={}", st.max_age);
    let with_headers = |mut r: Response| {
        let h = r.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&etag) {
            h.insert(header::ETAG, v);
        }
        if let Ok(v) = HeaderValue::from_str(&cache_control) {
            h.insert(header::CACHE_CONTROL, v);
        }
        h.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        r
    };

    let matches = headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|t| {
            let t = t.trim();
            t == "*" || t.trim_start_matches("W/") == etag
        });
    if matches {
        return with_headers(StatusCode::NOT_MODIFIED.into_response());
    }

    let image = |data: Arc<Vec<u8>>| {
        let mut r = Response::new(axum::body::Body::from(data.as_ref().clone()));
        r.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        with_headers(r)
    };

    if let Some(data) = st.cache.lock().ok().and_then(|mut c| c.get(&key)) {
        return image(data);
    }

    let work = {
        let st = Arc::clone(&st);
        let chargen = Arc::clone(&cur.chargen);
        async move {
            let permit = Arc::clone(&st.permits)
                .acquire_owned()
                .await
                .map_err(|e| Failure::Internal(e.to_string()))?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                make(&chargen)
            })
            .await
            .map_err(|e| Failure::Internal(e.to_string()))?
        }
    };

    match tokio::time::timeout(st.timeout, work).await {
        Ok(Ok(bytes)) => {
            let data = Arc::new(bytes);
            if let Ok(mut c) = st.cache.lock() {
                c.insert(key, Arc::clone(&data));
            }
            image(data)
        }
        Ok(Err(Failure::NotFound(missing))) => text(
            StatusCode::NOT_FOUND,
            format!("no está en el cliente: {missing}"),
        ),
        Ok(Err(Failure::Model3d(what))) => text(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("es un modelo 3D, no un sprite: {what}"),
        ),
        Ok(Err(Failure::Internal(msg))) => {
            eprintln!("error al {what} «{key}»: {msg}");
            text(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("error al {what}"),
            )
        }
        Err(_) => {
            eprintln!("tiempo agotado al {what} «{key}»");
            text(
                StatusCode::SERVICE_UNAVAILABLE,
                "el servicio está ocupado; intenta de nuevo",
            )
        }
    }
}

/// Arranca el servicio y lo deja corriendo hasta recibir SIGTERM o Ctrl+C.
pub fn run(cfg: Config) -> Result<(), String> {
    let state = Arc::new(AppState::new(&cfg)?);
    {
        let cur = state.current();
        println!(
            "ROChargenRust {VERSION}: cliente {} ({} GRF: {})",
            cur.dir.display(),
            cur.grfs.len(),
            state.grfs().join(", ")
        );
        for s in &cur.skipped {
            println!("carpeta saltada: {} ({})", s.dir.display(), s.reason);
        }
    }
    for aviso in state.warnings() {
        println!("aviso: {aviso}");
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&cfg.escuchar)
            .await
            .map_err(|e| format!("no se pudo escuchar en {}: {e}", cfg.escuchar))?;
        println!(
            "escuchando en http://{} · {} dibujos simultáneos · caché {} MB · {}",
            cfg.escuchar,
            cfg.threads(),
            cfg.cache_mb,
            if cfg.recargar_s > 0 {
                format!("revisa los GRF cada {} s", cfg.recargar_s)
            } else {
                "sin revisar cambios en los GRF".to_string()
            }
        );
        if cfg.recargar_s > 0 {
            let st = Arc::clone(&state);
            let every = Duration::from_secs(cfg.recargar_s);
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(every);
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                tick.tick().await;
                loop {
                    tick.tick().await;
                    let st = Arc::clone(&st);
                    let _ = tokio::task::spawn_blocking(move || st.check_reload()).await;
                }
            });
        }
        axum::serve(listener, router(state))
            .with_graceful_shutdown(shutdown())
            .await
            .map_err(|e| e.to_string())?;
        println!("servicio detenido");
        Ok(())
    })
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
}

#[cfg(test)]
mod tests;
