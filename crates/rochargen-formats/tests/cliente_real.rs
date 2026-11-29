//! Pruebas con un cliente real (opcionales).
//!
//! No corren por defecto: los archivos del juego no están en el repositorio.
//! Para correrlas, apunta la variable a una carpeta con `DATA.INI` y sus GRF:
//!
//! ```bash
//! ROCHARGEN_CLIENTE=/ruta/al/cliente cargo test --test cliente_real -- --nocapture
//! ```

use rochargen_formats::act::Act;
use rochargen_formats::spr::Sprite;
use rochargen_formats::vfs::Client;

/// Cuerpo de Novice masculino: existe en cualquier cliente.
const CUERPO_NOVICE: &str = "data\\sprite\\인간족\\몸통\\남\\초보자_남";

fn cliente() -> Option<Client> {
    let dir = std::env::var("ROCHARGEN_CLIENTE").ok()?;
    Some(Client::open(dir).expect("no se pudo abrir el cliente"))
}

#[test]
fn lee_el_cuerpo_del_novice() {
    let Some(cliente) = cliente() else {
        eprintln!("ROCHARGEN_CLIENTE no definida: prueba omitida");
        return;
    };

    let spr = Sprite::parse(&cliente.read(&format!("{CUERPO_NOVICE}.spr")).unwrap()).unwrap();
    let act = Act::parse(&cliente.read(&format!("{CUERPO_NOVICE}.act")).unwrap()).unwrap();

    eprintln!(
        "SPR {}.{}: {} con paleta, {} RGBA · ACT {}.{}: {} acciones",
        spr.version.0,
        spr.version.1,
        spr.indexed.len(),
        spr.rgba.len(),
        act.version.0,
        act.version.1,
        act.actions.len()
    );
    assert!(spr.frame_count() > 0);
    assert!(spr.image(0, None).is_some());
    // Un personaje tiene acciones de 8 en 8 (una por dirección).
    assert_eq!(act.actions.len() % 8, 0);
    assert!(
        act.motion(0, 0).is_some_and(|m| !m.anchors.is_empty()),
        "el cuerpo debe tener anclaje para la cabeza"
    );
}
