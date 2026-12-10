//! Contenedores GRF (versiones 0x200 y 0x300).
//!
//! Estructura de la 0x200:
//! - Cabecera de 46 bytes: firma «Master of Magic» (15), clave (15), posición
//!   de la tabla (u32), semillas (u32), cantidad (u32) y versión (u32).
//! - Tabla de archivos en `posición + 46`: tamaño comprimido (u32), tamaño
//!   real (u32) y la tabla comprimida con zlib. Cada entrada: nombre terminado
//!   en cero (CP949), tamaño comprimido, tamaño alineado a 8, tamaño real
//!   (u32 cada uno), banderas (u8) y posición (u32).
//!
//! La 0x300 (clientes oficiales desde 2023, de más de 4 GB) es igual salvo
//! que las posiciones son de 64 bits:
//! - Cabecera: firma «Event Horizon», clave, posición de la tabla (u64),
//!   cantidad (u32) y versión (u32).
//! - La tabla empieza con 4 bytes reservados antes de sus dos tamaños.
//! - La posición de cada entrada es u64.
//! - Cada archivo está comprimido con zlib y, según sus banderas, cifrado
//!   (ver [`crate::des`]).
//!
//! Las rutas se buscan sin distinguir mayúsculas (ASCII) y aceptando `/` o
//! `\`, como hace el cliente.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use flate2::read::ZlibDecoder;

use crate::des;
use crate::error::{format_error, Error, Result};
use crate::reader::Reader;

/// Tamaño de la cabecera: las posiciones de la tabla y los archivos se cuentan desde aquí.
pub const HEADER_SIZE: u64 = 46;
const SIGNATURE: &[u8; 15] = b"Master of Magic";
/// Firma de los GRF 0x300.
const SIGNATURE_300: &[u8; 13] = b"Event Horizon";

/// La entrada es un archivo (sin esta bandera es una carpeta).
pub const FLAG_FILE: u8 = 0x01;
/// Cifrado mezclado.
pub const FLAG_MIXCRYPT: u8 = 0x02;
/// Cifrado solo de la cabecera (primeros 20 bloques).
pub const FLAG_DES: u8 = 0x04;

/// Tamaño máximo aceptado para la tabla o para un archivo (protege la memoria).
const MAX_SIZE: u32 = 256 * 1024 * 1024;

/// Archivos que se leen para saber si el contenido está cifrado.
pub const SAMPLE_ENTRIES: usize = 32;
/// Con menos archivos que estos no se hace la prueba (no hay muestra útil).
const SAMPLE_MIN_ENTRIES: usize = 4;
/// Tamaño máximo de cada archivo de la muestra (para abrir rápido).
pub const SAMPLE_MAX_SIZE: u32 = 4 * 1024 * 1024;

/// Cualquier origen de bytes con posición: un archivo o un búfer en memoria.
pub trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

/// Un archivo dentro del GRF.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Ruta tal como está en el GRF (convertida de CP949 a UTF-8).
    pub name: String,
    pub compressed_size: u32,
    pub aligned_size: u32,
    pub size: u32,
    pub flags: u8,
    /// Posición desde el final de la cabecera.
    pub offset: u64,
}

impl Entry {
    pub fn is_encrypted(&self) -> bool {
        self.flags & (FLAG_MIXCRYPT | FLAG_DES) != 0
    }
}

/// Un GRF abierto. Lee los archivos bajo demanda; se puede compartir entre hilos.
pub struct Grf {
    version: u32,
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
    skipped: usize,
    source: Mutex<Box<dyn Source>>,
}

/// Normaliza una ruta para buscarla: `\` como separador y minúsculas ASCII.
pub fn normalize(path: &str) -> String {
    path.replace('/', "\\").to_ascii_lowercase()
}

fn read_u32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn read_u64(b: &[u8], at: usize) -> u64 {
    u64::from(read_u32(b, at)) | u64::from(read_u32(b, at + 4)) << 32
}

