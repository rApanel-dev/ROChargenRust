//! Lector seguro de tablas Lua **compiladas** (bytecode de Lua 5.1).
//!
//! Los clientes oficiales traen sus `.lub` compilados con `luac` 5.1. Este
//! módulo **no ejecuta Lua**: recorre una sola vez las instrucciones de la
//! función principal y solo acepta las que arman datos:
//!
//! - crear tablas (`NEWTABLE`), cargar constantes (`LOADK`, `LOADBOOL`,
//!   `LOADNIL`), copiar (`MOVE`);
//! - leer y asignar globales y campos (`GETGLOBAL`, `SETGLOBAL`, `GETTABLE`,
//!   `SETTABLE`) y listas (`SETLIST`);
//! - aritmética entre números y unión de textos (`ADD`, `SUB`, `MUL`, `DIV`,
//!   `MOD`, `UNM`, `CONCAT`), que el compilador deja en algunas tablas.
//!
//! Las funciones (`CLOSURE`) se **saltan** sin ejecutarlas, igual que el lector
//! de texto. Cualquier otra instrucción (llamadas, saltos, bucles) es un
//! error. Como no hay saltos, el recorrido es lineal: termina siempre.
//!
//! El resultado son las mismas tablas que daría la versión en texto.

use std::collections::HashMap;

use crate::error::{format_error, Error, Result};
use crate::luatable::{Key, Table, Value};

const MAX_DEPTH: usize = 32;
const MAX_ITEMS: usize = 4_000_000;
const FIELDS_PER_FLUSH: usize = 50;

/// Cabecera de `luac` 5.1 que se acepta: little-endian, `int` de 4 bytes,
/// instrucciones de 4 bytes y números `double`. `size_t` puede ser 4 u 8.
const SIGNATURE: &[u8; 4] = b"\x1bLua";

struct Proto {
    code: Vec<u32>,
    constants: Vec<Value>,
    max_stack: usize,
    upvalues: u8,
    protos: Vec<Proto>,
}

struct Bytes<'a> {
    b: &'a [u8],
    pos: usize,
    size_t: usize,
}

impl Bytes<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.b.len());
        let Some(end) = end else {
            return Err(Error::Truncated {
                format: "LUAC",
                position: self.pos,
                needed: n,
            });
        };
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn int(&mut self) -> Result<usize> {
        let b = self.take(4)?;
        let v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        usize::try_from(v).map_err(|_| format_error("LUAC", "cantidad negativa"))
    }
    fn size(&mut self) -> Result<usize> {
        let b = self.take(self.size_t)?;
        let mut v = 0u64;
        for (i, x) in b.iter().enumerate() {
            v |= u64::from(*x) << (8 * i);
        }
        usize::try_from(v).map_err(|_| format_error("LUAC", "tamaño inválido"))
    }
    /// Cantidad de elementos de una lista, sin pasar del resto del archivo.
    fn count(&mut self, min_item: usize) -> Result<usize> {
        let n = self.int()?;
        if n.saturating_mul(min_item) > self.b.len() - self.pos {
            return Err(format_error("LUAC", "lista más larga que el archivo"));
        }
        Ok(n)
    }
    fn string(&mut self) -> Result<Option<Vec<u8>>> {
        let n = self.size()?;
        if n == 0 {
            return Ok(None);
        }
        let s = self.take(n)?;
        // Termina en cero.
        Ok(Some(s[..n - 1].to_vec()))
    }
}

fn decode(s: &[u8]) -> String {
    let (t, _, _) = encoding_rs::EUC_KR.decode(s);
    t.into_owned()
}

/// ¿Es bytecode de Lua 5.1 con un formato que se sabe leer?
pub fn check_header(b: &[u8]) -> Result<usize> {
    if b.len() < 12 || &b[..4] != SIGNATURE {
        return Err(format_error("LUAC", "no es bytecode de Lua"));
    }
    let ok = b[4] == 0x51
        && b[5] == 0
        && b[6] == 1
        && b[7] == 4
        && b[9] == 4
        && b[10] == 8
        && b[11] == 0;
    if !ok || !(b[8] == 4 || b[8] == 8) {
        return Err(Error::UnsupportedVersion {
            format: "LUAC",
            version: format!(
                "bytecode {:02x} (solo Lua 5.1 de 32 o 64 bits, little-endian, con números double)",
                b[4]
            ),
        });
    }
    Ok(usize::from(b[8]))
}

