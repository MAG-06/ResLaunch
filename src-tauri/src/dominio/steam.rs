//! Lectura de los datos de Steam, todo puro (sin disco ni WinAPI).
//!
//! - Tipos del contrato: [`JuegoSteam`], [`BibliotecaSteam`].
//! - Lector KeyValues propio ([`parsear`]) para `libraryfolders.vdf` y los
//!   `appmanifest_*.acf`. Soporta comillas con escapes (`\\`, `\"`, `\t`,
//!   `\n`), bloques anidados, claves sin importar mayúsculas, comentarios
//!   `//`, CRLF y un BOM al principio; lo que no entiende lo salta.
//! - Filtros: un `appid` es solo dígitos ([`appid_valido`]); se descartan
//!   Proton, el runtime de Linux y los redistribuibles ([`es_juego`]); y un
//!   `installdir` no puede salirse de `common` ([`installdir_seguro`]).
//! - [`candidatos_portada`]: nombres de portada en orden de preferencia
//!   (horizontal antes que vertical).

use serde::Serialize;

/// Un juego instalado de Steam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JuegoSteam {
    pub appid: String,
    pub nombre: String,
}

/// Estado de la lectura de la biblioteca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoBiblioteca {
    Ok,
    SinSteam,
}

/// Lo que responde `listar_juegos_steam`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BibliotecaSteam {
    pub estado: EstadoBiblioteca,
    /// Ruta completa de `steam.exe` (con `\`), o `null` sin Steam.
    pub ruta_steam: Option<String>,
    pub juegos: Vec<JuegoSteam>,
}

impl BibliotecaSteam {
    /// Sin Steam: estado `sin_steam`, sin ruta y lista vacía (no es error).
    pub fn sin_steam() -> Self {
        Self {
            estado: EstadoBiblioteca::SinSteam,
            ruta_steam: None,
            juegos: Vec::new(),
        }
    }

    /// Con Steam: estado `ok`, con la ruta de `steam.exe` y la lista (que
    /// puede venir vacía).
    pub fn ok(ruta_steam: String, juegos: Vec<JuegoSteam>) -> Self {
        Self {
            estado: EstadoBiblioteca::Ok,
            ruta_steam: Some(ruta_steam),
            juegos,
        }
    }
}

// ---------- Lector KeyValues (VDF/ACF) ----------

/// Un valor de un archivo KeyValues: texto (hoja) u objeto (pares en orden).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vdf {
    Texto(String),
    Objeto(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Primer valor hijo con esa clave, sin importar mayúsculas.
    pub fn get(&self, clave: &str) -> Option<&Vdf> {
        match self {
            Vdf::Objeto(pares) => pares
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(clave))
                .map(|(_, v)| v),
            Vdf::Texto(_) => None,
        }
    }

    /// El texto, si es una hoja.
    pub fn texto(&self) -> Option<&str> {
        match self {
            Vdf::Texto(t) => Some(t),
            Vdf::Objeto(_) => None,
        }
    }

    /// Los pares, si es objeto (si no, vacío).
    pub fn pares(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Objeto(pares) => pares,
            Vdf::Texto(_) => &[],
        }
    }
}

enum Token {
    Texto(String),
    Abre,
    Cierra,
}

fn tokenizar(texto: &str) -> Vec<Token> {
    let chars: Vec<char> = texto.chars().collect();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '{' {
            tokens.push(Token::Abre);
            i += 1;
        } else if c == '}' {
            tokens.push(Token::Cierra);
            i += 1;
        } else if c == '"' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    s.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        '\\' => '\\',
                        '"' => '"',
                        otro => otro,
                    });
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            i += 1; // comilla de cierre (o fin del texto)
            tokens.push(Token::Texto(s));
        } else {
            // palabra sin comillas (p. ej. una clave tipo `StateFlags`).
            let mut s = String::new();
            while i < chars.len() {
                let n = chars[i];
                if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                    break;
                }
                if n == '/' && chars.get(i + 1) == Some(&'/') {
                    break;
                }
                s.push(n);
                i += 1;
            }
            tokens.push(Token::Texto(s));
        }
    }
    tokens
}

