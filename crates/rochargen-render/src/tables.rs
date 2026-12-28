//! Tablas del cliente que usa la composición: accesorios, armas, capas
//! (prendas de espalda), el orden de dibujo de las capas y el sprite de cada
//! monstruo.
//!
//! Se leen con [`LuaTables::load_data`]: datos sí, funciones se saltan sin
//! ejecutarse, en texto o compiladas (bytecode de Lua 5.1). Si una tabla
//! falta o no se puede leer, esa parte queda apagada y se anota un aviso en
//! [`Tables::warnings`]; el resto del personaje se dibuja igual.

use std::collections::{HashMap, HashSet};

use rochargen_formats::luatable::{is_compiled, Key, LuaTables, Table, Value};
use rochargen_formats::vfs::Client;

/// Carpetas de las tablas de datos, por prioridad.
const DATAINFO: [&str; 2] = [
    "data\\luafiles514\\lua files\\datainfo\\",
    "data\\lua files\\datainfo\\",
];

/// Carpetas de las tablas de orden de capas, por prioridad.
const SPREDITINFO: [&str; 2] = [
    "data\\luafiles514\\lua files\\spreditinfo\\",
    "data\\lua files\\spreditinfo\\",
];

/// Tablas de orden de las capas: (archivo, tabla). El índice es
/// `2 × chica + mujer`.
const ROBE_LAYER_FILES: [(&str, &str); 4] = [
    ("_new_biglayerdir_male.lub", "_New_BigLayerDir_M"),
    ("_new_biglayerdir_female.lub", "_New_BigLayerDir_F"),
    ("_new_smalllayerdir_male.lub", "_New_SmallLayerDir_M"),
    ("_new_smalllayerdir_female.lub", "_New_SmallLayerDir_F"),
];

/// Tablas leídas del cliente.
#[derive(Debug, Default)]
pub struct Tables {
    accessories: HashMap<i64, String>,
    weapons: HashMap<i64, String>,
    weapon_alias: HashMap<i64, i64>,
    robes: HashMap<i64, String>,
    robe_small: HashSet<i64>,
    /// Capas de `RobeTopLayer` (`spriterobename.lub`): cuando van delante del
    /// cuerpo, el juego las dibuja también sobre la cabeza y el pelo.
    robe_top: HashSet<i64>,
    robe_layers: [Option<Table>; 4],
    /// ID de monstruo → nombre de su sprite (`JobNameTable`).
    monsters: HashMap<i64, String>,
    warnings: Vec<String>,
}

impl Tables {
    /// Lee las tablas. Nunca falla: lo que no se pueda leer queda en los avisos.
    pub fn load(client: &Client) -> Self {
        let mut t = Self::default();

        let mut lua = LuaTables::new();
        if t.read(
            client,
            &mut lua,
            &DATAINFO,
            &["accessoryid.lub", "accname.lub"],
        ) {
            t.accessories = int_strings(lua.table("AccNameTable"));
        }

        let mut lua = LuaTables::new();
        if t.read(client, &mut lua, &DATAINFO, &["weapontable.lub"]) {
            t.weapons = int_strings(lua.table("WeaponNameTable"));
            t.weapon_alias = lua
                .table("Expansion_Weapon_IDs")
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| match (k, v.as_i64()) {
                    (Key::Int(from), Some(to)) => Some((*from, to)),
                    _ => None,
                })
                .collect();
        }

