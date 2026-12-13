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

/// BMP de 24 bits, 2×2: rojo, magenta / azul, verde (de arriba hacia abajo).
fn bmp() -> Vec<u8> {
    let mut d = b"BM".to_vec();
    d.extend_from_slice(&(54u32 + 16).to_le_bytes());
    d.extend_from_slice(&[0; 4]);
    d.extend_from_slice(&54u32.to_le_bytes());
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&2u32.to_le_bytes());
    d.extend_from_slice(&2u32.to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&24u16.to_le_bytes());
    d.extend_from_slice(&[0; 24]);
    // Filas de abajo hacia arriba, BGR, relleno a 8 bytes.
    d.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
    d.extend_from_slice(&[0, 0, 255, 255, 0, 255, 0, 0]);
    d
}

/// Carpeta temporal nueva (vacía).
fn carpeta() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "rochargen-server-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Carpeta temporal con un cliente mínimo: Novice con la cabeza 1, la
/// imagen de un ítem y el Poring.
fn cliente() -> PathBuf {
    let dir = carpeta();
    llenar(&dir);
    dir
}

/// Pone un cliente mínimo en una carpeta.
fn llenar(dir: &std::path::Path) {
    let cuerpo = dir.join("data/sprite/인간족/몸통/남");
    let cabeza = dir.join("data/sprite/인간족/머리통/남");
    std::fs::create_dir_all(&cuerpo).unwrap();
    std::fs::create_dir_all(&cabeza).unwrap();
    std::fs::write(dir.join("DATA.INI"), "[Data]\n").unwrap();
    std::fs::write(cuerpo.join("초보자_남.spr"), spr([255, 0, 0])).unwrap();
    std::fs::write(cuerpo.join("초보자_남.act"), act((0, -10))).unwrap();
    std::fs::write(cabeza.join("1_남.spr"), spr([0, 0, 255])).unwrap();
    std::fs::write(cabeza.join("1_남.act"), act((0, 0))).unwrap();
    let items = dir.join("data/texture/유저인터페이스/item");
    let grandes = dir.join("data/texture/유저인터페이스/collection");
    std::fs::create_dir_all(&items).unwrap();
    std::fs::create_dir_all(&grandes).unwrap();
    std::fs::write(items.join("빨간포션.bmp"), bmp()).unwrap();
    std::fs::write(items.join("que_caramel.bmp"), bmp()).unwrap();
    std::fs::write(grandes.join("빨간포션.bmp"), bmp()).unwrap();
    std::fs::write(items.join("roto.bmp"), b"BMroto").unwrap();
    let tablas = dir.join("data/luafiles514/lua files/datainfo");
    let monstruos = dir.join("data/sprite/몬스터");
    std::fs::create_dir_all(&tablas).unwrap();
    std::fs::create_dir_all(&monstruos).unwrap();
    std::fs::write(
        tablas.join("npcidentity.lub"),
        "jobtbl = { JT_PORING = 1002, JT_ROTO = 1003, JT_EMPELIUM = 1288 }\n",
    )
    .unwrap();
    std::fs::write(
        tablas.join("jobname.lub"),
        "JobNameTable = { [jobtbl.JT_PORING] = \"PORING\", [jobtbl.JT_ROTO] = \"roto\", [jobtbl.JT_EMPELIUM] = \"empelium90_0.gr2\" }\n",
    )
    .unwrap();
    std::fs::write(monstruos.join("poring.spr"), spr([255, 0, 255])).unwrap();
    std::fs::write(monstruos.join("poring.act"), act((0, 0))).unwrap();
    std::fs::write(monstruos.join("roto.spr"), b"SProto").unwrap();
    std::fs::write(monstruos.join("roto.act"), act((0, 0))).unwrap();
}

fn estado() -> Arc<AppState> {
    estado_con(vec![cliente()])
}

fn estado_con(cliente: Vec<PathBuf>) -> Arc<AppState> {
    let cfg = Config {
        cliente,
        ..Config::default()
    };
    Arc::new(AppState::new(&cfg).unwrap())
}

/// `빨간포션` codificado para la URL.
const POCION: &str = "%EB%B9%A8%EA%B0%84%ED%8F%AC%EC%85%98";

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
        cliente: vec!["/no/existe".into(), carpeta()],
        ..Config::default()
    };
    let e = AppState::new(&cfg).err().unwrap();
    assert!(e.contains("no se pudo abrir el cliente"), "{e}");
    assert!(e.contains("/no/existe"), "nombra cada carpeta: {e}");
}