/// Parsea pares hasta un `}` o el final. Devuelve los pares y cuántos tokens
/// consumió (incluido el `}`).
fn parsear_pares(tokens: &[Token]) -> (Vec<(String, Vdf)>, usize) {
    let mut pares = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::Cierra => {
                i += 1;
                break;
            }
            // Un `{` sin clave delante: se ignora para no trabarse.
            Token::Abre => i += 1,
            Token::Texto(clave) => {
                i += 1;
                match tokens.get(i) {
                    Some(Token::Abre) => {
                        i += 1;
                        let (hijos, usados) = parsear_pares(&tokens[i..]);
                        i += usados;
                        pares.push((clave.clone(), Vdf::Objeto(hijos)));
                    }
                    Some(Token::Texto(valor)) => {
                        pares.push((clave.clone(), Vdf::Texto(valor.clone())));
                        i += 1;
                    }
                    Some(Token::Cierra) => {
                        i += 1;
                        break;
                    }
                    None => break,
                }
            }
        }
    }
    (pares, i)
}

/// Parsea un texto KeyValues a un objeto (quita el BOM si lo hay). En el nivel
/// superior una llave suelta se ignora y el parseo sigue (tolerante a basura).
pub fn parsear(texto: &str) -> Vdf {
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let tokens = tokenizar(texto);
    let mut pares = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::Abre | Token::Cierra => i += 1,
            Token::Texto(clave) => {
                i += 1;
                match tokens.get(i) {
                    Some(Token::Abre) => {
                        i += 1;
                        let (hijos, usados) = parsear_pares(&tokens[i..]);
                        i += usados;
                        pares.push((clave.clone(), Vdf::Objeto(hijos)));
                    }
                    Some(Token::Texto(valor)) => {
                        pares.push((clave.clone(), Vdf::Texto(valor.clone())));
                        i += 1;
                    }
                    // Clave sin valor antes de una llave de cierre: se salta.
                    Some(Token::Cierra) => i += 1,
                    None => break,
                }
            }
        }
    }
    Vdf::Objeto(pares)
}

// ---------- appmanifest_*.acf ----------

/// Lo que interesa de un `appmanifest_<appid>.acf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifiestoAcf {
    pub appid: String,
    pub nombre: String,
    pub installdir: String,
    /// `StateFlags & 4` (bit "totalmente instalado").
    pub instalado: bool,
}

/// Lee un `.acf`. `None` si no tiene `AppState` o le falta el `appid`.
pub fn leer_manifiesto(texto: &str) -> Option<ManifiestoAcf> {
    let app = parsear(texto);
    let app = app.get("AppState")?;
    let appid = app.get("appid").and_then(Vdf::texto)?.trim().to_string();
    if appid.is_empty() {
        return None;
    }
    let nombre = app
        .get("name")
        .and_then(Vdf::texto)
        .unwrap_or_default()
        .trim()
        .to_string();
    let installdir = app
        .get("installdir")
        .and_then(Vdf::texto)
        .unwrap_or_default()
        .trim()
        .to_string();
    let flags = app
        .get("StateFlags")
        .and_then(Vdf::texto)
        .and_then(|t| t.trim().parse::<u64>().ok())
        .unwrap_or(0);
    Some(ManifiestoAcf {
        appid,
        nombre,
        installdir,
        instalado: flags & 4 == 4,
    })
}

// ---------- libraryfolders.vdf ----------

