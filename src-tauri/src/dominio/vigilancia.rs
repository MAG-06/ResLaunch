//! Vigilancia de un juego por **carpeta**: cuando no se dijo qué proceso
//! mirar y el juego se lanza con Steam, se vigila el conjunto de `.exe` de la
//! carpeta del juego, no un solo nombre. Todo puro (sin disco ni WinAPI).
//!
//! - [`appid_de_lanzamiento`] decide si aplica el modo carpeta y saca el
//!   `appid` de `-applaunch`.
//! - [`es_ayudante`] (instaladores, reportes de error, anti-cheat) se quitan
//!   del conjunto; [`es_generico`] (`launcher.exe`, `game.exe`…) se quedan,
//!   pero la foto previa al lanzar los descarta si ya estaban abiertos.
//! - [`procesos_del_juego`] dice, para una foto de procesos, cuáles son del
//!   juego.

use super::{appid_valido, mismo_proceso};

/// El conjunto de procesos que cuentan como "el juego".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConjuntoJuego {
    /// Nombres de `.exe` de la carpeta del juego (ya sin ayudantes).
    pub exes: Vec<String>,
    /// Procesos de nombre genérico que ya estaban abiertos **antes** de lanzar
    /// (para no contarlos como el juego). `None` si la foto previa falló: en
    /// ese caso los nombres genéricos se ignoran (solo detectan los propios).
    pub genericos_previos: Option<Vec<(u32, String)>>,
}

/// Nombres de proceso demasiado genéricos para fiarse de ellos a secas.
const GENERICOS: &[&str] = &[
    "launcher.exe",
    "game.exe",
    "start.exe",
    "play.exe",
    "run.exe",
    "launch.exe",
];

/// Ayudantes exactos que no son el juego.
const AYUDANTES: &[&str] = &[
    // Anti-cheat
    "easyanticheat.exe",
    "easyanticheat_setup.exe",
    "beservice.exe",
    "battleye.exe",
    "vgc.exe",
    "vgtray.exe",
    "start_protected_game.exe",
    // Reportes de error
    "crashreportclient.exe",
    "crashreporter.exe",
    "crashhandler.exe",
    "unitycrashhandler64.exe",
    "unitycrashhandler32.exe",
    // Instaladores / requisitos
    "setup.exe",
    "dxsetup.exe",
    "oalinst.exe",
    "vc_redist.x64.exe",
    "vc_redist.x86.exe",
];

/// `appid` si el juego se vigila por carpeta: `proceso_vigilar` vacío, el
/// nombre de archivo de `ruta_exe` es `steam.exe` (comparado con
/// [`mismo_proceso`], sin importar mayúsculas; no vale que solo "termine en"
/// steam.exe, p. ej. `mysteam.exe`) y `argumentos` trae `-applaunch <appid>`
/// (en cualquier mayúscula y con más argumentos alrededor). Si no, `None` (el
/// camino de hoy, por nombre).
pub fn appid_de_lanzamiento(
    ruta_exe: &str,
    proceso_vigilar: &str,
    argumentos: &str,
) -> Option<String> {
    if !proceso_vigilar.trim().is_empty() {
        return None;
    }
    if !mismo_proceso(nombre_de_archivo(ruta_exe), "steam.exe") {
        return None;
    }
    let mut partes = argumentos.split_whitespace();
    while let Some(parte) = partes.next() {
        if parte.eq_ignore_ascii_case("-applaunch") {
            let appid = partes.next()?;
            return appid_valido(appid).then(|| appid.to_string());
        }
    }
    None
}

/// `true` si el nombre es demasiado genérico (hay que apoyarse en la foto
/// previa para saber si es el juego).
pub fn es_generico(nombre: &str) -> bool {
    let n = nombre.trim().to_lowercase();
    GENERICOS.contains(&n.as_str())
}

