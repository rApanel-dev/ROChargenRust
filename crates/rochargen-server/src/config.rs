//! Configuración del servicio: un archivo TOML opcional y variables de
//! entorno `ROCHARGEN_*`, que mandan sobre el archivo.
//!
//! ```toml
//! cliente = "cliente"   # carpeta con DATA.INI; relativa = junto a este archivo
//! escuchar = "127.0.0.1:8095"
//! cache_mb = 64
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Configuración del servicio.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Carpeta del cliente de Ragnarok Online (la que tiene `DATA.INI`).
    pub cliente: PathBuf,
    /// Dirección y puerto donde escucha. Por defecto, solo local.
    pub escuchar: String,
    /// Memoria para guardar imágenes ya generadas, en MB (0 = sin caché).
    pub cache_mb: usize,
    /// Partes de personajes ya leídas que se guardan en memoria.
    pub cache_partes: usize,
    /// Dibujos simultáneos (0 = uno por núcleo).
    pub hilos: usize,
    /// Tiempo máximo por petición, en segundos.
    pub tiempo_max_s: u64,
    /// Escala máxima que se acepta.
    pub max_escala: u32,
    /// Lado máximo de un lienzo fijo, en píxeles.
    pub max_lado: u32,
    /// Cuánto puede guardar el navegador una imagen (`Cache-Control`), en segundos.
    pub cache_navegador_s: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cliente: PathBuf::new(),
            escuchar: "127.0.0.1:8095".into(),
            cache_mb: 64,
            cache_partes: rochargen_render::DEFAULT_PART_CACHE,
            hilos: 0,
            tiempo_max_s: 10,
            max_escala: 4,
            max_lado: 512,
            cache_navegador_s: 86_400,
        }
    }
}

impl Config {
    /// Lee el archivo (si se indica), aplica las variables de entorno y valida.
    pub fn load(path: Option<&Path>) -> Result<Self, String> {
        let mut cfg = match path {
            Some(p) => {
                let text = std::fs::read_to_string(p)
                    .map_err(|e| format!("no se pudo leer {}: {e}", p.display()))?;
                Self::from_toml(&text).map_err(|e| format!("{}: {e}", p.display()))?
            }
            None => Self::default(),
        };
        cfg.apply_env(|k| std::env::var(k).ok())?;
        if let Some(p) = path {
            cfg.resolve_relative(p);
        }
        cfg.validate()?;
        Ok(cfg)
    }

    /// Una ruta relativa en `cliente` se toma desde la carpeta del archivo de
    /// configuración: `cliente = "cliente"` en `/srv/rochargen/rochargen.toml`
    /// es `/srv/rochargen/cliente`. Así cada carpeta de instancia es completa.
    pub fn resolve_relative(&mut self, config_file: &Path) {
        if self.cliente.as_os_str().is_empty() || self.cliente.is_absolute() {
            return;
        }
        if let Some(dir) = config_file.parent() {
            self.cliente = dir.join(&self.cliente);
        }
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.message().to_string())
    }

    /// Aplica las variables `ROCHARGEN_*` que existan.
    pub fn apply_env(&mut self, get: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        fn num<T: std::str::FromStr>(name: &str, v: &str) -> Result<T, String> {
            v.trim()
                .parse()
                .map_err(|_| format!("{name}: «{v}» no es un número válido"))
        }
        if let Some(v) = get("ROCHARGEN_CLIENTE") {
            self.cliente = PathBuf::from(v);
        }
        if let Some(v) = get("ROCHARGEN_ESCUCHAR") {
            self.escuchar = v;
        }
        if let Some(v) = get("ROCHARGEN_CACHE_MB") {
            self.cache_mb = num("ROCHARGEN_CACHE_MB", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_CACHE_PARTES") {
            self.cache_partes = num("ROCHARGEN_CACHE_PARTES", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_HILOS") {
            self.hilos = num("ROCHARGEN_HILOS", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_TIEMPO_MAX_S") {
            self.tiempo_max_s = num("ROCHARGEN_TIEMPO_MAX_S", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_MAX_ESCALA") {
            self.max_escala = num("ROCHARGEN_MAX_ESCALA", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_MAX_LADO") {
            self.max_lado = num("ROCHARGEN_MAX_LADO", &v)?;
        }
        if let Some(v) = get("ROCHARGEN_CACHE_NAVEGADOR_S") {
            self.cache_navegador_s = num("ROCHARGEN_CACHE_NAVEGADOR_S", &v)?;
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.cliente.as_os_str().is_empty() {
            return Err(
                "falta «cliente»: la carpeta del cliente con DATA.INI (o ROCHARGEN_CLIENTE)".into(),
            );
        }
        if self.escuchar.trim().is_empty() {
            return Err("«escuchar» está vacío".into());
        }
        if !(1..=rochargen_render::output::MAX_SCALE).contains(&self.max_escala) {
            return Err(format!(
                "«max_escala» debe ir de 1 a {}",
                rochargen_render::output::MAX_SCALE
            ));
        }
        if !(16..=rochargen_render::Canvas::MAX_SIDE).contains(&self.max_lado) {
            return Err(format!(
                "«max_lado» debe ir de 16 a {}",
                rochargen_render::Canvas::MAX_SIDE
            ));
        }
        if !(1..=120).contains(&self.tiempo_max_s) {
            return Err("«tiempo_max_s» debe ir de 1 a 120".into());
        }
        if self.cache_mb > 16_384 {
            return Err("«cache_mb» no puede pasar de 16384".into());
        }
        Ok(())
    }

    /// Dibujos simultáneos efectivos.
    pub fn threads(&self) -> usize {
        if self.hilos > 0 {
            self.hilos
        } else {
            std::thread::available_parallelism().map_or(2, usize::from)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archivo_variables_y_validacion() {
        let mut c = Config::from_toml(
            "cliente = \"/cliente\"\nescuchar = \"0.0.0.0:9000\"\ncache_mb = 8\n",
        )
        .unwrap();
        assert_eq!(c.escuchar, "0.0.0.0:9000");
        assert_eq!(c.max_escala, 4, "lo que no se indica queda por defecto");
        c.apply_env(|k| (k == "ROCHARGEN_CACHE_MB").then(|| "32".into()))
            .unwrap();
        assert_eq!(c.cache_mb, 32, "la variable manda sobre el archivo");
        c.validate().unwrap();

        assert!(
            Config::from_toml("clinete = \"/x\"").is_err(),
            "clave mal escrita"
        );
        assert!(Config::default().validate().is_err(), "falta el cliente");
        let mut c = Config {
            cliente: "/c".into(),
            ..Config::default()
        };
        assert!(c
            .apply_env(|k| (k == "ROCHARGEN_HILOS").then(|| "muchos".into()))
            .is_err());
        c.max_escala = 9;
        assert!(c.validate().is_err());
    }

    #[test]
    fn cliente_relativo_a_la_carpeta_del_archivo() {
        let conf = Path::new("/srv/rochargen/rochargen.toml");
        let mut c = Config {
            cliente: "cliente".into(),
            ..Config::default()
        };
        c.resolve_relative(conf);
        assert_eq!(c.cliente, Path::new("/srv/rochargen/cliente"));

        let mut c = Config {
            cliente: "/var/www/robrowser/remote-client/resources".into(),
            ..Config::default()
        };
        c.resolve_relative(conf);
        assert_eq!(
            c.cliente,
            Path::new("/var/www/robrowser/remote-client/resources"),
            "una ruta absoluta no cambia"
        );

        let mut c = Config::default();
        c.resolve_relative(conf);
        assert!(c.validate().is_err(), "vacío sigue siendo un error");
    }
}