/// Rutas de las bibliotecas de `libraryfolders.vdf`. Soporta el formato
/// nuevo (cada índice es un objeto con `path`) y el viejo (índice numérico →
/// ruta de texto). Las claves no numéricas sin `path` (p. ej.
/// `TimeNextStatsReport`) se ignoran.
///
/// `None` si el texto no tiene la clave `libraryfolders` (no se pudo
/// interpretar); `Some(vec)` si sí (el `vec` puede venir vacío).
pub fn rutas_de_bibliotecas(texto: &str) -> Option<Vec<String>> {
    let vdf = parsear(texto);
    let lista = vdf.get("libraryfolders")?;
    let mut rutas = Vec::new();
    for (clave, valor) in lista.pares() {
        if let Some(path) = valor.get("path").and_then(Vdf::texto) {
            let path = path.trim();
            if !path.is_empty() {
                rutas.push(path.to_string());
            }
        } else if !clave.is_empty()
            && clave.bytes().all(|b| b.is_ascii_digit())
            && let Some(ruta) = valor.texto()
        {
            let ruta = ruta.trim();
            if !ruta.is_empty() {
                rutas.push(ruta.to_string());
            }
        }
    }
    Some(rutas)
}

// ---------- Filtros ----------

/// Un `appid` válido es uno o más dígitos ASCII.
pub fn appid_valido(appid: &str) -> bool {
    !appid.is_empty() && appid.bytes().all(|b| b.is_ascii_digit())
}

/// Un `installdir` tiene que ser un solo tramo de carpeta: no vacío, sin
/// separadores (`\` `/`), sin unidad (`:`) y sin tramos `.`/`..`.
pub fn installdir_seguro(installdir: &str) -> bool {
    let dir = installdir.trim();
    !dir.is_empty() && !dir.contains(['\\', '/', ':']) && dir != "." && dir != ".."
}

/// Appids que no son juegos del usuario (runtimes y redistribuibles).
const APPIDS_NO_JUEGO: &[&str] = &[
    "228980",  // Steamworks Common Redistributables
    "1070560", // Steam Linux Runtime 1.0 (scout)
    "1391110", // Steam Linux Runtime 2.0 (soldier)
    "1628350", // Steam Linux Runtime 3.0 (sniper)
    "1493710", // Proton Experimental
];

/// `true` si el nombre es una versión de Proton (patrón exacto, para no
/// descartar juegos que apenas empiecen con "Proton").
fn es_proton(nombre: &str) -> bool {
    match nombre.strip_prefix("Proton ") {
        Some(resto) => {
            resto.starts_with(|c: char| c.is_ascii_digit())
                || resto == "Experimental"
                || resto == "Hotfix"
                || resto == "Next"
                || resto.starts_with("EasyAntiCheat")
        }
        None => false,
    }
}

/// `true` si `appid`/`nombre` corresponden a un juego de verdad (no un
/// runtime ni un redistribuible). Sin internet: lista propia.
pub fn es_juego(appid: &str, nombre: &str) -> bool {
    let nombre = nombre.trim();
    !(APPIDS_NO_JUEGO.contains(&appid.trim())
        || es_proton(nombre)
        || nombre.starts_with("Steam Linux Runtime")
        || nombre.contains("Steamworks Common Redistributables"))
}

// ---------- Portadas ----------

/// Idiomas que se prueban en los nombres de portada con `_<idioma>`.
const IDIOMAS: &[&str] = &["english", "spanish", "latam"];