#[tokio::test]
async fn item_icono_y_grande() {
    let st = estado();
    let (s, h, b) = pedir(&st, &format!("/item?sprite={POCION}"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "image/png");
    assert!(b.starts_with(b"\x89PNG"));
    let etag = h[header::ETAG].to_str().unwrap().to_string();

    let (s, _, _) = pedir(&st, &format!("/item?sprite={POCION}"), Some(&etag)).await;
    assert_eq!(s, StatusCode::NOT_MODIFIED);

    let (s, h, b) = pedir(
        &st,
        &format!("/item?sprite={POCION}&tipo=grande&format=webp&scale=2"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "image/webp");
    assert!(b.starts_with(b"RIFF"));
    assert_ne!(h[header::ETAG], etag.as_str());

    // Sin distinguir mayúsculas ASCII, como el cliente.
    let (s, _, _) = pedir(&st, "/item?sprite=Que_Caramel", None).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn item_errores_y_rutas_maliciosas() {
    let st = estado();
    for (q, estado, texto) in [
        ("", StatusCode::BAD_REQUEST, "falta «sprite»"),
        ("sprite=", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=..", StatusCode::BAD_REQUEST, "inválido"),
        (
            "sprite=..%5C..%5Cdata.ini",
            StatusCode::BAD_REQUEST,
            "inválido",
        ),
        ("sprite=a%5Cb", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=a/b", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=a%2Fb", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=c:x", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=a%00b", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=a%0Ab", StatusCode::BAD_REQUEST, "inválido"),
        ("sprite=x&tipo=sprite", StatusCode::BAD_REQUEST, "«tipo»"),
        ("sprite=x&format=gif", StatusCode::BAD_REQUEST, "«format»"),
        ("sprite=x&scale=9", StatusCode::BAD_REQUEST, "«scale»"),
        ("sprite=x&ruta=y", StatusCode::BAD_REQUEST, "desconocido"),
        ("sprite=x&sprite=y", StatusCode::BAD_REQUEST, "repetido"),
        (
            "sprite=no_existe",
            StatusCode::NOT_FOUND,
            "no está en el cliente",
        ),
        // Existe como ícono, pero no como imagen grande.
        (
            "sprite=que_caramel&tipo=grande",
            StatusCode::NOT_FOUND,
            "no está",
        ),
        (
            "sprite=roto",
            StatusCode::INTERNAL_SERVER_ERROR,
            "imagen del ítem",
        ),
    ] {
        let (s, _, b) = pedir(&st, &format!("/item?{q}"), None).await;
        let msg = String::from_utf8(b).unwrap();
        assert_eq!(s, estado, "{q}: {msg}");
        assert!(msg.contains(texto), "{q}: {msg}");
    }
    let largo = "a".repeat(params::MAX_SPRITE + 1);
    let (s, _, _) = pedir(&st, &format!("/item?sprite={largo}"), None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn mob_gif_animado_de_pie() {
    let st = estado();
    let (s, h, b) = pedir(&st, "/mob?id=1002", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_TYPE], "image/gif");
    assert!(b.starts_with(b"GIF89a"));
    let etag = h[header::ETAG].to_str().unwrap().to_string();

    let (s, _, _) = pedir(&st, "/mob?id=1002", Some(&etag)).await;
    assert_eq!(s, StatusCode::NOT_MODIFIED);

    let (s, h, _) = pedir(&st, "/mob?id=1002&direccion=3&scale=2", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_ne!(h[header::ETAG], etag.as_str());

    // Caminar y su velocidad son imágenes distintas (otra clave de caché).
    let (s, h1, _) = pedir(&st, "/mob?id=1002&accion=caminar", None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, h2, _) = pedir(&st, "/mob?id=1002&accion=caminar&velocidad=300", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_ne!(h1[header::ETAG], h2[header::ETAG]);
    let (s, _, _) = pedir(&st, "/mob?id=1002&accion=auto&velocidad=150", None).await;
    assert_eq!(s, StatusCode::OK);

    let (_, _, b) = pedir(&st, "/health", None).await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["cliente"]["monstruos"], 3);
}

#[tokio::test]
async fn mob_errores() {
    let st = estado();
    for (q, estado, texto) in [
        ("", StatusCode::BAD_REQUEST, "falta «id»"),
        ("id=0", StatusCode::BAD_REQUEST, "«id»"),
        ("id=abc", StatusCode::BAD_REQUEST, "«id»"),
        ("id=..%5Cdata", StatusCode::BAD_REQUEST, "«id»"),
        (
            "id=1002&direccion=8",
            StatusCode::BAD_REQUEST,
            "«direccion»",
        ),
        ("id=1002&scale=9", StatusCode::BAD_REQUEST, "«scale»"),
        ("id=1002&format=png", StatusCode::BAD_REQUEST, "desconocido"),
        ("id=1002&id=1003", StatusCode::BAD_REQUEST, "repetido"),
        ("id=1002&accion=correr", StatusCode::BAD_REQUEST, "«accion»"),
        (
            "id=1002&velocidad=5",
            StatusCode::BAD_REQUEST,
            "«velocidad»",
        ),
        (
            "id=1002&velocidad=2000",
            StatusCode::BAD_REQUEST,
            "«velocidad»",
        ),
        ("id=1999", StatusCode::NOT_FOUND, "no está en el cliente"),
        ("id=1288", StatusCode::UNPROCESSABLE_ENTITY, "modelo 3D"),
        ("id=1003", StatusCode::INTERNAL_SERVER_ERROR, "monstruo"),
    ] {
        let (s, _, b) = pedir(&st, &format!("/mob?{q}"), None).await;
        let msg = String::from_utf8(b).unwrap();
        assert_eq!(s, estado, "{q}: {msg}");
        assert!(msg.contains(texto), "{q}: {msg}");
    }
}

#[tokio::test]
async fn usa_la_primera_carpeta_con_cliente() {
    let vacia = carpeta();
    let buena = cliente();
    let st = estado_con(vec!["/no/existe".into(), vacia.clone(), buena.clone()]);
    assert_eq!(st.current().dir(), buena.as_path());
    let (_, _, b) = pedir(&st, "/health", None).await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["cliente"]["carpeta"], buena.display().to_string());
    assert_eq!(v["cliente"]["saltadas"].as_array().unwrap().len(), 2);
    assert_eq!(v["cliente"]["data_suelta"], true);
    assert_eq!(v["recarga"]["cada_s"], 60);
    assert!(v["cliente"]["huella"].as_str().unwrap().len() == 16);
}

#[tokio::test]
async fn recarga_cuando_los_grf_cambian_y_se_estabilizan() {
    let rapanel = carpeta();
    let propia = cliente();
    let st = estado_con(vec![rapanel.clone(), propia.clone()]);
    assert_eq!(st.current().dir(), propia.as_path());
    assert_eq!(st.check_reload(), None, "sin cambios no hace nada");

    let (_, h, _) = pedir(&st, &format!("/item?sprite={POCION}"), None).await;
    let antes = h[header::ETAG].to_str().unwrap().to_string();

    // Llega un cliente a la carpeta de rApanel: primero se anota el cambio,
    // y se abre recién cuando la revisión siguiente lo ve igual.
    llenar(&rapanel);
    std::fs::write(rapanel.join("DATA.INI"), "[Data]\n").unwrap();
    assert_eq!(st.check_reload(), None, "primera vez: espera");
    assert_eq!(st.check_reload(), Some(true), "estable: recarga");
    assert_eq!(st.current().dir(), rapanel.as_path());
    assert!(st.cache.lock().unwrap().is_empty(), "caché vaciada");
    assert_eq!(st.check_reload(), None);

    let (s, h, _) = pedir(&st, &format!("/item?sprite={POCION}"), Some(&antes)).await;
    assert_eq!(
        s,
        StatusCode::OK,
        "cliente nuevo: el ETag viejo ya no sirve"
    );
    assert_ne!(h[header::ETAG], antes.as_str());

    let (_, _, b) = pedir(&st, "/health", None).await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert!(v["recarga"]["ultima"].is_u64());
    assert!(v["recarga"]["error"].is_null());
}

#[tokio::test]
async fn si_la_recarga_falla_sigue_el_cliente_anterior() {
    let dir = cliente();
    let st = estado_con(vec![dir.clone()]);
    std::fs::remove_file(dir.join("DATA.INI")).unwrap();
    std::fs::write(dir.join("data.grf"), b"esto no es un GRF").unwrap();
    assert_eq!(st.check_reload(), None);
    assert_eq!(st.check_reload(), Some(false));
    assert_eq!(st.check_reload(), None, "no reintenta hasta otro cambio");
    assert_eq!(st.current().dir(), dir.as_path());

    let (s, _, _) = pedir(&st, &format!("/item?sprite={POCION}"), None).await;
    assert_eq!(s, StatusCode::OK, "sigue sirviendo");
    let (_, _, b) = pedir(&st, "/health", None).await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert!(v["recarga"]["error"].is_string());
    assert!(v["avisos"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a.as_str().unwrap().contains("no se pudo recargar")));

    // Al arreglarlo, recarga.
    std::fs::remove_file(dir.join("data.grf")).unwrap();
    std::fs::write(dir.join("DATA.INI"), "[Data]\n; arreglado\n").unwrap();
    assert_eq!(st.check_reload(), None);
    assert_eq!(st.check_reload(), Some(true));
    let (_, _, b) = pedir(&st, "/health", None).await;
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    assert!(v["recarga"]["error"].is_null());
}
