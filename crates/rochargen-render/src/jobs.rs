//! Clases de los jugadores: ID de clase de rAthena → nombre del sprite.
//!
//! Estos nombres no están en las tablas Lua del cliente (vienen fijos en el
//! ejecutable), así que el proyecto mantiene su propia lista. Son los nombres
//! de las carpetas y archivos del cliente: `data\sprite\인간족\몸통\남\검사_남.spr`.
//!
//! Las clases trascendidas usan los sprites de la clase base hasta la segunda
//! (por ejemplo, High Swordman usa los de Swordman).

/// (ID de clase, nombre del sprite, nombre en inglés para mostrar).
pub const JOBS: &[(u32, &str, &str)] = &[
    (0, "초보자", "Novice"),
    (1, "검사", "Swordman"),
    (2, "마법사", "Mage"),
    (3, "궁수", "Archer"),
    (4, "성직자", "Acolyte"),
    (5, "상인", "Merchant"),
    (6, "도둑", "Thief"),
    (7, "기사", "Knight"),
    (8, "프리스트", "Priest"),
    (9, "위저드", "Wizard"),
    (10, "제철공", "Blacksmith"),
    (11, "헌터", "Hunter"),
    (12, "어세신", "Assassin"),
    (13, "페코페코_기사", "Knight (Peco)"),
    (14, "크루세이더", "Crusader"),
    (15, "몽크", "Monk"),
    (16, "세이지", "Sage"),
    (17, "로그", "Rogue"),
    (18, "연금술사", "Alchemist"),
    (19, "바드", "Bard"),
    (20, "무희", "Dancer"),
    (21, "신페코크루세이더", "Crusader (Peco)"),
    (22, "결혼", "Wedding"),
    (23, "슈퍼노비스", "Super Novice"),
    (24, "건너", "Gunslinger"),
    (25, "닌자", "Ninja"),
    (4001, "초보자", "High Novice"),
    (4002, "검사", "High Swordman"),
    (4003, "마법사", "High Mage"),
    (4004, "궁수", "High Archer"),
    (4005, "성직자", "High Acolyte"),
    (4006, "상인", "High Merchant"),
    (4007, "도둑", "High Thief"),
    (4008, "로드나이트", "Lord Knight"),
    (4009, "하이프리", "High Priest"),
    (4010, "하이위저드", "High Wizard"),
    (4011, "화이트스미스", "Whitesmith"),
    (4012, "스나이퍼", "Sniper"),
    (4013, "어쌔신크로스", "Assassin Cross"),
    (4014, "로드페코", "Lord Knight (Peco)"),
    (4015, "팔라딘", "Paladin"),
    (4016, "챔피온", "Champion"),
    (4017, "프로페서", "Professor"),
    (4018, "스토커", "Stalker"),
    (4019, "크리에이터", "Creator"),
    (4020, "클라운", "Clown"),
    (4021, "집시", "Gypsy"),
    (4022, "페코팔라딘", "Paladin (Peco)"),
    (4046, "태권소년", "Taekwon"),
    (4047, "권성", "Star Gladiator"),
    (4049, "소울링커", "Soul Linker"),
];

/// Nombre del sprite de una clase.
pub fn sprite_name(job: u32) -> Option<&'static str> {
    JOBS.iter()
        .find(|(id, _, _)| *id == job)
        .map(|(_, name, _)| *name)
}

/// Nombre en inglés de una clase.
pub fn display_name(job: u32) -> Option<&'static str> {
    JOBS.iter()
        .find(|(id, _, _)| *id == job)
        .map(|(_, _, name)| *name)
}

/// Carpeta de los sprites de armas de una clase
/// (`data\sprite\인간족\<carpeta>\<carpeta>_남_검.spr`).
///
/// Las trascendidas no tienen armas propias: usan las de su clase de origen
/// (Lord Knight usa las de Knight; su ID es el de la clase + 4001).
pub fn weapon_folder(job: u32) -> Option<&'static str> {
    match job {
        4001..=4022 => sprite_name(job - 4001),
        _ => sprite_name(job),
    }
}

/// Carpeta de los sprites de escudos de una clase
/// (`data\sprite\방패\<carpeta>\<carpeta>_남_가드.spr`).
///
/// Las trascendidas sí tienen escudos propios. Las montadas usan los de la
/// clase sin montura, y High Priest usa `하이프리스트` aunque su cuerpo se
/// llame `하이프리`.
pub fn shield_folder(job: u32) -> Option<&'static str> {
    match job {
        13 => Some("기사"),
        21 => Some("크루세이더"),
        4009 => Some("하이프리스트"),
        4014 => Some("로드나이트"),
        4022 => Some("팔라딘"),
        _ => sprite_name(job),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpetas_de_armas_y_escudos() {
        assert_eq!(weapon_folder(4008), Some("기사"));
        assert_eq!(weapon_folder(4014), Some("페코페코_기사"));
        assert_eq!(weapon_folder(7), Some("기사"));
        assert_eq!(shield_folder(4008), Some("로드나이트"));
        assert_eq!(shield_folder(4009), Some("하이프리스트"));
        assert_eq!(shield_folder(13), Some("기사"));
        assert_eq!(weapon_folder(9999), None);
    }
}
