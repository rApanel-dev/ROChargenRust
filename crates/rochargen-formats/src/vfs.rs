//! El cliente completo: varios GRF por prioridad y la carpeta `data/` suelta.
//!
//! Como el juego, busca primero en la carpeta `data/` junto al `DATA.INI` y
//! luego en los GRF en el orden de la sección `[Data]` (0 = mayor prioridad).
//!
//! La carpeta `data/` se indexa al abrir el cliente **sin distinguir
//! mayúsculas**, como en Windows: `LuaFiles514\Lua Files` y
//! `luafiles514\lua files` son la misma ruta. Los nombres que no son UTF-8 se
//! leen como CP949 (coreano). No se siguen enlaces simbólicos. Si se agregan
//! archivos sueltos, hay que volver a abrir el cliente (reiniciar el servicio).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::grf::{normalize, Grf};

/// Un cliente de Ragnarok Online abierto en modo solo lectura.
pub struct Client {
    /// Archivos de la carpeta `data/` suelta: ruta normalizada → archivo.
    loose: HashMap<String, PathBuf>,
    has_loose: bool,
    grfs: Vec<(String, Grf)>,
    /// Paralelo a `grfs`: ¿está cifrado con una clave propia? (ver
    /// [`ENCRYPTION_MARK`] y [`Grf::content_unreadable`]).
    encrypted: Vec<bool>,
}

/// Archivo que agrega GRF Editor al cifrar un GRF con una clave propia. Ese
/// cifrado no es el DES del cliente de Gravity: la lista de archivos se lee,
/// pero el contenido no se puede descomprimir. Un GRF con esta marca se omite
/// al leer (no tapa a los de menor prioridad) y se informa como cifrado.
/// Otros programas cifran sin dejar marca: esos se detectan por el contenido
/// ([`Grf::content_unreadable`]) y se tratan igual.
pub const ENCRYPTION_MARK: &str = "__encryption.info";

/// Máximo de archivos sueltos que se indexan.
const MAX_LOOSE_FILES: usize = 1_000_000;
/// Profundidad máxima de carpetas dentro de `data/`.
const MAX_LOOSE_DEPTH: usize = 32;

/// Nombre de un archivo del disco: UTF-8 o, si no lo es, CP949.
fn file_name(name: &std::ffi::OsStr) -> String {
    match name.to_str() {
        Some(s) => s.to_string(),
        None => {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                encoding_rs::EUC_KR.decode(name.as_bytes()).0.into_owned()
            }
            #[cfg(not(unix))]
            {
                name.to_string_lossy().into_owned()
            }
        }
    }
}

/// Indexa `<raíz>/data` sin distinguir mayúsculas.
fn index_loose(root: &Path) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    let Some(data) = find_case_insensitive(root, "data") else {
        return out;
    };
    let mut pending = vec![(data, String::from("data"), 0usize)];
    while let Some((dir, prefix, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            let name = format!("{prefix}\\{}", file_name(&e.file_name()));
            if meta.is_dir() && depth < MAX_LOOSE_DEPTH {
                pending.push((e.path(), name, depth + 1));
            } else if meta.is_file() && out.len() < MAX_LOOSE_FILES {
                // Si dos archivos difieren solo en mayúsculas, gana el primero.
                out.entry(normalize(&name)).or_insert_with(|| e.path());
            }
        }
    }
    out
}