/// `true` si el `.exe` es un ayudante (no el juego): instalador, reporte de
/// error o anti-cheat.
pub fn es_ayudante(nombre: &str) -> bool {
    let n = nombre.trim().to_lowercase();
    AYUDANTES.contains(&n.as_str())
        || n.starts_with("unins")
        || n.starts_with("vcredist")
        || n.starts_with("vc_redist")
        || n.starts_with("ueprereqsetup")
        || n.starts_with("ue4prereqsetup")
        || n.starts_with("dotnet")
        || n.contains("crashpad")
        || n.contains("crashreport")
        || n.contains("crashsender")
}

/// Quita los ayudantes y deja nombres únicos (sin importar mayúsculas),
/// ordenados para que el resultado sea estable.
pub fn exes_sin_ayudantes(nombres: Vec<String>) -> Vec<String> {
    let mut limpios: Vec<String> = Vec::new();
    for nombre in nombres {
        let nombre = nombre.trim();
        if nombre.is_empty() || es_ayudante(nombre) {
            continue;
        }
        if !limpios.iter().any(|otro| mismo_proceso(otro, nombre)) {
            limpios.push(nombre.to_string());
        }
    }
    limpios.sort_by_key(|n| n.to_lowercase());
    limpios
}

/// `true` si `nombre` está en el conjunto de `.exe` del juego.
fn en_conjunto(exes: &[String], nombre: &str) -> bool {
    exes.iter().any(|exe| mismo_proceso(exe, nombre))
}

/// De una foto de procesos, los que son del juego: están en el conjunto y, si
/// el nombre es genérico, no estaban ya abiertos antes de lanzar.
pub fn procesos_del_juego(foto: &[(u32, String)], conjunto: &ConjuntoJuego) -> Vec<(u32, String)> {
    foto.iter()
        .filter(|(pid, nombre)| {
            if !en_conjunto(&conjunto.exes, nombre) {
                return false;
            }
            if !es_generico(nombre) {
                return true;
            }
            match &conjunto.genericos_previos {
                // La foto previa falló: no contamos ningún genérico.
                None => false,
                // Genérico que ya estaba antes de lanzar: no es el juego.
                Some(previos) => !previos
                    .iter()
                    .any(|(ppid, pnombre)| ppid == pid && mismo_proceso(pnombre, nombre)),
            }
        })
        .cloned()
        .collect()
}

/// Los procesos de nombre genérico y dentro del conjunto que hay en la foto
/// (para la foto previa al lanzar).
pub fn genericos_en(foto: &[(u32, String)], exes: &[String]) -> Vec<(u32, String)> {
    foto.iter()
        .filter(|(_, nombre)| en_conjunto(exes, nombre) && es_generico(nombre))
        .cloned()
        .collect()
}