        let mut lua = LuaTables::new();
        if t.read(
            client,
            &mut lua,
            &DATAINFO,
            &["spriterobeid.lub", "spriterobename.lub"],
        ) {
            t.robes = int_strings(lua.table("RobeNameTable"));
            t.robe_top = lua
                .table("RobeTopLayer")
                .into_iter()
                .flatten()
                .filter_map(|(_, v)| v.as_i64())
                .collect();
            if t.read(client, &mut lua, &SPREDITINFO, &["2dlayerdir_f.lub"]) {
                let small = lua.get("LAYER_SMALL").and_then(Value::as_i64);
                t.robe_small = lua
                    .table("LayerSizeTypeList")
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| match k {
                        Key::Int(id) if small.is_some() && v.as_i64() == small => Some(*id),
                        _ => None,
                    })
                    .collect();
            }
            for (i, (file, name)) in ROBE_LAYER_FILES.iter().enumerate() {
                if t.read(client, &mut lua, &SPREDITINFO, &[file]) {
                    t.robe_layers[i] = lua.table(name).cloned();
                }
            }
        }
        // Monstruos: `npcidentity.lub` define los `JT_…` (jobtbl) y
        // `jobname.lub` les da el nombre del sprite.
        let mut lua = LuaTables::new();
        if t.read(
            client,
            &mut lua,
            &DATAINFO,
            &["npcidentity.lub", "jobname.lub"],
        ) {
            t.monsters = int_strings(lua.table("JobNameTable"));
        }
        t
    }

    /// Lee cada archivo (la primera versión legible que encuentre en las
    /// carpetas). Devuelve `false` y anota un aviso si alguno no se pudo leer.
    fn read(
        &mut self,
        client: &Client,
        lua: &mut LuaTables,
        dirs: &[&str],
        files: &[&str],
    ) -> bool {
        let mut ok = true;
        for file in files {
            let mut compiled = false;
            let mut loaded = false;
            for dir in dirs {
                let path = format!("{dir}{file}");
                if !client.exists(&path) {
                    continue;
                }
                let data = match client.read(&path) {
                    Ok(d) => d,
                    Err(e) => {
                        self.warnings.push(format!("{file}: {e}"));
                        break;
                    }
                };
                // Texto o bytecode de Lua 5.1: los dos se leen sin ejecutar nada.
                // Si una versión compilada no se entiende, se prueba la siguiente carpeta.
                if is_compiled(&data) {
                    match lua.load_data(&data) {
                        Ok(()) => {
                            loaded = true;
                            break;
                        }
                        Err(e) => {
                            compiled = true;
                            self.warnings.push(format!("{file}: {e}"));
                            continue;
                        }
                    }
                }
                match lua.load_data(&data) {
                    Ok(()) => loaded = true,
                    Err(e) => self.warnings.push(format!("{file}: {e}")),
                }
                break;
            }
            if !loaded {
                if !compiled && !self.warnings.iter().any(|w| w.starts_with(file)) {
                    self.warnings.push(format!("{file}: no está en el cliente"));
                }
                ok = false;
            }
        }
        ok
    }

    /// Avisos de tablas que no se pudieron leer.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn accessory_count(&self) -> usize {
        self.accessories.len()
    }

    /// Nombre del sprite de un accesorio por su ID de vista.
    pub fn accessory(&self, view: u32) -> Option<&str> {
        self.accessories.get(&i64::from(view)).map(String::as_str)
    }

    /// Cantidad de IDs con nombre de sprite en `JobNameTable`.
    pub fn monster_count(&self) -> usize {
        self.monsters.len()
    }

    /// Nombre del sprite de un monstruo (o NPC) por su ID.
    pub fn monster(&self, id: u32) -> Option<&str> {
        self.monsters
            .get(&i64::from(id))
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Sufijo del sprite de un arma (`_검`) por su ID de vista. Las vistas
    /// propias de un arma (por ejemplo, Main Gauche) se reducen a su tipo.
    pub fn weapon(&self, view: u32) -> Option<&str> {
        let view = i64::from(view);
        let id = self.weapon_alias.get(&view).copied().unwrap_or(view);
        self.weapons
            .get(&id)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Nombre de la carpeta de una capa por su ID de vista.
    pub fn robe(&self, view: u32) -> Option<&str> {
        self.robes
            .get(&i64::from(view))
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    /// ¿La capa está en `RobeTopLayer`? Cuando va delante del cuerpo, se
    /// dibuja también sobre la cabeza (mochilas, colas, espadas a la espalda).
    pub fn robe_over_head(&self, view: u32) -> bool {
        self.robe_top.contains(&i64::from(view))
    }

    /// ¿La capa va delante del cuerpo? Las tablas listan los fotogramas en
    /// que va **detrás**; si la clase o la acción no aparece, va delante.
    pub fn robe_on_top(
        &self,
        view: u32,
        female: bool,
        job: u32,
        action: usize,
        frame: usize,
    ) -> bool {
        let small = self.robe_small.contains(&i64::from(view));
        let Some(table) = &self.robe_layers[usize::from(small) * 2 + usize::from(female)] else {
            return true;
        };
        // High Novice … High Thief usan las filas de su clase base.
        let job = if (4001..=4007).contains(&job) {
            job - 4001
        } else {
            job
        };
        let frames = table
            .get(&Key::Int(i64::from(job)))
            .and_then(Value::as_table)
            .and_then(|acts| acts.get(&Key::Int(action as i64)))
            .and_then(Value::as_table);
        match frames {
            Some(f) => !f.values().any(|v| v.as_i64() == Some(frame as i64)),
            None => true,
        }
    }
}

fn int_strings(table: Option<&Table>) -> HashMap<i64, String> {
    table
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| match (k, v.as_str()) {
            (Key::Int(id), Some(name)) => Some((*id, name.to_string())),
            _ => None,
        })
        .collect()
}
