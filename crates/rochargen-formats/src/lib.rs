//! Lectores de los formatos del cliente de Ragnarok Online.
//!
//! - [`grf`]: contenedores GRF (versión 0x200), con su cifrado y compresión.
//! - [`bmp`]: imágenes BMP (íconos de ítems), con el magenta transparente.
//! - [`vfs`]: el «cliente» completo: `DATA.INI`, varios GRF por prioridad y la
//!   carpeta `data/` suelta por encima, como hace el juego.
//! - [`spr`]: sprites (imágenes con paleta y RGBA).
//! - [`act`]: animaciones (acciones, fotogramas, capas y puntos de anclaje).
//! - [`pal`]: paletas de tinte (pelo y ropa).
//! - [`imf`]: orden de capas cuerpo/cabeza por fotograma.
//! - [`luatable`]: tablas de datos Lua del cliente (`.lub` en texto), sin ejecutar código.
//!
//! La librería no incluye ningún archivo del juego: lee los del cliente que le
//! indiques. Todos los lectores validan tamaños y cantidades antes de reservar
//! memoria, así que un archivo dañado devuelve un error en vez de colgarse.

pub mod act;
pub mod bmp;
pub mod des;
pub mod error;
pub mod grf;
pub mod imf;
pub mod luac;
pub mod luatable;
pub mod pal;
mod reader;
pub mod spr;
pub mod vfs;

pub use error::{Error, Result};