/// Nombres de archivo de portada en orden de preferencia: horizontal
/// (`library_header`, `header`) antes que vertical (`library_600x900`) y, al
/// final, la cápsula. El adaptador los busca en `<appid>\` y en sus carpetas
/// `<hash>`. Nunca incluye el ícono (`<40 hex>.jpg`), `library_hero*`,
/// `logo.png` ni `markers.svg`.
pub fn candidatos_portada() -> Vec<String> {
    let mut nombres = vec!["library_header.jpg".to_string(), "header.jpg".to_string()];
    for idioma in IDIOMAS {
        nombres.push(format!("header_{idioma}.jpg"));
    }
    nombres.push("library_600x900.jpg".to_string());
    for idioma in IDIOMAS {
        nombres.push(format!("library_600x900_{idioma}.jpg"));
    }
    nombres.push("library_capsule.jpg".to_string());
    nombres
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn biblioteca_serializa_segun_el_contrato() {
        assert_eq!(
            serde_json::to_value(BibliotecaSteam::sin_steam()).unwrap(),
            json!({ "estado": "sin_steam", "ruta_steam": null, "juegos": [] })
        );
        let ok = BibliotecaSteam::ok(
            r"C:\Steam\steam.exe".into(),
            vec![JuegoSteam {
                appid: "400".into(),
                nombre: "Portal".into(),
            }],
        );
        assert_eq!(
            serde_json::to_value(ok).unwrap(),
            json!({
                "estado": "ok",
                "ruta_steam": r"C:\Steam\steam.exe",
                "juegos": [ { "appid": "400", "nombre": "Portal" } ]
            })
        );
    }

    #[test]
    fn vdf_comillas_escapes_y_anidado() {
        let texto = r#"
            "AppState"
            {
                "appid"    "220"
                "name"     "Half-Life 2: \"Lost Coast\""
                "installdir"  "Half-Life 2"
                "UserConfig" { "language" "spanish" }
            }
        "#;
        let v = parsear(texto);
        let app = v.get("appstate").unwrap(); // sin importar mayúsculas
        assert_eq!(app.get("appid").unwrap().texto(), Some("220"));
        assert_eq!(
            app.get("name").unwrap().texto(),
            Some(r#"Half-Life 2: "Lost Coast""#)
        );
        assert_eq!(
            app.get("UserConfig")
                .unwrap()
                .get("language")
                .unwrap()
                .texto(),
            Some("spanish")
        );
    }

    #[test]
    fn vdf_con_bom_comentarios_y_crlf() {
        let texto =
            "\u{feff}\"AppState\"\r\n{\r\n// un comentario\r\n\"appid\" \"10\" // otro\r\n}\r\n";
        let v = parsear(texto);
        assert_eq!(
            v.get("AppState").unwrap().get("appid").unwrap().texto(),
            Some("10")
        );
    }

    #[test]
    fn vdf_basura_no_revienta() {
        // Llaves sueltas y una clave sin valor al final: no entra en pánico.
        let v = parsear("} } \"a\" \"1\" \"huerfana\"");
        assert_eq!(v.get("a").unwrap().texto(), Some("1"));
    }

    #[test]
    fn manifiesto_instalado_y_no_instalado() {
        let base = |flags: &str| {
            format!(
                r#""AppState" {{ "appid" "400" "name" "Portal" "installdir" "Portal" "StateFlags" "{flags}" }}"#
            )
        };
        let m = leer_manifiesto(&base("4")).unwrap();
        assert_eq!(m.appid, "400");
        assert_eq!(m.nombre, "Portal");
        assert_eq!(m.installdir, "Portal");
        assert!(m.instalado);
        // 6 = 4|2 (instalado + actualización pendiente): sigue instalado.
        assert!(leer_manifiesto(&base("6")).unwrap().instalado);
        // 2 = solo actualización, sin el bit 4.
        assert!(!leer_manifiesto(&base("2")).unwrap().instalado);
        // Sin StateFlags: no instalado.
        assert!(
            !leer_manifiesto(r#""AppState" { "appid" "1" "name" "X" "installdir" "X" }"#)
                .unwrap()
                .instalado
        );
    }

    #[test]
    fn manifiesto_sin_appstate_o_sin_appid_es_none() {
        assert!(leer_manifiesto(r#""Otra" { "appid" "1" }"#).is_none());
        assert!(leer_manifiesto(r#""AppState" { "name" "X" }"#).is_none());
        assert!(leer_manifiesto("no es un acf").is_none());
    }

    #[test]
    fn bibliotecas_formato_nuevo_y_viejo() {
        let nuevo = r#"
            "libraryfolders"
            {
                "0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "400" "100" } }
                "1" { "path" "D:\\SteamLibrary" }
            }
        "#;
        assert_eq!(
            rutas_de_bibliotecas(nuevo),
            Some(vec![
                r"C:\Program Files (x86)\Steam".to_string(),
                r"D:\SteamLibrary".to_string()
            ])
        );

        let viejo = r#"
            "LibraryFolders"
            {
                "TimeNextStatsReport" "123456"
                "ContentStatsID" "-789"
                "1" "D:\\SteamLibrary"
            }
        "#;
        assert_eq!(
            rutas_de_bibliotecas(viejo),
            Some(vec![r"D:\SteamLibrary".to_string()])
        );
        // Sin la clave `libraryfolders`: None (no se pudo interpretar).
        assert_eq!(rutas_de_bibliotecas("nada"), None);
        assert_eq!(rutas_de_bibliotecas("basura } { \"x\" \"1\""), None);
        // Con la clave pero sin entradas de biblioteca: Some vacío.
        assert_eq!(
            rutas_de_bibliotecas(r#""libraryfolders" { "TimeNextStatsReport" "1" }"#),
            Some(Vec::new())
        );
    }

    #[test]
    fn appid_solo_digitos() {
        for bueno in ["400", "1086940", "0"] {
            assert!(appid_valido(bueno), "{bueno}");
        }
        for malo in ["", "40a", "-1", "4 0", " 400", "x"] {
            assert!(!appid_valido(malo), "{malo}");
        }
    }

    #[test]
    fn installdir_de_un_solo_tramo() {
        for bueno in ["Portal", "Half-Life 2", "Baldurs Gate 3"] {
            assert!(installdir_seguro(bueno), "{bueno}");
        }
        for malo in ["", "   ", "..", ".", r"..\Windows", "a/b", r"C:\x", "C:x"] {
            assert!(!installdir_seguro(malo), "{malo}");
        }
    }

    #[test]
    fn descarta_runtimes_y_redistribuibles_pero_no_juegos() {
        // Juegos de verdad.
        assert!(es_juego("400", "Portal"));
        assert!(es_juego("1086940", "Baldur's Gate 3"));
        assert!(es_juego("12345", "Proton Drive")); // no es un Proton real
        assert!(es_juego("12345", "Protonwar"));
        // No juegos.
        assert!(!es_juego("228980", "Steamworks Common Redistributables"));
        assert!(!es_juego("1070560", "Steam Linux Runtime 1.0 (scout)"));
        assert!(!es_juego("999", "Steam Linux Runtime 3.0 (sniper)"));
        assert!(!es_juego("1493710", "Proton Experimental"));
        assert!(!es_juego("999", "Proton 9.0 (Beta)"));
        assert!(!es_juego("999", "Proton Hotfix"));
        assert!(!es_juego("999", "Proton EasyAntiCheat Runtime"));
    }

    #[test]
    fn candidatos_en_orden_con_idiomas() {
        let c = candidatos_portada();
        assert_eq!(c[0], "library_header.jpg");
        assert_eq!(c[1], "header.jpg");
        assert_eq!(c[2], "header_english.jpg");
        // la horizontal (library_header/header) va antes que la vertical.
        let pos = |n: &str| c.iter().position(|x| x == n).unwrap();
        assert!(pos("library_header.jpg") < pos("library_600x900.jpg"));
        assert!(pos("header.jpg") < pos("library_600x900.jpg"));
        assert!(pos("library_600x900.jpg") < pos("library_capsule.jpg"));
        assert!(c.contains(&"library_600x900_spanish.jpg".to_string()));
        // nunca el ícono, el hero ni el logo.
        assert!(!c.iter().any(|n| n.contains("hero") || n.contains("logo")));
    }
}
