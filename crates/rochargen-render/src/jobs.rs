//! Clases de los jugadores: ID de clase de rAthena → nombre del sprite.
//!
//! Estos nombres no están en las tablas Lua del cliente (vienen fijos en el
//! ejecutable), así que el proyecto mantiene su propia lista. Son los nombres
//! de las carpetas y archivos del cliente: `data\sprite\인간족\몸통\남\검사_남.spr`.
//!
//! Las clases trascendidas usan los sprites de la clase base hasta la segunda
//! (por ejemplo, High Swordman usa los de Swordman). Las terceras
//! trascendidas usan los mismos sprites que las terceras.
//!
//! Los Doram (Summoner y Spirit Handler) son otra raza: sus cuerpos, cabezas,
//! armas y paletas están en carpetas `도람족` (ver [`race`]).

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
    (4048, "권성융합", "Star Gladiator (Union)"),
    (4049, "소울링커", "Soul Linker"),
    // Terceras clases.
    (4054, "룬나이트", "Rune Knight"),
    (4055, "워록", "Warlock"),
    (4056, "레인져", "Ranger"),
    (4057, "아크비숍", "Arch Bishop"),
    (4058, "미케닉", "Mechanic"),
    (4059, "길로틴크로스", "Guillotine Cross"),
    (4060, "룬나이트", "Rune Knight (Trans)"),
    (4061, "워록", "Warlock (Trans)"),
    (4062, "레인져", "Ranger (Trans)"),
    (4063, "아크비숍", "Arch Bishop (Trans)"),
    (4064, "미케닉", "Mechanic (Trans)"),
    (4065, "길로틴크로스", "Guillotine Cross (Trans)"),
    (4066, "가드", "Royal Guard"),
    (4067, "소서러", "Sorcerer"),
    (4068, "민스트럴", "Minstrel"),
    (4069, "원더러", "Wanderer"),
    (4070, "슈라", "Sura"),
    (4071, "제네릭", "Genetic"),
    (4072, "쉐도우체이서", "Shadow Chaser"),
    (4073, "가드", "Royal Guard (Trans)"),
    (4074, "소서러", "Sorcerer (Trans)"),
    (4075, "민스트럴", "Minstrel (Trans)"),
    (4076, "원더러", "Wanderer (Trans)"),
    (4077, "슈라", "Sura (Trans)"),
    (4078, "제네릭", "Genetic (Trans)"),
    (4079, "쉐도우체이서", "Shadow Chaser (Trans)"),
    (4080, "룬나이트쁘띠", "Rune Knight (Dragon)"),
    (4081, "룬나이트쁘띠", "Rune Knight (Trans, Dragon)"),
    (4082, "그리폰가드", "Royal Guard (Gryphon)"),
    (4083, "그리폰가드", "Royal Guard (Trans, Gryphon)"),
    (4084, "레인져늑대", "Ranger (Warg)"),
    (4085, "레인져늑대", "Ranger (Trans, Warg)"),
    (4086, "마도기어", "Mechanic (Madogear)"),
    (4087, "마도기어", "Mechanic (Trans, Madogear)"),
    // Clases extendidas.
    (4190, "슈퍼노비스", "Expanded Super Novice"),
    (4211, "kagerou", "Kagerou"),
    (4212, "oboro", "Oboro"),
    (4215, "rebellion", "Rebellion"),
    (4218, "summoner", "Summoner"),
    (4239, "성제", "Star Emperor"),
    (4240, "소울리퍼", "Soul Reaper"),
    (4243, "성제융합", "Star Emperor (Union)"),
    // Cuartas clases.
    (4252, "dragon_knight", "Dragon Knight"),
    (4253, "meister", "Meister"),
    (4254, "shadow_cross", "Shadow Cross"),
    (4255, "arch_mage", "Arch Mage"),
    (4256, "cardinal", "Cardinal"),
    (4257, "windhawk", "Windhawk"),
    (4258, "imperial_guard", "Imperial Guard"),
    (4259, "biolo", "Biolo"),
    (4260, "abyss_chaser", "Abyss Chaser"),
    // «elemetal» es como se llama en el cliente.
    (4261, "elemetal_master", "Elemental Master"),
    (4262, "inquisitor", "Inquisitor"),
    (4263, "troubadour", "Troubadour"),
    (4264, "trouvere", "Trouvere"),
    (4278, "wolf_windhawk", "Windhawk (Wolf)"),
    (4279, "meister_madogear1", "Meister (Madogear)"),
    (4280, "dragon_knight_chicken", "Dragon Knight (Gryphon)"),
    (4281, "imperial_guard_chicken", "Imperial Guard (Gryphon)"),
    (4302, "sky_emperor", "Sky Emperor"),
    (4303, "soul_ascetic", "Soul Ascetic"),
    (4304, "shinkiro", "Shinkiro"),
    (4305, "shiranui", "Shiranui"),
    (4306, "night_watch", "Night Watch"),
    (4307, "hyper_novice", "Hyper Novice"),
    (4308, "spirit_handler", "Spirit Handler"),
    (4316, "sky_emperor2", "Sky Emperor (Union)"),
];

