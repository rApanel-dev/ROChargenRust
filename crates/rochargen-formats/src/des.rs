//! Cifrado de los archivos dentro de un GRF.
//!
//! Gravity usa una variante de DES de **una sola ronda y sin clave** (la
//! subclave es cero) sobre bloques de 8 bytes. Las tablas (IP, FP, E, P y las
//! cajas S) son las del DES estándar (FIPS 46-3). Como es una red de Feistel de
//! una ronda sin intercambio de mitades, cifrar y descifrar son la misma
//! operación: aplicarla dos veces devuelve el bloque original.
//!
//! Hay dos modos:
//! - **Solo cabecera** ([`decode_header`]): los primeros 20 bloques.
//! - **Mezclado** ([`decode_mixed`]): los primeros 20 bloques, luego uno de
//!   cada `ciclo` bloques (el ciclo depende del tamaño del archivo) y, entre
//!   los bloques en claro, uno de cada 7 con los bytes reordenados.

/// Permutación inicial.
const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, //
    62, 54, 46, 38, 30, 22, 14, 6, 64, 56, 48, 40, 32, 24, 16, 8, //
    57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, //
    61, 53, 45, 37, 29, 21, 13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];

/// Permutación final (inversa de IP).
const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, //
    38, 6, 46, 14, 54, 22, 62, 30, 37, 5, 45, 13, 53, 21, 61, 29, //
    36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27, //
    34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];

/// Expansión de la mitad derecha (32 → 48 bits).
const E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, //
    16, 17, 18, 19, 20, 21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];

/// Permutación P de la salida de las cajas S.
const P: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, //
    2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6, 22, 11, 4, 25,
];

/// Cajas S estándar: 8 cajas de 4 filas × 16 columnas (fila mayor).
const S: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, //
        0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11, 9, 5, 3, 8, //
        4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, //
        15, 12, 8, 2, 4, 9, 1, 7, 5, 11, 3, 14, 10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, //
        3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1, 10, 6, 9, 11, 5, //
        0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, //
        13, 8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, //
        13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11, 15, 1, //
        13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, //
        1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, //
        13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10, 14, 9, //
        10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, //
        3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11, 12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, //
        14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10, 3, 9, 8, 6, //
        4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, //
        11, 8, 12, 7, 1, 14, 2, 13, 6, 15, 0, 9, 10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, //
        10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11, 3, 8, //
        9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, //
        4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7, 6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, //
        13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15, 8, 6, //
        1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, //
        6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, //
        1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14, 9, 2, //
        7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, //
        2, 1, 14, 7, 4, 10, 8, 13, 15, 12, 9, 0, 3, 5, 6, 11,
    ],
];

/// Bit `bit` (0 = el más significativo del primer byte).
fn bit(block: &[u8; 8], bit: usize) -> bool {
    block[bit / 8] & (0x80 >> (bit % 8)) != 0
}

fn permute(block: &[u8; 8], table: &[u8; 64]) -> [u8; 8] {
    let mut out = [0u8; 8];
    for (i, &src) in table.iter().enumerate() {
        if bit(block, src as usize - 1) {
            out[i / 8] |= 0x80 >> (i % 8);
        }
    }
    out
}

/// Caja S `k` aplicada a un valor de 6 bits.
fn sbox(k: usize, six: u8) -> u8 {
    let row = ((six >> 4) & 0b10) | (six & 0b1);
    let col = (six >> 1) & 0x0f;
    S[k][(row * 16 + col) as usize]
}

/// La única ronda: L ^= P(S(E(R))), con subclave cero.
fn round(block: &mut [u8; 8]) {
    let mut sboxed: u32 = 0;
    for group in 0..8 {
        let mut six = 0u8;
        for t in 0..6 {
            let r = E[group * 6 + t] as usize; // bit 1..32 de la mitad derecha
            six = (six << 1) | u8::from(bit(block, 32 + r - 1));
        }
        sboxed = (sboxed << 4) | u32::from(sbox(group, six));
    }

    let mut permuted: u32 = 0;
    for (i, &src) in P.iter().enumerate() {
        if sboxed & (1 << (32 - u32::from(src))) != 0 {
            permuted |= 1 << (31 - i);
        }
    }

    for (b, p) in block[..4].iter_mut().zip(permuted.to_be_bytes()) {
        *b ^= p;
    }
}

/// Descifra (o cifra: es la misma operación) un bloque de 8 bytes.
pub fn decrypt_block(block: &mut [u8; 8]) {
    let mut b = permute(block, &IP);
    round(&mut b);
    *block = permute(&b, &FP);
}

fn block_at(buf: &mut [u8], i: usize) -> &mut [u8; 8] {
    (&mut buf[i * 8..i * 8 + 8])
        .try_into()
        .expect("bloque de 8 bytes")
}

/// Reemplazo de bytes del último byte de un bloque reordenado (es su propia inversa).
fn substitute(b: u8) -> u8 {
    match b {
        0x00 => 0x2B,
        0x2B => 0x00,
        0x6C => 0x80,
        0x80 => 0x6C,
        0x01 => 0x68,
        0x68 => 0x01,
        0x48 => 0x77,
        0x77 => 0x48,
        0x60 => 0xFF,
        0xFF => 0x60,
        0xB9 => 0xC0,
        0xC0 => 0xB9,
        0xFE => 0xEB,
        0xEB => 0xFE,
        other => other,
    }
}

