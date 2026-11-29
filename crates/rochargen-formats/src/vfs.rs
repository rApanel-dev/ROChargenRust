//! El cliente completo: varios GRF por prioridad y la carpeta `data/` suelta.
//!
//! Como el juego, busca primero en la carpeta `data/` junto al `DATA.INI` y
//! luego en los GRF en el orden de la sección `[Data]` (0 = mayor prioridad).

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::grf::{normalize, Grf};

/// Un cliente de Ragnarok Online abierto en modo solo lectura.
pub struct Client {
    /// Carpeta que contiene `data/` suelta, si existe.
    loose_root: Option<PathBuf>,
    grfs: Vec<(String, Grf)>,
}

/// Lee la sección `[Data]` de un `DATA.INI` y devuelve los GRF por prioridad.
pub fn parse_data_ini(text: &str) -> Vec<String> {
    let mut in_data = false;
    let mut found: Vec<(u32, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_data = line.eq_ignore_ascii_case("[data]");
            continue;
        }
        if !in_data || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if let Ok(n) = key.trim().parse::<u32>() {
                let value = value.trim();
                if !value.is_empty() {
                    found.push((n, value.to_string()));
                }
            }
        }
    }
    found.sort_by_key(|(n, _)| *n);
    found.into_iter().map(|(_, v)| v).collect()
}

/// Valida una ruta pedida al cliente: relativa, sin `..` ni unidades.
/// Devuelve la ruta normalizada para buscar en los GRF.
pub fn sanitize(path: &str) -> Result<String> {
    let norm = normalize(path.trim());
    let bad = norm.is_empty()
        || norm.starts_with('\\')
        || norm.contains(':')
        || norm.contains('\0')
        || norm
            .split('\\')
            .any(|c| c == ".." || c == "." || c.is_empty());
    if bad {
        return Err(Error::InvalidPath(path.to_string()));
    }
    Ok(norm)
}

fn find_case_insensitive(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|f| f.to_str())
                .is_some_and(|f| f.eq_ignore_ascii_case(name))
        })
}

impl Client {
    /// Abre el cliente de una carpeta con `DATA.INI` y sus GRF.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let ini = find_case_insensitive(dir, "DATA.INI")
            .ok_or_else(|| Error::NotFound(format!("{}/DATA.INI", dir.display())))?;
        let text = fs::read(&ini)?;
        let names = parse_data_ini(&String::from_utf8_lossy(&text));

        let mut grfs = Vec::with_capacity(names.len());
        for name in names {
            let path = find_case_insensitive(dir, &name).unwrap_or_else(|| dir.join(&name));
            grfs.push((name, Grf::open(&path)?));
        }

        let loose_root = dir.join("data").is_dir().then(|| dir.to_path_buf());
        Ok(Self { loose_root, grfs })
    }

    /// Arma un cliente con GRF ya abiertos (por prioridad) y, opcionalmente,
    /// una carpeta que contiene `data/` suelta.
    pub fn from_grfs(grfs: Vec<(String, Grf)>, loose_root: Option<PathBuf>) -> Self {
        Self { loose_root, grfs }
    }

    /// Los GRF del cliente, en orden de prioridad.
    pub fn grfs(&self) -> &[(String, Grf)] {
        &self.grfs
    }

    /// ¿Hay carpeta `data/` suelta?
    pub fn has_loose_data(&self) -> bool {
        self.loose_root.is_some()
    }

    /// Lee un archivo del cliente, respetando la prioridad.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let norm = sanitize(path)?;

        if let Some(root) = &self.loose_root {
            let loose = root.join(path.trim().replace('\\', "/"));
            if loose.is_file() {
                return Ok(fs::read(loose)?);
            }
        }

        for (_, grf) in &self.grfs {
            if let Some(entry) = grf.find(&norm) {
                return grf.read_entry(entry);
            }
        }
        Err(Error::NotFound(path.to_string()))
    }

    /// ¿Existe el archivo en el cliente?
    pub fn exists(&self, path: &str) -> bool {
        let Ok(norm) = sanitize(path) else {
            return false;
        };
        if let Some(root) = &self.loose_root {
            if root.join(path.trim().replace('\\', "/")).is_file() {
                return true;
            }
        }
        self.grfs.iter().any(|(_, g)| g.find(&norm).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grf::tests::build_grf;
    use std::io::Cursor;

    #[test]
    fn data_ini_por_prioridad() {
        let ini = "[Data]\n2=data.grf\n0=rohdata.grf\n; comentario\n1=pal.grf\n[Otra]\n9=no.grf\n";
        assert_eq!(parse_data_ini(ini), ["rohdata.grf", "pal.grf", "data.grf"]);
    }

    #[test]
    fn rutas_peligrosas_rechazadas() {
        for mala in [
            "",
            "..\\etc\\passwd",
            "data/../../x",
            "C:\\Windows",
            "\\abs",
            "data\\\\doble",
            "data\\.\\x",
        ] {
            assert!(sanitize(mala).is_err(), "debió rechazar «{mala}»");
        }
        assert_eq!(
            sanitize("Data/Sprite/x.SPR").unwrap(),
            "data\\sprite\\x.spr"
        );
    }

    #[test]
    fn gana_el_grf_de_mayor_prioridad() {
        let alto = Grf::from_source(Box::new(Cursor::new(build_grf(&[(
            "data\\a.txt",
            b"propio",
            0,
        )]))))
        .unwrap();
        let bajo = Grf::from_source(Box::new(Cursor::new(build_grf(&[
            ("data\\a.txt", b"original", 0),
            ("data\\b.txt", b"solo abajo", 0),
        ]))))
        .unwrap();
        let cliente = Client::from_grfs(
            vec![("alto.grf".into(), alto), ("bajo.grf".into(), bajo)],
            None,
        );
        assert_eq!(cliente.read("data\\a.txt").unwrap(), b"propio");
        assert_eq!(cliente.read("data\\b.txt").unwrap(), b"solo abajo");
        assert!(cliente.exists("DATA/B.TXT"));
        assert!(!cliente.exists("data\\c.txt"));
    }
}