impl Grf {
    /// Abre un GRF desde un archivo.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_source(Box::new(File::open(path)?))
    }

    /// Abre un GRF desde cualquier origen (por ejemplo, un búfer en memoria).
    pub fn from_source(mut source: Box<dyn Source>) -> Result<Self> {
        let total = source.seek(SeekFrom::End(0))?;
        source.seek(SeekFrom::Start(0))?;

        let mut header = [0u8; HEADER_SIZE as usize];
        source
            .read_exact(&mut header)
            .map_err(|_| format_error("GRF", "archivo demasiado corto para ser un GRF"))?;
        if &header[..15] != SIGNATURE && &header[..13] != SIGNATURE_300 {
            return Err(format_error("GRF", "firma inválida: no es un GRF"));
        }

        let version = read_u32(&header, 42);
        let (table_offset, reserved) = match version {
            0x200 => (u64::from(read_u32(&header, 30)), 0),
            0x300 => (read_u64(&header, 30), 4),
            _ => {
                return Err(Error::UnsupportedVersion {
                    format: "GRF",
                    version: format!("0x{version:x}"),
                })
            }
        };

        let table_pos = table_offset
            .checked_add(HEADER_SIZE + reserved)
            .filter(|p| p.saturating_add(8) <= total)
            .ok_or_else(|| format_error("GRF", "la tabla de archivos está fuera del archivo"))?;
        source.seek(SeekFrom::Start(table_pos))?;
        let mut sizes = [0u8; 8];
        source.read_exact(&mut sizes)?;
        let compressed = read_u32(&sizes, 0);
        let real = read_u32(&sizes, 4);
        if u64::from(compressed) > total - table_pos - 8 || real > MAX_SIZE {
            return Err(format_error("GRF", "tabla de archivos con tamaño inválido"));
        }

        let mut packed = vec![0u8; compressed as usize];
        source.read_exact(&mut packed)?;
        let table = inflate(&packed, real as usize, "GRF")?;

        let (entries, skipped) = parse_table(&table, total, version)?;
        let mut index = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            // Si una ruta se repite, gana la primera, como en el cliente.
            index.entry(normalize(&entry.name)).or_insert(i);
        }

        Ok(Self {
            version,
            entries,
            index,
            skipped,
            source: Mutex::new(source),
        })
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    /// Archivos del GRF (sin carpetas).
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Entradas descartadas por tener una posición fuera del archivo.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    pub fn find(&self, path: &str) -> Option<&Entry> {
        self.index.get(&normalize(path)).map(|&i| &self.entries[i])
    }

    /// ¿El contenido está cifrado con un método que no es el de Gravity? Lee
    /// una muestra de hasta [`SAMPLE_ENTRIES`] archivos repartidos por todo el
    /// GRF (de hasta [`SAMPLE_MAX_SIZE`]): si la mayoría no se descomprime, el
    /// GRF no se puede usar aunque su lista de archivos se lea bien. Así se
    /// detectan cifrados que no dejan marca (patchers, protecciones).
    pub fn content_unreadable(&self) -> bool {
        let candidates: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.size > 0 && e.aligned_size <= SAMPLE_MAX_SIZE)
            .collect();
        if candidates.len() < SAMPLE_MIN_ENTRIES {
            return false;
        }
        let n = candidates.len().min(SAMPLE_ENTRIES);
        let failed = (0..n)
            .map(|i| candidates[i * candidates.len() / n])
            .filter(|e| self.read_entry(e).is_err())
            .count();
        failed * 2 > n
    }

    /// Lee y descomprime un archivo por su ruta.
    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let entry = self
            .find(path)
            .ok_or_else(|| Error::NotFound(path.to_string()))?;
        self.read_entry(entry)
    }

    /// Lee y descomprime una entrada.
    pub fn read_entry(&self, entry: &Entry) -> Result<Vec<u8>> {
        if entry.compressed_size > entry.aligned_size
            || entry.aligned_size > MAX_SIZE
            || entry.size > MAX_SIZE
        {
            return Err(format_error(
                "GRF",
                format!("tamaños inválidos en «{}»", entry.name),
            ));
        }

        let mut buf = vec![0u8; entry.aligned_size as usize];
        {
            let mut source = self
                .source
                .lock()
                .map_err(|_| format_error("GRF", "acceso al archivo bloqueado"))?;
            source.seek(SeekFrom::Start(entry.offset + HEADER_SIZE))?;
            source.read_exact(&mut buf)?;
        }

        if entry.flags & FLAG_MIXCRYPT != 0 {
            des::decode_mixed(&mut buf, entry.compressed_size);
        } else if entry.flags & FLAG_DES != 0 {
            des::decode_header(&mut buf);
        }

        let data = &buf[..entry.compressed_size as usize];
        if entry.compressed_size == entry.size && !looks_like_zlib(data) {
            return Ok(data.to_vec());
        }
        inflate(data, entry.size as usize, "GRF")
    }
}

