//! Errores de los lectores.

/// Error al leer un archivo del cliente.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("error de lectura: {0}")]
    Io(#[from] std::io::Error),

    #[error("{format}: formato inválido: {detail}")]
    Format {
        format: &'static str,
        detail: String,
    },

    #[error("{format}: versión no soportada: {version}")]
    UnsupportedVersion {
        format: &'static str,
        version: String,
    },

    #[error("{format}: datos truncados en la posición {position} (faltan {needed} bytes)")]
    Truncated {
        format: &'static str,
        position: usize,
        needed: usize,
    },

    #[error("archivo no encontrado en el cliente: {0}")]
    NotFound(String),

    #[error("ruta no permitida: {0}")]
    InvalidPath(String),
}

/// Resultado de los lectores.
pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn format_error(format: &'static str, detail: impl Into<String>) -> Error {
    Error::Format {
        format,
        detail: detail.into(),
    }
}