/// Deshace el reordenamiento de bytes de un bloque.
fn unshuffle(block: &mut [u8; 8]) {
    let s = *block;
    *block = [s[3], s[4], s[6], s[0], s[1], s[2], s[5], substitute(s[7])];
}

/// Reordena los bytes de un bloque (inversa de [`unshuffle`]). Solo se usa
/// para generar archivos de prueba.
#[cfg(test)]
pub(crate) fn shuffle(block: &mut [u8; 8]) {
    let s = *block;
    *block = [s[3], s[4], s[5], s[0], s[1], s[6], s[2], substitute(s[7])];
}

/// Cantidad de bloques entre dos bloques cifrados, según la cantidad de
/// dígitos del tamaño comprimido.
pub fn mixed_cycle(compressed_size: u32) -> usize {
    let digits = compressed_size.to_string().len();
    match digits {
        0..=2 => 1,
        3..=4 => digits + 1,
        5..=6 => digits + 9,
        _ => digits + 15,
    }
}

/// Modo «solo cabecera»: descifra los primeros 20 bloques.
pub fn decode_header(buf: &mut [u8]) {
    let blocks = buf.len() / 8;
    for i in 0..blocks.min(20) {
        decrypt_block(block_at(buf, i));
    }
}

/// Modo «mezclado» (MIXCRYPT).
pub fn decode_mixed(buf: &mut [u8], compressed_size: u32) {
    let blocks = buf.len() / 8;
    let cycle = mixed_cycle(compressed_size);

    for i in 0..blocks.min(20) {
        decrypt_block(block_at(buf, i));
    }

    let mut plain = 0usize;
    for i in 20..blocks {
        if i.is_multiple_of(cycle) {
            decrypt_block(block_at(buf, i));
            continue;
        }
        if plain != 0 && plain.is_multiple_of(7) {
            unshuffle(block_at(buf, i));
        }
        plain += 1;
    }
}

/// Cifra en modo mezclado (inversa de [`decode_mixed`]). Solo para pruebas.
#[cfg(test)]
pub(crate) fn encode_mixed(buf: &mut [u8], compressed_size: u32) {
    let blocks = buf.len() / 8;
    let cycle = mixed_cycle(compressed_size);
    for i in 0..blocks.min(20) {
        decrypt_block(block_at(buf, i));
    }
    let mut plain = 0usize;
    for i in 20..blocks {
        if i.is_multiple_of(cycle) {
            decrypt_block(block_at(buf, i));
            continue;
        }
        if plain != 0 && plain.is_multiple_of(7) {
            shuffle(block_at(buf, i));
        }
        plain += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_fila_de_las_cajas_s_es_una_permutacion() {
        for (k, caja) in S.iter().enumerate() {
            for fila in 0..4 {
                let mut vistos = [false; 16];
                for &v in &caja[fila * 16..fila * 16 + 16] {
                    assert!(
                        !vistos[v as usize],
                        "caja S{} fila {fila}: valor {v} repetido",
                        k + 1
                    );
                    vistos[v as usize] = true;
                }
            }
        }
    }

    #[test]
    fn fp_es_la_inversa_de_ip() {
        let bloque = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];
        assert_eq!(permute(&permute(&bloque, &IP), &FP), bloque);
    }

    #[test]
    fn indexado_de_las_cajas_s_combinadas() {
        // Valores conocidos de la tabla combinada S1/S2 (S1 en el nibble alto).
        let esperado = [
            0xef, 0x03, 0x41, 0xfd, 0xd8, 0x74, 0x1e, 0x47, 0x26, 0xef, 0xfb, 0x22, 0xb3, 0xd8,
            0x84, 0x1e,
        ];
        for (x, &e) in esperado.iter().enumerate() {
            let combinado = (sbox(0, x as u8) << 4) | sbox(1, x as u8);
            assert_eq!(combinado, e, "posición {x}");
        }
    }

    #[test]
    fn cifrar_dos_veces_devuelve_el_original() {
        let original = [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x11, 0x22, 0x33];
        let mut b = original;
        decrypt_block(&mut b);
        assert_ne!(b, original);
        decrypt_block(&mut b);
        assert_eq!(b, original);
    }

    #[test]
    fn reordenar_y_deshacer() {
        let original = [0, 1, 2, 3, 4, 5, 6, 0x6C];
        let mut b = original;
        shuffle(&mut b);
        unshuffle(&mut b);
        assert_eq!(b, original);
    }

    #[test]
    fn ciclo_segun_digitos() {
        assert_eq!(mixed_cycle(9), 1);
        assert_eq!(mixed_cycle(99), 1);
        assert_eq!(mixed_cycle(100), 4);
        assert_eq!(mixed_cycle(9999), 5);
        assert_eq!(mixed_cycle(10000), 14);
        assert_eq!(mixed_cycle(999_999), 15);
        assert_eq!(mixed_cycle(1_000_000), 22);
    }

    #[test]
    fn modo_mezclado_ida_y_vuelta() {
        let mut datos: Vec<u8> = (0..4000u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect();
        let original = datos.clone();
        encode_mixed(&mut datos, 4000);
        assert_ne!(datos, original);
        decode_mixed(&mut datos, 4000);
        assert_eq!(datos, original);
    }
}