/// GRF que se usan, en este orden, cuando la carpeta no tiene `DATA.INI`.
pub const DEFAULT_GRFS: [&str; 2] = ["rdata.grf", "data.grf"];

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
    /// Abre el cliente de una carpeta con sus GRF. El orden sale del
    /// `DATA.INI`; si no hay (los clientes oficiales no lo traen), se usan los
    /// GRF estándar que existan: `rdata.grf` y después `data.grf`.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let names = match find_case_insensitive(dir, "DATA.INI") {
            Some(ini) => parse_data_ini(&String::from_utf8_lossy(&fs::read(&ini)?)),
            None => {
                let names: Vec<String> = DEFAULT_GRFS
                    .iter()
                    .filter(|n| find_case_insensitive(dir, n).is_some())
                    .map(|n| n.to_string())
                    .collect();
                if names.is_empty() {
                    return Err(Error::NotFound(format!(
                        "{}: ni DATA.INI ni data.grf",
                        dir.display()
                    )));
                }
                names
            }
        };

        let mut grfs = Vec::with_capacity(names.len());
        for name in names {
            let path = find_case_insensitive(dir, &name).unwrap_or_else(|| dir.join(&name));
            grfs.push((name, Grf::open(&path)?));
        }

        let client = Self::from_grfs(grfs, Some(dir.to_path_buf()));
        if !client.has_loose && !client.grfs.is_empty() && client.encrypted.iter().all(|&e| e) {
            return Err(Error::NotFound(format!(
                "{}: todos los GRF están cifrados con una clave propia ({}): sube las copias descifradas",
                dir.display(),
                client.encrypted_grfs().join(", ")
            )));
        }
        Ok(client)
    }

    /// Arma un cliente con GRF ya abiertos (por prioridad) y, opcionalmente,
    /// una carpeta que contiene `data/` suelta.
    pub fn from_grfs(grfs: Vec<(String, Grf)>, loose_root: Option<PathBuf>) -> Self {
        let has_loose = loose_root
            .as_deref()
            .and_then(|r| find_case_insensitive(r, "data"))
            .is_some_and(|d| d.is_dir());
        let loose = match &loose_root {
            Some(root) if has_loose => index_loose(root),
            _ => HashMap::new(),
        };
        let encrypted = grfs
            .iter()
            .map(|(_, g)| g.find(ENCRYPTION_MARK).is_some() || g.content_unreadable())
            .collect();
        Self {
            loose,
            has_loose,
            grfs,
            encrypted,
        }
    }

    /// ¿El GRF número `i` (en orden de prioridad) está cifrado con una clave propia?
    pub fn is_encrypted(&self, i: usize) -> bool {
        self.encrypted.get(i).copied().unwrap_or(false)
    }

    /// Nombres de los GRF cifrados con una clave propia, que se omiten al leer.
    pub fn encrypted_grfs(&self) -> Vec<&str> {
        self.grfs
            .iter()
            .zip(&self.encrypted)
            .filter(|(_, &e)| e)
            .map(|((n, _), _)| n.as_str())
            .collect()
    }

    /// Los GRF que se pueden leer, en orden de prioridad.
    fn readable(&self) -> impl Iterator<Item = &Grf> {
        self.grfs
            .iter()
            .zip(&self.encrypted)
            .filter(|(_, &e)| !e)
            .map(|((_, g), _)| g)
    }

    /// Cantidad de archivos sueltos indexados en `data/`.
    pub fn loose_files(&self) -> usize {
        self.loose.len()
    }

    /// Los GRF del cliente, en orden de prioridad.
    pub fn grfs(&self) -> &[(String, Grf)] {
        &self.grfs
    }

    /// ¿Hay carpeta `data/` suelta?
    pub fn has_loose_data(&self) -> bool {
        self.has_loose
    }

    /// Lee un archivo del cliente, respetando la prioridad.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let norm = sanitize(path)?;

        if let Some(file) = self.loose.get(&norm) {
            return Ok(fs::read(file)?);
        }

        for grf in self.readable() {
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
        if self.loose.contains_key(&norm) {
            return true;
        }
        self.readable().any(|g| g.find(&norm).is_some())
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

    #[test]
    fn un_grf_cifrado_con_clave_propia_se_omite() {
        // Como GRF Editor: la tabla se lee, el contenido no (aquí, basura).
        let cifrado = Grf::from_source(Box::new(Cursor::new(build_grf(&[
            ("data\\a.txt", b"ilegible", 0),
            (ENCRYPTION_MARK, b"\x01\x02\x03\x04", 0),
        ]))))
        .unwrap();
        let normal = Grf::from_source(Box::new(Cursor::new(build_grf(&[(
            "data\\a.txt",
            b"original",
            0,
        )]))))
        .unwrap();
        let cliente = Client::from_grfs(
            vec![("parche.grf".into(), cifrado), ("data.grf".into(), normal)],
            None,
        );
        assert!(cliente.is_encrypted(0));
        assert!(!cliente.is_encrypted(1));
        assert_eq!(cliente.encrypted_grfs(), ["parche.grf"]);
        assert_eq!(cliente.grfs().len(), 2, "se sigue informando");
        assert_eq!(
            cliente.read("data\\a.txt").unwrap(),
            b"original",
            "no tapa al de abajo"
        );
        assert!(!cliente.exists(ENCRYPTION_MARK));
    }

    #[test]
    fn un_grf_cifrado_sin_marca_se_detecta_por_el_contenido() {
        // Cifrado de otro programa: sin `__encryption.info` y con el
        // contenido revuelto (no se descomprime nada).
        let archivos: Vec<(String, Vec<u8>)> = (0..10)
            .map(|i| {
                (
                    format!("data\\f{i}.txt"),
                    format!("contenido {i}").into_bytes(),
                )
            })
            .collect();
        let lista: Vec<(&str, &[u8], u8)> = archivos
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_slice(), 0))
            .collect();
        let mut bytes = build_grf(&lista);
        let tabla = u32::from_le_bytes(bytes[30..34].try_into().unwrap()) as usize;
        for b in &mut bytes[46..46 + tabla] {
            *b ^= 0x5a;
        }
        let revuelto = Grf::from_source(Box::new(Cursor::new(bytes))).unwrap();
        assert!(revuelto.content_unreadable());

        let sano = Grf::from_source(Box::new(Cursor::new(build_grf(&lista)))).unwrap();
        assert!(!sano.content_unreadable());

        let cliente = Client::from_grfs(
            vec![("rohdata.grf".into(), revuelto), ("data.grf".into(), sano)],
            None,
        );
        assert_eq!(cliente.encrypted_grfs(), ["rohdata.grf"]);
        assert_eq!(cliente.read("data\\f3.txt").unwrap(), b"contenido 3");
    }

    #[test]
    fn pocos_archivos_malos_no_marcan_el_grf() {
        let archivos: Vec<(String, Vec<u8>)> = (0..10)
            .map(|i| (format!("data\\f{i}.txt"), vec![b'a' + i as u8; 64]))
            .collect();
        let lista: Vec<(&str, &[u8], u8)> = archivos
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_slice(), 0))
            .collect();
        let mut bytes = build_grf(&lista);
        bytes[46] ^= 0xff; // solo el primero queda ilegible
        let grf = Grf::from_source(Box::new(Cursor::new(bytes))).unwrap();
        assert!(grf.read("data\\f0.txt").is_err());
        assert!(!grf.content_unreadable());
    }

    #[test]
    fn solo_grf_cifrados_da_un_error_claro() {
        let dir =
            std::env::temp_dir().join(format!("rochargen-vfs-cifrado-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("data.grf"),
            build_grf(&[("data\\a.txt", b"x", 0), (ENCRYPTION_MARK, b"x", 0)]),
        )
        .unwrap();
        let err = Client::open(&dir).err().expect("debió fallar").to_string();
        assert!(
            err.contains("cifrados") && err.contains("data.grf"),
            "{err}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_carpeta_data_no_distingue_mayusculas() {
        let dir = std::env::temp_dir().join(format!("rochargen-vfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let sub = dir.join("Data").join("LuaFiles514").join("Lua Files");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("AccName.lub"), b"suelto").unwrap();
        fs::write(dir.join("DATA.INI"), "[Data]\n").unwrap();

        let c = Client::open(&dir).unwrap();
        assert!(c.has_loose_data());
        assert_eq!(c.loose_files(), 1);
        let ruta = "data\\luafiles514\\lua files\\accname.lub";
        assert!(c.exists(ruta));
        assert_eq!(c.read(ruta).unwrap(), b"suelto");
        assert!(c.read("data\\..\\DATA.INI").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sin_data_ini_usa_los_grf_estandar() {
        let dir =
            std::env::temp_dir().join(format!("rochargen-vfs-oficial-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(Client::open(&dir).is_err(), "carpeta vacía: error claro");

        fs::write(
            dir.join("Data.GRF"),
            crate::grf::tests::build_grf_version(&[("data\\a.txt", b"oficial", 0)], 0x300),
        )
        .unwrap();
        fs::write(
            dir.join("rdata.grf"),
            build_grf(&[("data\\a.txt", b"rdata", 0)]),
        )
        .unwrap();
        let c = Client::open(&dir).unwrap();
        assert_eq!(c.grfs().len(), 2);
        assert_eq!(c.read("data\\a.txt").unwrap(), b"rdata", "rdata.grf manda");
        let _ = fs::remove_dir_all(&dir);
    }
}