/// Raza de una clase: la carpeta de sus sprites y paletas.
pub fn race(job: u32) -> Race {
    match job {
        4218 | 4308 => Race::Doram,
        _ => Race::Human,
    }
}

/// Raza del personaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Race {
    Human,
    Doram,
}

impl Race {
    /// Carpeta de sprites (`data\sprite\<carpeta>\몸통\…`).
    pub fn folder(self) -> &'static str {
        match self {
            Race::Human => "인간족",
            Race::Doram => "도람족",
        }
    }

    /// Paleta del cuerpo para un color de ropa.
    pub fn body_palette(self, job: &str, sex: &str, color: u32) -> String {
        match self {
            Race::Human => format!("data\\palette\\몸\\{job}_{sex}_{color}.pal"),
            Race::Doram => format!("data\\palette\\도람족\\body\\{job}_{sex}_{color}.pal"),
        }
    }

    /// Paleta del pelo.
    pub fn hair_palette(self, style: u32, sex: &str, color: u32) -> String {
        match self {
            Race::Human => format!("data\\palette\\머리\\머리{style}_{sex}_{color}.pal"),
            Race::Doram => format!("data\\palette\\도람족\\머리\\머리{style}_{sex}_{color}.pal"),
        }
    }
}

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
        // Royal Guard: sus armas están en 로얄가드 y las de grifo en 신페코로얄가드.
        4066 | 4073 => Some("로얄가드"),
        4082 | 4083 => Some("신페코로얄가드"),
        // Monturas sin armas propias: las de la clase sin montura.
        4048 => sprite_name(4047),
        4080 | 4081 => sprite_name(4054),
        4084 | 4085 => sprite_name(4056),
        4086 | 4087 => sprite_name(4058),
        4243 => sprite_name(4239),
        4278 => sprite_name(4257),
        4279 => sprite_name(4253),
        4316 => sprite_name(4302),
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
        4280 => Some("dragon_knight"),
        4281 => Some("imperial_guard"),
        _ => sprite_name(job),
    }
}

/// Carpetas donde buscar el escudo, en orden. Los clientes recientes solo
/// traen en la carpeta de las trascendidas (`로드나이트`, `팔라딘`…) los
/// escudos de ítems con vista propia; los clásicos (Guard, Buckler, Shield,
/// Mirror Shield) están en la de su clase base. Si el escudo no está en la
/// primera carpeta, se usa la siguiente.
pub fn shield_folders(job: u32) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = shield_folder(job).into_iter().collect();
    if let 4001..=4022 = job {
        if let Some(base) = shield_folder(job - 4001) {
            if !out.contains(&base) {
                out.push(base);
            }
        }
    }
    out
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
        assert_eq!(weapon_folder(4066), Some("로얄가드"));
        assert_eq!(weapon_folder(4080), Some("룬나이트"));
        assert_eq!(shield_folder(4281), Some("imperial_guard"));
        assert_eq!(shield_folders(4008), ["로드나이트", "기사"]);
        assert_eq!(shield_folders(4022), ["팔라딘", "크루세이더"]);
        assert_eq!(shield_folders(4014), ["로드나이트", "기사"]);
        assert_eq!(shield_folders(14), ["크루세이더"]);
    }

    #[test]
    fn clases_nuevas_y_doram() {
        assert_eq!(sprite_name(4252), Some("dragon_knight"));
        assert_eq!(sprite_name(4060), sprite_name(4054), "tercera trascendida");
        assert_eq!(race(4218), Race::Doram);
        assert_eq!(race(4308).folder(), "도람족");
        assert_eq!(race(4252), Race::Human);
        assert_eq!(
            Race::Doram.hair_palette(3, "여", 2),
            "data\\palette\\도람족\\머리\\머리3_여_2.pal"
        );
        assert!(
            JOBS.windows(2).all(|w| w[0].0 < w[1].0),
            "IDs repetidos o desordenados"
        );
    }
}
