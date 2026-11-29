//! Lector seguro de las tablas Lua del cliente (`.lub` en texto).
//!
//! El cliente guarda sus tablas de datos (accesorios, clases, capas…) como
//! código Lua de este estilo:
//!
//! ```lua
//! ACCESSORY_IDs = { ACCESSORY_GOGGLES = 1, ACCESSORY_CATTYHAIRBAND = 2 }
//! AccNameTable = { [ACCESSORY_IDs.ACCESSORY_GOGGLES] = "_고글" }
//! ```
//!
//! En vez de ejecutar Lua, este módulo **solo entiende asignaciones de
//! valores y tablas** (números, textos, booleanos, `nil` y referencias a
//! tablas ya leídas, como `ACCESSORY_IDs.ACCESSORY_GOGGLES`). No ejecuta
//! funciones ni bucles, no accede a archivos ni a la red, y limita el tamaño y
//! la profundidad. Cualquier otra construcción devuelve un error.
//!
//! Algunos archivos del cliente mezclan tablas con funciones (por ejemplo,
//! `2dlayerdir_f.lub`). [`LuaTables::load_data`] lee sus tablas y **salta** las
//! funciones sin ejecutarlas: solo cuenta sus bloques hasta el `end` que las
//! cierra.
//!
//! Los textos vienen en CP949 (coreano) y se convierten a UTF-8. Los `.lub`
//! compilados (bytecode de Lua) no se leen: devuelven
//! [`Error::UnsupportedVersion`] con un mensaje que pide la versión en texto.

use std::collections::{BTreeMap, HashMap};

use crate::error::{format_error, Error, Result};

const MAX_SOURCE: usize = 16 * 1024 * 1024;
const MAX_DEPTH: usize = 32;

/// Clave de una tabla Lua.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Int(i64),
    Str(String),
}

/// Tabla Lua.
pub type Table = BTreeMap<Key, Value>;

/// Valor Lua (solo datos).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    Table(Table),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Num(n) if n.fract() == 0.0 => Some(*n as i64),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    fn to_key(&self) -> Option<Key> {
        match self {
            Value::Num(n) if n.fract() == 0.0 => Some(Key::Int(*n as i64)),
            Value::Str(s) => Some(Key::Str(s.clone())),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Num(f64),
    Str(Vec<u8>),
    Sym(u8),
    Eof,
}

struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> Lexer<'a> {
    fn err(&self, msg: impl Into<String>) -> Error {
        format_error("LUA", format!("línea {}: {}", self.line, msg.into()))
    }

    fn peek(&self, off: usize) -> u8 {
        self.src.get(self.pos + off).copied().unwrap_or(0)
    }

    /// `[[`, `[=[`, `[==[`…: devuelve el nivel de `=` si empieza un texto largo.
    fn long_bracket_level(&self) -> Option<usize> {
        if self.peek(0) != b'[' {
            return None;
        }
        let mut level = 0;
        while self.peek(1 + level) == b'=' {
            level += 1;
        }
        (self.peek(1 + level) == b'[').then_some(level)
    }

    fn read_long(&mut self, level: usize) -> Result<Vec<u8>> {
        self.pos += level + 2;
        let mut close = vec![b']'];
        close.extend(std::iter::repeat_n(b'=', level));
        close.push(b']');
        let start = self.pos;
        while self.pos + close.len() <= self.src.len() {
            if self.src[self.pos..].starts_with(&close) {
                let text = self.src[start..self.pos].to_vec();
                self.pos += close.len();
                return Ok(text);
            }
            if self.src[self.pos] == b'\n' {
                self.line += 1;
            }
            self.pos += 1;
        }
        Err(self.err("texto largo sin cerrar"))
    }

    fn skip_space_and_comments(&mut self) -> Result<()> {
        loop {
            match self.peek(0) {
                b'\n' => {
                    self.line += 1;
                    self.pos += 1;
                }
                b' ' | b'\t' | b'\r' | 0x0b | 0x0c => self.pos += 1,
                b'-' if self.peek(1) == b'-' => {
                    self.pos += 2;
                    if let Some(level) = self.long_bracket_level() {
                        self.read_long(level)?;
                    } else {
                        while self.pos < self.src.len() && self.src[self.pos] != b'\n' {
                            self.pos += 1;
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn next(&mut self) -> Result<Tok> {
        self.skip_space_and_comments()?;
        if self.pos >= self.src.len() {
            return Ok(Tok::Eof);
        }
        let c = self.src[self.pos];

        if c.is_ascii_alphabetic() || c == b'_' {
            let start = self.pos;
            while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' {
                self.pos += 1;
            }
            return Ok(Tok::Name(
                String::from_utf8_lossy(&self.src[start..self.pos]).into_owned(),
            ));
        }

        if c.is_ascii_digit() || (c == b'.' && self.peek(1).is_ascii_digit()) {
            return self.number();
        }

        if c == b'"' || c == b'\'' {
            return self.string(c);
        }

        if let Some(level) = self.long_bracket_level() {
            return Ok(Tok::Str(self.read_long(level)?));
        }

        self.pos += 1;
        Ok(Tok::Sym(c))
    }

    fn number(&mut self) -> Result<Tok> {
        let start = self.pos;
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X') {
            self.pos += 2;
            let hex_start = self.pos;
            while self.peek(0).is_ascii_hexdigit() {
                self.pos += 1;
            }
            let text = std::str::from_utf8(&self.src[hex_start..self.pos]).unwrap_or("");
            return i64::from_str_radix(text, 16)
                .map(|n| Tok::Num(n as f64))
                .map_err(|_| self.err("número hexadecimal inválido"));
        }
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'.' {
            self.pos += 1;
        }
        if matches!(self.peek(0), b'e' | b'E') {
            self.pos += 1;
            if matches!(self.peek(0), b'+' | b'-') {
                self.pos += 1;
            }
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.src[start..self.pos]).unwrap_or("");
        text.parse::<f64>()
            .map(Tok::Num)
            .map_err(|_| self.err(format!("número inválido «{text}»")))
    }

    fn string(&mut self, quote: u8) -> Result<Tok> {
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            let Some(&c) = self.src.get(self.pos) else {
                return Err(self.err("texto sin cerrar"));
            };
            self.pos += 1;
            match c {
                b'\n' => return Err(self.err("salto de línea dentro de un texto")),
                c if c == quote => return Ok(Tok::Str(out)),
                b'\\' => {
                    let e = self.peek(0);
                    self.pos += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'a' => out.push(0x07),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'v' => out.push(0x0b),
                        b'\n' => {
                            self.line += 1;
                            out.push(b'\n');
                        }
                        b'0'..=b'9' => {
                            let mut v: u32 = u32::from(e - b'0');
                            for _ in 0..2 {
                                if self.peek(0).is_ascii_digit() {
                                    v = v * 10 + u32::from(self.peek(0) - b'0');
                                    self.pos += 1;
                                }
                            }
                            out.push(
                                u8::try_from(v)
                                    .map_err(|_| self.err("escape numérico mayor a 255"))?,
                            );
                        }
                        0 => return Err(self.err("texto sin cerrar")),
                        other => out.push(other), // \\ \" \' y cualquier otro
                    }
                }
                other => out.push(other),
            }
        }
    }
}

/// Las tablas leídas, por nombre global.
#[derive(Debug, Default)]
pub struct LuaTables {
    globals: HashMap<String, Value>,
}

struct Parser<'a, 'g> {
    lex: Lexer<'a>,
    tok: Tok,
    globals: &'g mut HashMap<String, Value>,
    /// Saltar las definiciones de funciones en vez de rechazarlas.
    skip_functions: bool,
}

/// ¿Es una tabla Lua compilada (bytecode)?
pub fn is_compiled(source: &[u8]) -> bool {
    source.starts_with(b"\x1bLua")
}

impl LuaTables {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lee un archivo y agrega sus asignaciones. Puede referirse a tablas de
    /// archivos leídos antes (por ejemplo, `accname.lub` usa `ACCESSORY_IDs`).
    pub fn load(&mut self, source: &[u8]) -> Result<()> {
        self.parse(source, false)
    }

    /// Como [`load`](Self::load), pero salta las funciones (`function … end`)
    /// sin ejecutarlas. Lo demás (llamadas, bucles, `if` sueltos) sigue
    /// siendo un error.
    pub fn load_data(&mut self, source: &[u8]) -> Result<()> {
        self.parse(source, true)
    }

    fn parse(&mut self, source: &[u8], skip_functions: bool) -> Result<()> {
        if is_compiled(source) {
            return Err(Error::UnsupportedVersion {
                format: "LUA",
                version: "tabla compilada (bytecode de Lua); hace falta la versión en texto".into(),
            });
        }
        if source.len() > MAX_SOURCE {
            return Err(format_error("LUA", "archivo demasiado grande"));
        }
        let mut lex = Lexer {
            src: source,
            pos: 0,
            line: 1,
        };
        let tok = lex.next()?;
        let mut p = Parser {
            lex,
            tok,
            globals: &mut self.globals,
            skip_functions,
        };
        p.chunk()
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.globals.get(name)
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.get(name)?.as_table()
    }
}

impl Parser<'_, '_> {
    fn err(&self, msg: impl Into<String>) -> Error {
        self.lex.err(msg)
    }

    fn advance(&mut self) -> Result<Tok> {
        let next = self.lex.next()?;
        Ok(std::mem::replace(&mut self.tok, next))
    }

    fn expect_sym(&mut self, s: u8) -> Result<()> {
        if self.tok == Tok::Sym(s) {
            self.advance()?;
            Ok(())
        } else {
            Err(self.err(format!("se esperaba «{}»", s as char)))
        }
    }

    fn chunk(&mut self) -> Result<()> {
        while self.tok != Tok::Eof {
            if self.tok == Tok::Sym(b';') {
                self.advance()?;
                continue;
            }
            self.statement()?;
        }
        Ok(())
    }

    /// `Nombre [ .campo | [expr] ]* = expresión`, con `local` opcional.
    fn statement(&mut self) -> Result<()> {
        if matches!(&self.tok, Tok::Name(n) if n == "local") {
            self.advance()?;
        }
        let Tok::Name(root) = self.advance()? else {
            return Err(self.err("solo se admiten asignaciones de datos"));
        };
        if root == "function" && self.skip_functions {
            return self.skip_function();
        }
        if matches!(
            root.as_str(),
            "function" | "if" | "for" | "while" | "return" | "do" | "repeat"
        ) {
            return Err(self.err(format!(
                "construcción «{root}» no admitida: solo se leen tablas de datos"
            )));
        }

        let mut path = Vec::new();
        loop {
            match self.tok {
                Tok::Sym(b'.') => {
                    self.advance()?;
                    let Tok::Name(field) = self.advance()? else {
                        return Err(self.err("se esperaba un nombre después de «.»"));
                    };
                    path.push(Key::Str(field));
                }
                Tok::Sym(b'[') => {
                    self.advance()?;
                    let key = self
                        .expr(0)?
                        .to_key()
                        .ok_or_else(|| self.err("clave inválida"))?;
                    self.expect_sym(b']')?;
                    path.push(key);
                }
                _ => break,
            }
        }
        self.expect_sym(b'=')?;
        let value = self.expr(0)?;

        if path.is_empty() {
            self.globals.insert(root, value);
            return Ok(());
        }
        let mut target = self
            .globals
            .get_mut(&root)
            .and_then(|v| {
                if let Value::Table(t) = v {
                    Some(t)
                } else {
                    None
                }
            })
            .ok_or_else(|| self.lex.err(format!("«{root}» no es una tabla")))?;
        let last = path.pop().expect("ruta no vacía");
        for key in path {
            target = match target.get_mut(&key) {
                Some(Value::Table(t)) => t,
                _ => return Err(self.lex.err("asignación en una tabla que no existe")),
            };
        }
        target.insert(last, value);
        Ok(())
    }

    /// Salta una función ya empezada (después de `function`) hasta su `end`.
    /// Solo cuenta bloques: `function`, `if`, `do` y `repeat` abren; `end` y
    /// `until` cierran (`while` y `for` abren con su `do`).
    fn skip_function(&mut self) -> Result<()> {
        let mut depth = 1usize;
        loop {
            match self.advance()? {
                Tok::Name(n) => match n.as_str() {
                    "function" | "if" | "do" | "repeat" => {
                        depth += 1;
                        if depth > MAX_DEPTH {
                            return Err(self.err("bloques anidados demasiado profundos"));
                        }
                    }
                    "end" | "until" => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(());
                        }
                    }
                    _ => {}
                },
                Tok::Eof => return Err(self.err("función sin «end»")),
                _ => {}
            }
        }
    }

    fn expr(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(self.err("tablas anidadas demasiado profundas"));
        }
        match self.advance()? {
            Tok::Num(n) => Ok(Value::Num(n)),
            Tok::Str(bytes) => {
                let (text, _, _) = encoding_rs::EUC_KR.decode(&bytes);
                Ok(Value::Str(text.into_owned()))
            }
            Tok::Sym(b'-') => match self.advance()? {
                Tok::Num(n) => Ok(Value::Num(-n)),
                _ => Err(self.err("se esperaba un número después de «-»")),
            },
            Tok::Sym(b'{') => self.table(depth),
            Tok::Name(n) => match n.as_str() {
                "nil" => Ok(Value::Nil),
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => self.reference(n),
            },
            other => Err(self.err(format!("expresión no admitida: {other:?}"))),
        }
    }

    /// `Tabla.campo.campo…` de una tabla ya leída. Si no existe, vale `nil`
    /// (como en Lua).
    fn reference(&mut self, root: String) -> Result<Value> {
        let mut value = self.globals.get(&root).cloned().unwrap_or(Value::Nil);
        while self.tok == Tok::Sym(b'.') {
            self.advance()?;
            let Tok::Name(field) = self.advance()? else {
                return Err(self.err("se esperaba un nombre después de «.»"));
            };
            value = match value {
                Value::Table(t) => t.get(&Key::Str(field)).cloned().unwrap_or(Value::Nil),
                _ => Value::Nil,
            };
        }
        Ok(value)
    }

    fn table(&mut self, depth: usize) -> Result<Value> {
        let mut table = Table::new();
        let mut next_index = 1i64;
        loop {
            if self.tok == Tok::Sym(b'}') {
                self.advance()?;
                return Ok(Value::Table(table));
            }

            match self.tok.clone() {
                Tok::Sym(b'[') => {
                    self.advance()?;
                    let key = self.expr(depth + 1)?;
                    self.expect_sym(b']')?;
                    self.expect_sym(b'=')?;
                    let value = self.expr(depth + 1)?;
                    // Una clave que no existe (nil) se ignora, como haría el cliente.
                    if let Some(k) = key.to_key() {
                        table.insert(k, value);
                    }
                }
                Tok::Name(name) if self.lex_peek_is_assign() => {
                    self.advance()?;
                    self.expect_sym(b'=')?;
                    let value = self.expr(depth + 1)?;
                    table.insert(Key::Str(name), value);
                }
                _ => {
                    let value = self.expr(depth + 1)?;
                    table.insert(Key::Int(next_index), value);
                    next_index += 1;
                }
            }

            match self.tok {
                Tok::Sym(b',') | Tok::Sym(b';') => {
                    self.advance()?;
                }
                Tok::Sym(b'}') => {}
                _ => return Err(self.err("se esperaba «,» o «}»")),
            }
        }
    }

    /// ¿El token actual (un nombre) va seguido de `=` (y no de `==`)?
    fn lex_peek_is_assign(&self) -> bool {
        let mut probe = Lexer {
            src: self.lex.src,
            pos: self.lex.pos,
            line: self.lex.line,
        };
        matches!(probe.next(), Ok(Tok::Sym(b'='))) && probe.peek(0) != b'='
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_ids_y_nombres_de_accesorios() {
        let ids = "-- ids\r\nACCESSORY_IDs = {\r\n\tACCESSORY_GOGGLES = 1,\r\n\tACCESSORY_CHARLIES_HAT = 706,\r\n}\r\n";
        let (nombres, _, _) = encoding_rs::EUC_KR.encode(
            "AccNameTable = {\n\t[ACCESSORY_IDs.ACCESSORY_GOGGLES] = \"_고글\",\n\t[ACCESSORY_IDs.ACCESSORY_CHARLIES_HAT] = \"_찰리의모자\",\n\t[ACCESSORY_IDs.NO_EXISTE] = \"_x\",\n}\n",
        );
        let mut lt = LuaTables::new();
        lt.load(ids.as_bytes()).unwrap();
        lt.load(&nombres).unwrap();
        let t = lt.table("AccNameTable").unwrap();
        assert_eq!(t.get(&Key::Int(1)).and_then(Value::as_str), Some("_고글"));
        assert_eq!(
            t.get(&Key::Int(706)).and_then(Value::as_str),
            Some("_찰리의모자")
        );
        assert_eq!(t.len(), 2, "la clave inexistente se ignora");
    }

    #[test]
    fn tablas_anidadas_posiciones_y_asignaciones_sueltas() {
        let src = br#"
            local T = { 10, 20, x = -3.5, ["y z"] = 'a\'b', sub = { true, nil, 0x1F } }
            T.extra = [[largo
            texto]]
            T[5] = "cinco" --[[ comentario
            de bloque ]]
        "#;
        let mut lt = LuaTables::new();
        lt.load(src).unwrap();
        let t = lt.table("T").unwrap();
        assert_eq!(t.get(&Key::Int(1)), Some(&Value::Num(10.0)));
        assert_eq!(t.get(&Key::Str("x".into())), Some(&Value::Num(-3.5)));
        assert_eq!(
            t.get(&Key::Str("y z".into())).and_then(Value::as_str),
            Some("a'b")
        );
        let sub = t
            .get(&Key::Str("sub".into()))
            .and_then(Value::as_table)
            .unwrap();
        assert_eq!(sub.get(&Key::Int(3)), Some(&Value::Num(31.0)));
        assert!(t
            .get(&Key::Str("extra".into()))
            .and_then(Value::as_str)
            .unwrap()
            .contains("texto"));
        assert_eq!(t.get(&Key::Int(5)).and_then(Value::as_str), Some("cinco"));
    }

    #[test]
    fn rechaza_codigo_y_bytecode() {
        let mut lt = LuaTables::new();
        assert!(lt.load(b"function f() end").is_err());
        assert!(lt.load(b"x = os.execute('rm -rf /')").is_err());
        assert!(lt.load(b"\x1bLuaQ\x00").is_err());
        assert!(lt
            .load(b"x = {{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}")
            .is_err());
    }

    #[test]
    fn load_data_salta_funciones_sin_ejecutarlas() {
        let src = br#"
            A = { x = 1 }
            function F(i)
                if A[i] == nil then return "" end
                local idx = 1
                while A[idx] ~= nil do idx = idx + 1 end
                for k, v in ipairs(A) do if v then return v end end
                repeat idx = idx - 1 until idx == 0
                return function() return 1 end
            end
            local function G() os.execute("x") end
            B = { y = A.x }
        "#;
        let mut lt = LuaTables::new();
        assert!(lt.load(src).is_err(), "load sigue siendo estricto");
        let mut lt = LuaTables::new();
        lt.load_data(src).unwrap();
        let b = lt.table("B").unwrap();
        assert_eq!(b.get(&Key::Str("y".into())), Some(&Value::Num(1.0)));
        assert!(lt.get("F").is_none() && lt.get("G").is_none());

        let mut lt = LuaTables::new();
        assert!(lt.load_data(b"function f() if x then").is_err(), "sin end");
        assert!(lt.load_data(b"os.execute('rm -rf /')").is_err());
        assert!(lt.load_data(b"\x1bLuaQ\x00").is_err());
        assert!(is_compiled(b"\x1bLuaQ\x00"));
    }

    #[test]
    fn no_se_cae_con_bytes_al_azar() {
        let base = br#"A = { B = 1, [2] = "x", { 3, 4 } } C = A.B"#.to_vec();
        let mut s = 3u32;
        for _ in 0..3000 {
            let mut d = base.clone();
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            let pos = (s as usize) % d.len();
            d[pos] = (s >> 16) as u8;
            let _ = LuaTables::new().load(&d);
        }
    }
}
