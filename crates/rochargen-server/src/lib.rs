//! Servicio HTTP de ROChargenRust: imágenes de personajes para cualquier web.
//!
//! - `GET /character?job=4008&hair=5&weapon=2&canvas=podium&scale=2`: la
//!   imagen (ver [`params`] para todos los parámetros).
//! - `GET /health`: estado, versión, GRF cargados y avisos de tablas.
//!
//! No usa base de datos: recibe la apariencia por parámetros. Cada respuesta
//! lleva un `ETag` (los parámetros normalizados + la huella del cliente + la
//! versión), así el navegador o un proxy pueden guardarla y preguntar si
//! cambió (`304`). Las imágenes generadas también se guardan en memoria.
//!
//! Los dibujos corren fuera de los hilos de red, con un máximo de dibujos
//! simultáneos y un tiempo máximo por petición.

pub mod cache;
pub mod config;
pub mod params;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use axum::extract::{RawQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rochargen_formats::vfs::Client;
use rochargen_formats::Error as FormatError;
use rochargen_render::{output, Animation, Chargen};
use tokio::sync::Semaphore;

use crate::cache::ByteCache;
use crate::config::Config;
use crate::params::{Format, Limits, Request};

/// Versión del servicio (cambia el ETag al actualizar).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Estado compartido del servicio.
pub struct AppState {
    chargen: Arc<Chargen>,
    cache: Mutex<ByteCache>,
    limits: Limits,
    permits: Arc<Semaphore>,
    timeout: Duration,
    max_age: u64,
    fingerprint: String,
    grfs: Vec<String>,
}

impl AppState {
    /// Abre el cliente de la configuración y prepara el servicio.
    pub fn new(cfg: &Config) -> Result<Self, String> {
        let client = Client::open(&cfg.cliente)
            .map_err(|e| format!("no se pudo abrir el cliente {}: {e}", cfg.cliente.display()))?;
        let grfs = client.grfs().iter().map(|(n, _)| n.clone()).collect();
        let fingerprint = fingerprint(&cfg.cliente, &client);
        let chargen = Chargen::new(client)
            .map_err(|e| e.to_string())?
            .with_part_cache(cfg.cache_partes);
        Ok(Self {
            chargen: Arc::new(chargen),
            cache: Mutex::new(ByteCache::new(cfg.cache_mb * 1024 * 1024)),
            limits: Limits {
                max_scale: cfg.max_escala,
                max_side: cfg.max_lado,
            },
            permits: Arc::new(Semaphore::new(cfg.threads())),
            timeout: Duration::from_secs(cfg.tiempo_max_s),
            max_age: cfg.cache_navegador_s,
            fingerprint,
            grfs,
        })
    }

    /// Avisos de tablas del cliente que no se pudieron leer.
    pub fn warnings(&self) -> &[String] {
        self.chargen.warnings()
    }

    pub fn grfs(&self) -> &[String] {
        &self.grfs
    }
}

/// Huella del cliente: nombre, tamaño y fecha de cada GRF, y si hay carpeta
/// `data/`. Si cambia el cliente (un parche), cambian los ETag.
fn fingerprint(dir: &Path, client: &Client) -> String {
    let mut text = String::new();
    for (name, grf) in client.grfs() {
        let meta = std::fs::metadata(dir.join(name)).ok();
        let size = meta.as_ref().map_or(0, |m| m.len());
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        text.push_str(&format!(
            "{name}:{size}:{modified}:{};",
            grf.entries().len()
        ));
    }
    let data = dir.join("data");
    if let Ok(m) = std::fs::metadata(&data) {
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        text.push_str(&format!("data:{modified}"));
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
        .route("/health", get(health))
        .with_state(state)
}

async fn health(State(st): State<Arc<AppState>>) -> Response {
    let (entries, bytes) = st
        .cache
        .lock()
        .map(|c| (c.len(), c.bytes()))
        .unwrap_or((0, 0));
    Json(serde_json::json!({
        "estado": "ok",
        "version": VERSION,
        "grf": st.grfs,
        "avisos": st.chargen.warnings(),
        "cache": { "imagenes": entries, "bytes": bytes, "partes": st.chargen.cached_parts() },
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
    Internal(String),
}

/// Dibuja y codifica una petición (corre en un hilo aparte).
fn produce(chargen: &Chargen, req: &Request) -> Result<Vec<u8>, Failure> {
    let fail = |e: FormatError| match e {
        FormatError::NotFound(what) => Failure::NotFound(what),
        other => Failure::Internal(other.to_string()),
    };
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
    let etag = format!(
        "\"{:016x}\"",
        fnv1a(format!("{VERSION}|{}|{key}", st.fingerprint).as_bytes())
    );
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
        r.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(req.format.content_type()),
        );
        with_headers(r)
    };

    if let Some(data) = st.cache.lock().ok().and_then(|mut c| c.get(&key)) {
        return image(data);
    }

    let work = {
        let st = Arc::clone(&st);
        let req = req.clone();
        async move {
            let permit = Arc::clone(&st.permits)
                .acquire_owned()
                .await
                .map_err(|e| Failure::Internal(e.to_string()))?;
            let chargen = Arc::clone(&st.chargen);
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                produce(&chargen, &req)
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
        Ok(Err(Failure::NotFound(what))) => text(
            StatusCode::NOT_FOUND,
            format!("no está en el cliente: {what}"),
        ),
        Ok(Err(Failure::Internal(msg))) => {
            eprintln!("error al dibujar «{key}»: {msg}");
            text(
                StatusCode::INTERNAL_SERVER_ERROR,
                "error al dibujar el personaje",
            )
        }
        Err(_) => {
            eprintln!("tiempo agotado al dibujar «{key}»");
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
    println!(
        "ROChargenRust {VERSION}: cliente {} ({} GRF: {})",
        cfg.cliente.display(),
        state.grfs.len(),
        state.grfs.join(", ")
    );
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
            "escuchando en http://{} · {} dibujos simultáneos · caché {} MB",
            cfg.escuchar,
            cfg.threads(),
            cfg.cache_mb
        );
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