fn read_proto(r: &mut Bytes, depth: usize) -> Result<Proto> {
    if depth > MAX_DEPTH {
        return Err(format_error(
            "LUAC",
            "funciones anidadas demasiado profundas",
        ));
    }
    r.string()?; // nombre del archivo fuente
    r.int()?; // línea de inicio
    r.int()?; // línea de fin
    let upvalues = r.u8()?;
    r.u8()?; // parámetros
    r.u8()?; // vararg
    let max_stack = usize::from(r.u8()?);

    let n = r.count(4)?;
    let mut code = Vec::with_capacity(n);
    for _ in 0..n {
        let b = r.take(4)?;
        code.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    }

    let n = r.count(1)?;
    let mut constants = Vec::with_capacity(n);
    for _ in 0..n {
        constants.push(match r.u8()? {
            0 => Value::Nil,
            1 => Value::Bool(r.u8()? != 0),
            3 => {
                let b = r.take(8)?;
                Value::Num(f64::from_le_bytes(b.try_into().expect("8 bytes")))
            }
            4 => Value::Str(r.string()?.map(|s| decode(&s)).unwrap_or_default()),
            t => {
                return Err(format_error(
                    "LUAC",
                    format!("constante de tipo {t} desconocido"),
                ))
            }
        });
    }

    let n = r.count(1)?;
    let mut protos = Vec::with_capacity(n);
    for _ in 0..n {
        protos.push(read_proto(r, depth + 1)?);
    }

    // Información de depuración: se lee y se descarta.
    let n = r.count(4)?;
    r.take(n * 4)?;
    let n = r.count(1)?;
    for _ in 0..n {
        r.string()?;
        r.int()?;
        r.int()?;
    }
    let n = r.count(1)?;
    for _ in 0..n {
        r.string()?;
    }

    Ok(Proto {
        code,
        constants,
        max_stack,
        upvalues,
        protos,
    })
}

/// Un registro. Si contiene una tabla que es una global (o un campo de una
/// global), no se copia: se guarda su ruta (`lazy`) y se lee o modifica en su
/// lugar. Así `accname.lub`, que consulta `ACCESSORY_IDs` miles de veces, no
/// copia esa tabla en cada consulta.
#[derive(Clone)]
struct Reg {
    value: Value,
    origin: Option<(String, Vec<Key>)>,
    lazy: bool,
}

impl Reg {
    fn of(value: Value) -> Self {
        Self {
            value,
            origin: None,
            lazy: false,
        }
    }
}

fn op(i: u32) -> u32 {
    i & 0x3f
}
fn a(i: u32) -> usize {
    ((i >> 6) & 0xff) as usize
}
fn c(i: u32) -> u32 {
    (i >> 14) & 0x1ff
}
fn b(i: u32) -> u32 {
    i >> 23
}
fn bx(i: u32) -> usize {
    (i >> 14) as usize
}

const NAMES: [&str; 38] = [
    "MOVE",
    "LOADK",
    "LOADBOOL",
    "LOADNIL",
    "GETUPVAL",
    "GETGLOBAL",
    "GETTABLE",
    "SETGLOBAL",
    "SETUPVAL",
    "SETTABLE",
    "NEWTABLE",
    "SELF",
    "ADD",
    "SUB",
    "MUL",
    "DIV",
    "MOD",
    "POW",
    "UNM",
    "NOT",
    "LEN",
    "CONCAT",
    "JMP",
    "EQ",
    "LT",
    "LE",
    "TEST",
    "TESTSET",
    "CALL",
    "TAILCALL",
    "RETURN",
    "FORLOOP",
    "FORPREP",
    "TFORLOOP",
    "SETLIST",
    "CLOSE",
    "CLOSURE",
    "VARARG",
];

/// Lee un `.lub` compilado y agrega sus globales.
pub fn load(globals: &mut HashMap<String, Value>, source: &[u8]) -> Result<()> {
    let size_t = check_header(source)?;
    let mut r = Bytes {
        b: source,
        pos: 12,
        size_t,
    };
    let main = read_proto(&mut r, 0)?;
    Vm {
        globals,
        f: &main,
        regs: vec![Reg::of(Value::Nil); main.max_stack.max(1)],
        items: 0,
    }
    .run()
}

