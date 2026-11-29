//! ROChargenRust — generador de imágenes de personajes de Ragnarok Online.
//!
//! Fase 0: solo la estructura del proyecto. Los lectores de formatos (F1),
//! la composición (F2), la salida (F3) y el servicio HTTP (F4) llegan después.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return;
    }

    println!(
        "{} {}: en desarrollo (fase 0). Usa --version.",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );
}
