//! Composición de personajes de Ragnarok Online a partir del cliente.
//!
//! ```no_run
//! use rochargen_formats::vfs::Client;
//! use rochargen_render::{Appearance, Chargen, Sex};
//!
//! let chargen = Chargen::new(Client::open("/ruta/al/cliente")?)?;
//! let imagen = chargen.render(&Appearance {
//!     job: 4008,           // Lord Knight
//!     sex: Sex::Male,
//!     hair_style: 5,
//!     hair_color: 3,
//!     head_top: 706,       // ID de vista del accesorio
//!     weapon: 2,           // ID de vista del arma (espada)
//!     shield: 1,           // Guard
//!     ..Appearance::default()
//! })?;
//! # Ok::<(), rochargen_formats::Error>(())
//! ```

pub mod compose;
pub mod jobs;
pub mod output;
pub mod tables;

pub use compose::{
    action, Animation, Appearance, Canvas, Chargen, MobMotion, Sex, DEFAULT_PART_CACHE,
};
pub use rochargen_formats::spr::Image;