fn looks_like_zlib(data: &[u8]) -> bool {
    data.len() >= 2
        && data[0] & 0x0f == 8
        && (u16::from(data[0]) << 8 | u16::from(data[1])) % 31 == 0
}

/// Descomprime zlib exigiendo el tamaño exacto (y sin pasarse de él).
pub(crate) fn inflate(data: &[u8], expected: usize, format: &'static str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    ZlibDecoder::new(data)
        .take(expected as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format_error(format, format!("no se pudo descomprimir: {e}")))?;
    if out.len() != expected {
        return Err(format_error(
            format,
            format!(
                "tamaño descomprimido {} distinto del esperado {expected}",
                out.len()
            ),
        ));
    }
    Ok(out)
}

fn parse_table(table: &[u8], total: u64, version: u32) -> Result<(Vec<Entry>, usize)> {
    let mut r = Reader::new(table, "GRF");
    let mut entries = Vec::new();
    let mut skipped = 0;

    while !r.is_empty() {
        let raw_name = r.cstring()?;
        let compressed_size = r.u32()?;
        let aligned_size = r.u32()?;
        let size = r.u32()?;
        let flags = r.u8()?;
        let offset = if version == 0x300 {
            u64::from(r.u32()?) | u64::from(r.u32()?) << 32
        } else {
            u64::from(r.u32()?)
        };

        if flags & FLAG_FILE == 0 {
            continue;
        }
        if offset
            .checked_add(HEADER_SIZE + u64::from(aligned_size))
            .is_none_or(|fin| fin > total)
        {
            skipped += 1;
            continue;
        }

        let (name, _, _) = encoding_rs::EUC_KR.decode(raw_name);
        entries.push(Entry {
            name: name.into_owned(),
            compressed_size,
            aligned_size,
            size,
            flags,
            offset,
        });
    }

    Ok((entries, skipped))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::{Cursor, Write};

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    /// Arma un GRF 0x200 en memoria. `files`: (ruta en UTF-8, contenido, banderas de cifrado).
    pub(crate) fn build_grf(files: &[(&str, &[u8], u8)]) -> Vec<u8> {
        build_grf_version(files, 0x200)
    }

    /// Arma un GRF 0x200 o 0x300 en memoria.
    pub(crate) fn build_grf_version(files: &[(&str, &[u8], u8)], version: u32) -> Vec<u8> {
        let mut body = Vec::new();
        let mut table = Vec::new();

        for (name, content, crypt) in files {
            let packed = zlib(content);
            let compressed = packed.len() as u32;
            let aligned = (compressed + 7) & !7;
            let mut stored = packed.clone();
            stored.resize(aligned as usize, 0);
            if crypt & FLAG_MIXCRYPT != 0 {
                des::encode_mixed(&mut stored, compressed);
            } else if crypt & FLAG_DES != 0 {
                des::decode_header(&mut stored); // cifrar = descifrar
            }

            let offset = body.len() as u64;
            body.extend_from_slice(&stored);

            let (encoded, _, _) = encoding_rs::EUC_KR.encode(name);
            table.extend_from_slice(&encoded);
            table.push(0);
            for v in [compressed, aligned, content.len() as u32] {
                table.extend_from_slice(&v.to_le_bytes());
            }
            table.push(FLAG_FILE | crypt);
            if version == 0x300 {
                table.extend_from_slice(&offset.to_le_bytes());
            } else {
                table.extend_from_slice(&(offset as u32).to_le_bytes());
            }
        }

        let packed_table = zlib(&table);
        let mut out = Vec::new();
        if version == 0x300 {
            out.extend_from_slice(b"Event Horizon\0c\0");
            out.extend_from_slice(&[0u8; 14]);
            out.extend_from_slice(&(body.len() as u64).to_le_bytes()); // posición de la tabla
            out.extend_from_slice(&(files.len() as u32).to_le_bytes());
        } else {
            out.extend_from_slice(SIGNATURE);
            out.extend_from_slice(&[0u8; 15]);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes()); // posición de la tabla
            out.extend_from_slice(&0u32.to_le_bytes()); // semillas
            out.extend_from_slice(&(files.len() as u32 + 7).to_le_bytes());
        }
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&body);
        if version == 0x300 {
            out.extend_from_slice(&0u32.to_le_bytes()); // reservado
        }
        out.extend_from_slice(&(packed_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&(table.len() as u32).to_le_bytes());
        out.extend_from_slice(&packed_table);
        out
    }

    fn pseudoaleatorio(n: usize) -> Vec<u8> {
        (0..n as u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect()
    }

    #[test]
    fn lee_archivos_en_claro_y_cifrados() {
        let simple = b"hola grf".to_vec();
        let mezclado = pseudoaleatorio(5000);
        let cabecera = pseudoaleatorio(900);
        let grf_bytes = build_grf(&[
            ("data\\texto.txt", &simple, 0),
            (
                "data\\sprite\\인간족\\몸통\\남\\초보자_남.spr",
                &mezclado,
                FLAG_MIXCRYPT,
            ),
            ("data\\cabecera.bin", &cabecera, FLAG_DES),
        ]);

        let grf = Grf::from_source(Box::new(Cursor::new(grf_bytes))).unwrap();
        assert_eq!(grf.version(), 0x200);
        assert_eq!(grf.entries().len(), 3);
        assert_eq!(grf.read("data\\texto.txt").unwrap(), simple);
        // Búsqueda sin distinguir mayúsculas y con la otra barra.
        assert_eq!(grf.read("DATA/Texto.TXT").unwrap(), simple);
        assert_eq!(
            grf.read("data/sprite/인간족/몸통/남/초보자_남.spr")
                .unwrap(),
            mezclado
        );
        assert_eq!(grf.read("data\\cabecera.bin").unwrap(), cabecera);
        assert!(matches!(
            grf.read("data\\no-existe"),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn lee_un_grf_0x300() {
        let simple = b"hola event horizon".to_vec();
        let mezclado = pseudoaleatorio(3000);
        let grf_bytes = build_grf_version(
            &[
                ("data\\texto.txt", &simple, 0),
                ("data\\mezclado.bin", &mezclado, FLAG_MIXCRYPT),
            ],
            0x300,
        );
        assert_eq!(&grf_bytes[..13], b"Event Horizon");
        let grf = Grf::from_source(Box::new(Cursor::new(grf_bytes))).unwrap();
        assert_eq!(grf.version(), 0x300);
        assert_eq!(grf.entries().len(), 2);
        assert_eq!(grf.read("data/texto.txt").unwrap(), simple);
        assert_eq!(grf.read("data\\mezclado.bin").unwrap(), mezclado);
    }

    #[test]
    fn rechaza_versiones_desconocidas() {
        let mut datos = build_grf(&[("data\\a.txt", b"abc", 0)]);
        datos[42..46].copy_from_slice(&0x103u32.to_le_bytes());
        assert!(matches!(
            Grf::from_source(Box::new(Cursor::new(datos))),
            Err(Error::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn rechaza_lo_que_no_es_un_grf() {
        let r = Grf::from_source(Box::new(Cursor::new(b"esto no es un grf".to_vec())));
        assert!(r.is_err());
    }

    #[test]
    fn no_se_cae_con_bytes_al_azar() {
        let mut semilla = 12345u32;
        for base in [
            build_grf(&[("data\\a.txt", b"abc", 0)]),
            build_grf_version(&[("data\\a.txt", b"abc", 0)], 0x300),
        ] {
            for _ in 0..300 {
                let mut datos = base.clone();
                for _ in 0..8 {
                    semilla = semilla.wrapping_mul(1103515245).wrapping_add(12345);
                    let pos = (semilla as usize) % datos.len();
                    datos[pos] = (semilla >> 16) as u8;
                }
                if let Ok(grf) = Grf::from_source(Box::new(Cursor::new(datos))) {
                    for e in grf.entries().to_vec() {
                        let _ = grf.read_entry(&e);
                    }
                }
            }
        }
    }
}
