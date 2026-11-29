//! Pruebas del servicio con un cliente sintético (carpeta `data/` suelta).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::http::Request as HttpRequest;
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::*;

/// SPR 1.1: una imagen 2×2 de un solo color.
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

/// ACT 2.3 con 40 acciones de 2 fotogramas.
fn act(anchor: (i32, i32)) -> Vec<u8> {
    let n = 40u16;
    let mut d = b"AC".to_vec();
    d.extend_from_slice(&[3, 2]);
    d.extend_from_slice(&n.to_le_bytes());
    d.extend_from_slice(&[0u8; 10]);
    for _ in 0..n {
        d.extend_from_slice(&2u32.to_le_bytes());
        for k in 0..2i32 {
            d.extend_from_slice(&[0u8; 32]);
            d.extend_from_slice(&1u32.to_le_bytes());
            for v in [k, 0, 0, 0] {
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

/// Carpeta temporal con un cliente mínimo: Novice con la cabeza 1.
fn cliente() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "rochargen-server-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let cuerpo = dir.join("data/sprite/인간족/몸통/남");
    let cabeza = dir.join("data/sprite/인간족/머리통/남");
    std::fs::create_dir_all(&cuerpo).unwrap();
    std::fs::create_dir_all(&cabeza).unwrap();
    std::fs::write(dir.join("DATA.INI"), "[Data]\n").unwrap();
    std::fs::write(cuerpo.join("초보자_남.spr"), spr([255, 0, 0])).unwrap();
    std::fs::write(cuerpo.join("초보자_남.act"), act((0, -10))).unwrap();
    std::fs::write(cabeza.join("1_남.spr"), spr([0, 0, 255])).unwrap();
    std::fs::write(cabeza.join("1_남.act"), act((0, 0))).unwrap();
    dir
}

fn estado() -> Arc<AppState> {
    let cfg = Config {
        cliente: cliente(),
        ..Config::default()
    };
    Arc::new(AppState::new(&cfg).unwrap())
}

async fn pedir(
    st: &Arc<AppState>,
    uri: &str,
    etag: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut req = HttpRequest::get(uri);
    if let Some(e) = etag {
        req = req.header(header::IF_NONE_MATCH, e);
    }
    let resp = router(Arc::clone(st))
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, body)
}

#[tokio::test]
async fn health_responde_con_el_estado() {
    let st = estado();
    let (s, h, b) = pedir(&st, "/health", None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h[header::CONTENT_TYPE].to_str().unwrap().contains("json"));
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["estado"], "ok");
    assert_eq!(v["version"], VERSION);
}

#[tokio::test]
async fn dibuja_en_cada_formato() {
    let st = estado();
    for (q, tipo, firma) in [
        ("", "image/png", &b"\x89PNG"[..]),
        ("format=webp", "image/webp", &b"RIFF"[..]),
        ("format=gif", "image/gif", &b"GIF89a"[..]),
        ("anim=1", "image/png", &b"\x89PNG"[..]),
        ("format=gif&anim=1&scale=2", "image/gif", &b"GIF89a"[..]),
    ] {
        let (s, h, b) = pedir(&st, &format!("/character?{q}"), None).await;
        assert_eq!(s, StatusCode::OK, "{q}");
        assert_eq!(h[header::CONTENT_TYPE], tipo, "{q}");
        assert!(b.starts_with(firma), "{q}");
        assert!(h.contains_key(header::ETAG));
        assert_eq!(h[header::CACHE_CONTROL], "public, max-age=86400");
    }
    // La animada trae su control de animación (acTL); la quieta no.
    let (_, _, quieta) = pedir(&st, "/character", None).await;
    let (_, _, animada) = pedir(&st, "/character?anim=1", None).await;
    let tiene = |d: &[u8]| d.windows(4).any(|w| w == b"acTL");
    assert!(!tiene(&quieta) && tiene(&animada));
}

#[tokio::test]
async fn etag_304_y_cache() {
    let st = estado();
    let (_, h, primero) = pedir(&st, "/character?action=0&frame=1", None).await;
    let etag = h[header::ETAG].to_str().unwrap().to_string();
    // Misma imagen (en pose quieta el fotograma no cuenta): mismo ETag, desde la caché.
    let (s, h2, segundo) = pedir(&st, "/character?action=0&frame=2", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h2[header::ETAG], etag.as_str());
    assert_eq!(primero, segundo);
    assert_eq!(st.cache.lock().unwrap().len(), 1);

    let (s, h, b) = pedir(&st, "/character?action=0", Some(&etag)).await;
    assert_eq!(s, StatusCode::NOT_MODIFIED);
    assert!(b.is_empty());
    assert_eq!(h[header::ETAG], etag.as_str());
    let (s, _, _) = pedir(&st, "/character?action=0", Some("\"otro\"")).await;
    assert_eq!(s, StatusCode::OK);
    let (_, h, _) = pedir(&st, "/character?dir=3", None).await;
    assert_ne!(h[header::ETAG], etag.as_str());
}

#[tokio::test]
async fn errores_claros() {
    let st = estado();
    for (q, estado, texto) in [
        ("color=1", StatusCode::BAD_REQUEST, "desconocido"),
        ("job=1&job=1", StatusCode::BAD_REQUEST, "repetido"),
        ("scale=5", StatusCode::BAD_REQUEST, "«scale»"),
        ("canvas=9999x10", StatusCode::BAD_REQUEST, "«canvas»"),
        ("hair=77", StatusCode::NOT_FOUND, "no está en el cliente"),
        ("job=7", StatusCode::NOT_FOUND, "no está en el cliente"),
    ] {
        let (s, h, b) = pedir(&st, &format!("/character?{q}"), None).await;
        assert_eq!(s, estado, "{q}");
        assert!(h[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/plain"));
        let msg = String::from_utf8(b).unwrap();
        assert!(msg.contains(texto), "{q}: {msg}");
    }
    let (s, _, _) = pedir(&st, "/otra", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[test]
fn un_cliente_inexistente_da_un_error_claro() {
    let cfg = Config {
        cliente: "/no/existe".into(),
        ..Config::default()
    };
    let e = AppState::new(&cfg).err().unwrap();
    assert!(e.contains("no se pudo abrir el cliente"), "{e}");
}