/// Último tramo de una ruta (acepta `\` y `/`).
fn nombre_de_archivo(ruta: &str) -> &str {
    ruta.trim().rsplit(['\\', '/']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appid_solo_cuando_es_steam_sin_proceso_y_con_applaunch() {
        // Caso bueno (con más argumentos alrededor y mayúsculas).
        assert_eq!(
            appid_de_lanzamiento(
                r"E:\steam\steam.exe",
                "",
                "-fullscreen -AppLaunch 400 -nochat"
            ),
            Some("400".to_string())
        );
        assert_eq!(
            appid_de_lanzamiento("C:/Steam/Steam.exe", "   ", "-applaunch 1086940"),
            Some("1086940".to_string())
        );
        // Con proceso_vigilar puesto: no aplica (camino por nombre).
        assert_eq!(
            appid_de_lanzamiento(r"E:\steam\steam.exe", "Brawlhalla.exe", "-applaunch 400"),
            None
        );
        // No es steam.exe.
        assert_eq!(
            appid_de_lanzamiento(r"C:\Juegos\juego.exe", "", "-applaunch 400"),
            None
        );
        // Sin -applaunch, o con appid no numérico, o sin appid después.
        assert_eq!(
            appid_de_lanzamiento(r"E:\steam\steam.exe", "", "-bigpicture"),
            None
        );
        assert_eq!(
            appid_de_lanzamiento(r"E:\steam\steam.exe", "", "-applaunch abc"),
            None
        );
        assert_eq!(
            appid_de_lanzamiento(r"E:\steam\steam.exe", "", "-applaunch"),
            None
        );
    }

    #[test]
    fn steam_exe_por_nombre_de_archivo_no_por_terminacion() {
        // El nombre de archivo es `steam.exe` sin importar mayúsculas: aplica.
        assert_eq!(
            appid_de_lanzamiento(r"C:\Steam\STEAM.EXE", "", "-applaunch 400"),
            Some("400".to_string())
        );
        // Solo "terminan en" steam.exe, pero el nombre de archivo no lo es: no
        // aplican, siguen el camino por nombre.
        assert_eq!(
            appid_de_lanzamiento(r"C:\x\mysteam.exe", "", "-applaunch 400"),
            None
        );
        assert_eq!(
            appid_de_lanzamiento(r"C:\x\notsteam.exe", "", "-applaunch 400"),
            None
        );
    }

    #[test]
    fn genericos_y_ayudantes() {
        assert!(es_generico("Launcher.exe"));
        assert!(es_generico("game.exe"));
        assert!(!es_generico("Brawlhalla.exe"));

        assert!(es_ayudante("EasyAntiCheat.exe"));
        assert!(es_ayudante("UnityCrashHandler64.exe"));
        assert!(es_ayudante("unins000.exe"));
        assert!(es_ayudante("vc_redist.x64.exe"));
        assert!(es_ayudante("UE4PrereqSetup_x64.exe"));
        assert!(es_ayudante("something-CrashReport.exe"));
        assert!(!es_ayudante("Brawlhalla.exe"));
        assert!(!es_ayudante("game.exe"));
    }

    #[test]
    fn exes_sin_ayudantes_quita_y_deduplica() {
        let limpios = exes_sin_ayudantes(vec![
            "Game.exe".into(),
            "EasyAntiCheat.exe".into(),
            "game.exe".into(), // repetido salvo mayúsculas
            "CrashReportClient.exe".into(),
            "Brawlhalla.exe".into(),
            "   ".into(),
        ]);
        assert_eq!(limpios, vec!["Brawlhalla.exe", "Game.exe"]);
    }

    fn foto() -> Vec<(u32, String)> {
        vec![
            (10, "Brawlhalla.exe".into()),
            (20, "launcher.exe".into()),
            (30, "steam.exe".into()),
        ]
    }

    #[test]
    fn procesos_del_juego_propio_siempre_cuenta() {
        let conjunto = ConjuntoJuego {
            exes: vec!["Brawlhalla.exe".into()],
            genericos_previos: Some(vec![]),
        };
        assert_eq!(
            procesos_del_juego(&foto(), &conjunto),
            vec![(10, "Brawlhalla.exe".to_string())]
        );
    }

    #[test]
    fn generico_ya_abierto_no_cuenta_pero_uno_nuevo_si() {
        let exes = vec!["launcher.exe".to_string()];
        // launcher.exe con pid 20 ya estaba antes: no cuenta.
        let conjunto = ConjuntoJuego {
            exes: exes.clone(),
            genericos_previos: Some(vec![(20, "launcher.exe".into())]),
        };
        assert!(procesos_del_juego(&foto(), &conjunto).is_empty());
        // El mismo nombre con otro pid (99) sí cuenta.
        let foto_nueva = vec![(99, "launcher.exe".to_string())];
        assert_eq!(
            procesos_del_juego(&foto_nueva, &conjunto),
            vec![(99, "launcher.exe".to_string())]
        );
    }

    #[test]
    fn sin_foto_previa_se_ignoran_los_genericos() {
        let conjunto = ConjuntoJuego {
            exes: vec!["launcher.exe".into(), "Brawlhalla.exe".into()],
            genericos_previos: None,
        };
        // Solo el propio; el genérico se ignora.
        assert_eq!(
            procesos_del_juego(&foto(), &conjunto),
            vec![(10, "Brawlhalla.exe".to_string())]
        );
    }

    #[test]
    fn genericos_en_la_foto_para_la_previa() {
        let exes = vec!["launcher.exe".to_string(), "Brawlhalla.exe".to_string()];
        assert_eq!(
            genericos_en(&foto(), &exes),
            vec![(20, "launcher.exe".to_string())]
        );
    }
}