struct Vm<'g, 'f> {
    globals: &'g mut HashMap<String, Value>,
    f: &'f Proto,
    regs: Vec<Reg>,
    items: usize,
}

fn lookup<'a>(globals: &'a HashMap<String, Value>, g: &str, path: &[Key]) -> Option<&'a Value> {
    let mut cur = globals.get(g)?;
    for k in path {
        cur = cur.as_table()?.get(k)?;
    }
    Some(cur)
}

impl Vm<'_, '_> {
    fn k(&self, i: usize) -> Result<Value> {
        self.f
            .constants
            .get(i)
            .cloned()
            .ok_or_else(|| format_error("LUAC", "constante fuera de rango"))
    }

    fn reg(&self, i: usize) -> Result<&Reg> {
        self.regs
            .get(i)
            .ok_or_else(|| format_error("LUAC", "registro fuera de rango"))
    }

    /// El valor de un registro (si es una global, una copia de ella).
    fn value(&self, i: usize) -> Result<Value> {
        let r = self.reg(i)?;
        Ok(match (&r.origin, r.lazy) {
            (Some((g, path)), true) => lookup(self.globals, g, path).cloned().unwrap_or(Value::Nil),
            _ => r.value.clone(),
        })
    }

    /// RK(x): constante si tiene el bit 8, registro si no.
    fn rk(&self, x: u32) -> Result<Value> {
        if x & 0x100 != 0 {
            self.k((x & 0xff) as usize)
        } else {
            self.value(x as usize)
        }
    }

    fn name(&self, i: usize) -> Result<String> {
        match self.k(i)? {
            Value::Str(s) => Ok(s),
            _ => Err(format_error("LUAC", "nombre de global que no es texto")),
        }
    }

    fn count(&mut self, n: usize) -> Result<()> {
        self.items += n;
        if self.items > MAX_ITEMS {
            return Err(format_error("LUAC", "demasiados elementos"));
        }
        Ok(())
    }

    /// `R(a)[key] = value`.
    fn store(&mut self, ra: usize, key: Key, value: Value) -> Result<()> {
        self.count(1)?;
        let target = &mut self.regs[ra];
        if !target.lazy {
            let Value::Table(t) = &mut target.value else {
                return Err(format_error(
                    "LUAC",
                    "asignación a algo que no es una tabla",
                ));
            };
            t.insert(key.clone(), value.clone());
        }
        if let Some((g, path)) = &target.origin {
            if !set_path(self.globals, g, path, key, value) && target.lazy {
                return Err(format_error(
                    "LUAC",
                    "asignación a algo que no es una tabla",
                ));
            }
        }
        Ok(())
    }

    fn run(mut self) -> Result<()> {
        let code = &self.f.code;
        let mut pc = 0;
        while pc < code.len() {
            let i = code[pc];
            pc += 1;
            let ra = a(i);
            if ra >= self.regs.len() {
                return Err(format_error("LUAC", "registro fuera de rango"));
            }
            match op(i) {
                0 => self.regs[ra] = self.reg(b(i) as usize)?.clone(),
                1 => self.regs[ra] = Reg::of(self.k(bx(i))?),
                2 => {
                    self.regs[ra] = Reg::of(Value::Bool(b(i) != 0));
                    if c(i) != 0 {
                        pc += 1;
                    }
                }
                3 => {
                    let last = (b(i) as usize).min(self.regs.len() - 1);
                    for r in self.regs.iter_mut().take(last + 1).skip(ra) {
                        *r = Reg::of(Value::Nil);
                    }
                }
                5 => {
                    let n = self.name(bx(i))?;
                    self.regs[ra] = match self.globals.get(&n) {
                        Some(Value::Table(_)) => Reg {
                            value: Value::Nil,
                            origin: Some((n, Vec::new())),
                            lazy: true,
                        },
                        other => Reg::of(other.cloned().unwrap_or(Value::Nil)),
                    };
                }
                6 => {
                    let key = self.rk(c(i))?.to_key();
                    let t = self.reg(b(i) as usize)?;
                    let next = match (&t.origin, t.lazy, key) {
                        (Some((g, path)), true, Some(k)) if path.len() < MAX_DEPTH => {
                            let mut path = path.clone();
                            path.push(k);
                            match lookup(self.globals, g, &path) {
                                Some(Value::Table(_)) => Reg {
                                    value: Value::Nil,
                                    origin: Some((g.clone(), path)),
                                    lazy: true,
                                },
                                other => Reg::of(other.cloned().unwrap_or(Value::Nil)),
                            }
                        }
                        (_, false, Some(k)) => Reg::of(
                            t.value
                                .as_table()
                                .and_then(|tab| tab.get(&k))
                                .cloned()
                                .unwrap_or(Value::Nil),
                        ),
                        _ => Reg::of(Value::Nil),
                    };
                    self.regs[ra] = next;
                }
                7 => {
                    let n = self.name(bx(i))?;
                    let v = self.value(ra)?;
                    let is_table = matches!(v, Value::Table(_));
                    self.globals.insert(n.clone(), v);
                    if is_table {
                        // Desde aquí, el registro es la global (sin copia).
                        self.regs[ra] = Reg {
                            value: Value::Nil,
                            origin: Some((n, Vec::new())),
                            lazy: true,
                        };
                    }
                }
                9 => {
                    let key = self
                        .rk(b(i))?
                        .to_key()
                        .ok_or_else(|| format_error("LUAC", "clave de tabla inválida"))?;
                    let value = self.rk(c(i))?;
                    self.store(ra, key, value)?;
                }
                10 => self.regs[ra] = Reg::of(Value::Table(Table::new())),
                op @ 12..=16 => {
                    let (x, y) = (num(self.rk(b(i))?)?, num(self.rk(c(i))?)?);
                    let v = match op {
                        12 => x + y,
                        13 => x - y,
                        14 => x * y,
                        15 => x / y,
                        _ => x - (x / y).floor() * y,
                    };
                    self.regs[ra] = Reg::of(Value::Num(v));
                }
                18 => {
                    let x = num(self.value(b(i) as usize)?)?;
                    self.regs[ra] = Reg::of(Value::Num(-x));
                }
                21 => {
                    let (from, to) = (b(i) as usize, c(i) as usize);
                    if to >= self.regs.len() || from > to {
                        return Err(format_error("LUAC", "unión de textos fuera de rango"));
                    }
                    let mut s = String::new();
                    for r in from..=to {
                        match self.value(r)? {
                            Value::Str(t) => s.push_str(&t),
                            Value::Num(n) => s.push_str(&n.to_string()),
                            _ => return Err(format_error("LUAC", "unión de algo que no es texto")),
                        }
                    }
                    self.regs[ra] = Reg::of(Value::Str(s));
                }
                30 => break,
                34 => {
                    let n = b(i) as usize;
                    let mut block = c(i) as usize;
                    if block == 0 {
                        block = *code
                            .get(pc)
                            .ok_or_else(|| format_error("LUAC", "SETLIST incompleto"))?
                            as usize;
                        pc += 1;
                    }
                    if n == 0 || ra + n >= self.regs.len() || block == 0 {
                        return Err(format_error(
                            "LUAC",
                            "lista de tamaño variable no soportada",
                        ));
                    }
                    let base = (block - 1) * FIELDS_PER_FLUSH;
                    for j in 1..=n {
                        let v = self.value(ra + j)?;
                        self.store(ra, Key::Int((base + j) as i64), v)?;
                    }
                }
                36 => {
                    // Una función: no se ejecuta. Se saltan sus instrucciones de
                    // captura de variables (una por cada una que use).
                    let p = self
                        .f
                        .protos
                        .get(bx(i))
                        .ok_or_else(|| format_error("LUAC", "función fuera de rango"))?;
                    pc += usize::from(p.upvalues);
                    self.regs[ra] = Reg::of(Value::Nil);
                }
                other => {
                    let n = NAMES.get(other as usize).copied().unwrap_or("?");
                    return Err(format_error(
                        "LUAC",
                        format!("instrucción {n} no permitida: el archivo no es solo de datos"),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn num(v: Value) -> Result<f64> {
    match v {
        Value::Num(n) => Ok(n),
        _ => Err(format_error(
            "LUAC",
            "operación con algo que no es un número",
        )),
    }
}

/// `global[path…][key] = value`. Devuelve `false` si la ruta ya no es una tabla.
fn set_path(
    globals: &mut HashMap<String, Value>,
    g: &str,
    path: &[Key],
    key: Key,
    value: Value,
) -> bool {
    let Some(mut cur) = globals.get_mut(g) else {
        return false;
    };
    for k in path {
        let Value::Table(t) = cur else {
            return false;
        };
        let Some(next) = t.get_mut(k) else {
            return false;
        };
        cur = next;
    }
    if let Value::Table(t) = cur {
        t.insert(key, value);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arma bytecode de Lua 5.1 a mano (32 bits), sin depender de `luac`.
    struct Asm {
        code: Vec<u32>,
        k: Vec<Value>,
        protos: Vec<Vec<u8>>,
        upvalues: u8,
    }

    fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
        op | a << 6 | c << 14 | b << 23
    }
    fn abx(op: u32, a: u32, bx: u32) -> u32 {
        op | a << 6 | bx << 14
    }
    const K: u32 = 0x100;

    fn s(out: &mut Vec<u8>, t: &str) {
        let (b, _, _) = encoding_rs::EUC_KR.encode(t);
        out.extend_from_slice(&((b.len() + 1) as u32).to_le_bytes());
        out.extend_from_slice(&b);
        out.push(0);
    }

    impl Asm {
        fn proto(&self) -> Vec<u8> {
            let mut o = Vec::new();
            s(&mut o, "@prueba.lua");
            o.extend_from_slice(&0u32.to_le_bytes());
            o.extend_from_slice(&0u32.to_le_bytes());
            o.extend_from_slice(&[self.upvalues, 0, 2, 20]);
            o.extend_from_slice(&(self.code.len() as u32).to_le_bytes());
            for i in &self.code {
                o.extend_from_slice(&i.to_le_bytes());
            }
            o.extend_from_slice(&(self.k.len() as u32).to_le_bytes());
            for v in &self.k {
                match v {
                    Value::Nil => o.push(0),
                    Value::Bool(b) => o.extend_from_slice(&[1, u8::from(*b)]),
                    Value::Num(n) => {
                        o.push(3);
                        o.extend_from_slice(&n.to_le_bytes());
                    }
                    Value::Str(t) => {
                        o.push(4);
                        s(&mut o, t);
                    }
                    Value::Table(_) => unreachable!(),
                }
            }
            o.extend_from_slice(&(self.protos.len() as u32).to_le_bytes());
            for p in &self.protos {
                o.extend_from_slice(p);
            }
            for _ in 0..3 {
                o.extend_from_slice(&0u32.to_le_bytes()); // depuración vacía
            }
            o
        }
        fn chunk(&self) -> Vec<u8> {
            let mut o = b"\x1bLua\x51\x00\x01\x04\x04\x04\x08\x00".to_vec();
            o.extend_from_slice(&self.proto());
            o
        }
    }

    fn str(t: &str) -> Value {
        Value::Str(t.into())
    }

    /// ACCESSORY_IDs = { ACCESSORY_GOGGLES = 1, ACCESSORY_GLASS = 3 }
    /// AccNameTable = { [ACCESSORY_IDs.ACCESSORY_GOGGLES] = "_고글", [ACCESSORY_IDs.ACCESSORY_GLASS] = "_안경" }
    /// Lista = { "a", "b", -2 }; Lista.extra = 10 * 2; ACCESSORY_IDs.NUEVO = 5
    /// function F() end
    fn ejemplo() -> Vec<u8> {
        let k = vec![
            str("ACCESSORY_IDs"),     // 0
            str("ACCESSORY_GOGGLES"), // 1
            Value::Num(1.0),          // 2
            str("ACCESSORY_GLASS"),   // 3
            Value::Num(3.0),          // 4
            str("AccNameTable"),      // 5
            str("_고글"),             // 6
            str("_안경"),             // 7
            str("Lista"),             // 8
            str("a"),                 // 9
            str("b"),                 // 10
            Value::Num(2.0),          // 11
            str("extra"),             // 12
            Value::Num(10.0),         // 13
            str("NUEVO"),             // 14
            Value::Num(5.0),          // 15
            str("F"),                 // 16
        ];
        let mut f = Asm {
            code: vec![
                abc(10, 0, 0, 2),        // R0 = {}
                abc(9, 0, K | 1, K | 2), // R0.GOGGLES = 1
                abc(9, 0, K | 3, K | 4), // R0.GLASS = 3
                abx(7, 0, 0),            // ACCESSORY_IDs = R0
                abc(10, 0, 0, 2),        // R0 = {}
                abx(5, 1, 0),            // R1 = ACCESSORY_IDs
                abc(6, 1, 1, K | 1),     // R1 = R1.GOGGLES
                abc(9, 0, 1, K | 6),     // R0[R1] = "_고글"
                abx(5, 1, 0),
                abc(6, 1, 1, K | 3),
                abc(9, 0, 1, K | 7),
                abx(7, 0, 5),               // AccNameTable = R0
                abc(10, 0, 3, 0),           // R0 = {}
                abx(1, 1, 9),               // R1 = "a"
                abx(1, 2, 10),              // R2 = "b"
                abx(1, 3, 11),              // R3 = 2
                abc(18, 3, 3, 0),           // R3 = -R3
                abc(34, 0, 3, 1),           // R0[1..3] = R1..R3
                abx(7, 0, 8),               // Lista = R0
                abx(5, 0, 8),               // R0 = Lista
                abc(14, 1, K | 13, K | 11), // R1 = 10 * 2
                abc(9, 0, K | 12, 1),       // R0.extra = R1
                abx(5, 0, 0),               // R0 = ACCESSORY_IDs
                abc(9, 0, K | 14, K | 15),  // R0.NUEVO = 5
                abx(36, 0, 0),              // R0 = function
                abx(7, 0, 16),              // F = R0
                abc(30, 0, 1, 0),           // return
            ],
            k,
            protos: Vec::new(),
            upvalues: 0,
        };
        let funcion = Asm {
            code: vec![abc(28, 0, 1, 1), abc(30, 0, 1, 0)], // una llamada: no debe ejecutarse
            k: vec![],
            protos: vec![],
            upvalues: 0,
        };
        f.protos.push(funcion.proto());
        f.chunk()
    }

    #[test]
    fn lee_tablas_compiladas() {
        let mut g = HashMap::new();
        load(&mut g, &ejemplo()).unwrap();
        let ids = g["ACCESSORY_IDs"].as_table().unwrap();
        assert_eq!(ids[&Key::Str("ACCESSORY_GOGGLES".into())].as_i64(), Some(1));
        assert_eq!(
            ids[&Key::Str("NUEVO".into())].as_i64(),
            Some(5),
            "asignación a una global ya creada"
        );
        let nombres = g["AccNameTable"].as_table().unwrap();
        assert_eq!(nombres[&Key::Int(1)].as_str(), Some("_고글"));
        assert_eq!(nombres[&Key::Int(3)].as_str(), Some("_안경"));
        let lista = g["Lista"].as_table().unwrap();
        assert_eq!(lista[&Key::Int(2)].as_str(), Some("b"));
        assert_eq!(lista[&Key::Int(3)].as_i64(), Some(-2));
        assert_eq!(lista[&Key::Str("extra".into())].as_i64(), Some(20));
        assert_eq!(g["F"], Value::Nil, "la función no se ejecuta");
    }

    #[test]
    fn rechaza_codigo_que_no_es_de_datos() {
        let llamada = Asm {
            code: vec![abx(5, 0, 0), abc(28, 0, 1, 1), abc(30, 0, 1, 0)],
            k: vec![str("os")],
            protos: vec![],
            upvalues: 0,
        };
        let e = load(&mut HashMap::new(), &llamada.chunk()).unwrap_err();
        assert!(e.to_string().contains("CALL"), "{e}");

        let salto = Asm {
            code: vec![abx(22, 0, 131071 - 1)],
            k: vec![],
            protos: vec![],
            upvalues: 0,
        };
        assert!(load(&mut HashMap::new(), &salto.chunk()).is_err());

        let mut otra_version = ejemplo();
        otra_version[4] = 0x52;
        assert!(matches!(
            load(&mut HashMap::new(), &otra_version),
            Err(Error::UnsupportedVersion { .. })
        ));
    }

    #[test]
    fn no_se_cae_con_bytes_al_azar() {
        let base = ejemplo();
        let mut semilla = 777u32;
        for _ in 0..2000 {
            let mut d = base.clone();
            for _ in 0..4 {
                semilla = semilla.wrapping_mul(1103515245).wrapping_add(12345);
                let pos = 12 + (semilla as usize) % (d.len() - 12);
                d[pos] = (semilla >> 16) as u8;
            }
            let _ = load(&mut HashMap::new(), &d);
        }
        for n in 0..base.len() {
            let _ = load(&mut HashMap::new(), &base[..n]);
        }
    }
}
