//! `Steam` simulado para los tests y el feature `simulado`. No toca el
//! registro ni el disco.
//!
//! Por defecto, 3 juegos (uno sin portada). Con el feature, `lib.rs` lee la
//! variable `RESLAUNCH_SIM_STEAM` (`sin_steam`, `vacio` o `fallo`) y arma el
//! modo con [`Modo::desde_variable`].

use super::RepoPortadasMemoria;
use crate::dominio::{BibliotecaSteam, ErrorApp, JuegoSteam, appid_valido};
use crate::puertos::Steam;

/// Qué simula la biblioteca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Los 3 juegos de ejemplo.
    Juegos,
    SinSteam,
    Vacio,
    Fallo,
}

impl Modo {
    /// Mapea el valor de `RESLAUNCH_SIM_STEAM` a un modo. Sin valor (o uno
    /// desconocido): [`Modo::Juegos`].
    pub fn desde_variable(valor: Option<&str>) -> Self {
        match valor.map(str::trim) {
            Some("sin_steam") => Modo::SinSteam,
            Some("vacio") => Modo::Vacio,
            Some("fallo") => Modo::Fallo,
            _ => Modo::Juegos,
        }
    }
}

/// Appids de los juegos de ejemplo. El último no tiene portada.
pub const APPID_PORTAL: &str = "400";
pub const APPID_HALF_LIFE: &str = "220";
pub const APPID_BALDURS: &str = "1086940";

/// `steam.exe` que informa la biblioteca de Steam simulada. No existe en el
/// disco; en modo simulado el lanzador lo acepta como existente para que un
/// juego agregado desde la lista de Steam se pueda guardar y jugar.
pub const RUTA_STEAM_SIMULADO: &str = r"C:\FakeSteam\steam.exe";

/// Nombre del `.exe` que `exes_de_juego` devuelve por defecto (coincide con
/// `demo.exe` del `VigilanteSimulado`, para el flujo por carpeta del simulado).
pub const EXE_DEMO: &str = "demo.exe";

pub struct SteamSimulado {
    modo: Modo,
    /// Qué devuelve `exes_de_juego`: `Some(lista)` → esos exes; `Some(vacío)`
    /// o `None` → `FALLO_STEAM` (juego desinstalado o sin exe útil).
    exes: Option<Vec<String>>,
}

impl SteamSimulado {
    pub fn new(modo: Modo) -> Self {
        Self {
            modo,
            exes: Some(vec![EXE_DEMO.to_string()]),
        }
    }

    /// Los 3 juegos de ejemplo.
    pub fn con_juegos() -> Self {
        Self::new(Modo::Juegos)
    }

    /// Fija qué `.exe` devuelve `exes_de_juego`.
    pub fn con_exes(mut self, exes: Vec<&str>) -> Self {
        self.exes = Some(exes.into_iter().map(String::from).collect());
        self
    }

    /// `exes_de_juego` dará `FALLO_STEAM` (como un juego desinstalado).
    pub fn sin_carpeta(mut self) -> Self {
        self.exes = None;
        self
    }

    fn juegos() -> Vec<JuegoSteam> {
        // Ya ordenados por nombre, como los devolvería el real.
        vec![
            JuegoSteam {
                appid: APPID_BALDURS.into(),
                nombre: "Baldur's Gate 3".into(),
            },
            JuegoSteam {
                appid: APPID_HALF_LIFE.into(),
                nombre: "Half-Life 2".into(),
            },
            JuegoSteam {
                appid: APPID_PORTAL.into(),
                nombre: "Portal".into(),
            },
        ]
    }
}

impl Default for SteamSimulado {
    fn default() -> Self {
        Self::con_juegos()
    }
}

impl Steam for SteamSimulado {
    fn biblioteca(&self) -> Result<BibliotecaSteam, ErrorApp> {
        match self.modo {
            Modo::Juegos => Ok(BibliotecaSteam::ok(
                RUTA_STEAM_SIMULADO.into(),
                Self::juegos(),
            )),
            Modo::Vacio => Ok(BibliotecaSteam::ok(RUTA_STEAM_SIMULADO.into(), Vec::new())),
            Modo::SinSteam => Ok(BibliotecaSteam::sin_steam()),
            Modo::Fallo => Err(ErrorApp::fallo_steam()),
        }
    }

    fn portada(&self, appid: &str) -> Option<Vec<u8>> {
        // Portada válida para Portal y Half-Life 2; Baldur's Gate 3 no tiene.
        match appid {
            APPID_PORTAL | APPID_HALF_LIFE => Some(RepoPortadasMemoria::PNG_DEMO.to_vec()),
            _ => None,
        }
    }

    fn exes_de_juego(&self, _carpeta_steam: &str, appid: &str) -> Result<Vec<String>, ErrorApp> {
        if !appid_valido(appid) {
            return Err(ErrorApp::fallo_steam());
        }
        match &self.exes {
            Some(exes) if !exes.is_empty() => Ok(exes.clone()),
            _ => Err(ErrorApp::fallo_steam()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dominio::{EstadoBiblioteca, TipoImagen, revisar_imagen};

    #[test]
    fn modo_desde_la_variable() {
        assert_eq!(Modo::desde_variable(None), Modo::Juegos);
        assert_eq!(Modo::desde_variable(Some("otra")), Modo::Juegos);
        assert_eq!(Modo::desde_variable(Some("sin_steam")), Modo::SinSteam);
        assert_eq!(Modo::desde_variable(Some(" vacio ")), Modo::Vacio);
        assert_eq!(Modo::desde_variable(Some("fallo")), Modo::Fallo);
    }

    #[test]
    fn tres_juegos_ordenados_uno_sin_portada() {
        let steam = SteamSimulado::con_juegos();
        let biblioteca = steam.biblioteca().unwrap();
        assert_eq!(biblioteca.estado, EstadoBiblioteca::Ok);
        assert!(biblioteca.ruta_steam.is_some());
        let nombres: Vec<&str> = biblioteca
            .juegos
            .iter()
            .map(|j| j.nombre.as_str())
            .collect();
        assert_eq!(nombres, ["Baldur's Gate 3", "Half-Life 2", "Portal"]);

        // Las portadas que hay son imágenes válidas.
        for appid in [APPID_PORTAL, APPID_HALF_LIFE] {
            let bytes = steam.portada(appid).unwrap();
            assert_eq!(revisar_imagen(&bytes), Ok(TipoImagen::Png));
        }
        assert_eq!(steam.portada(APPID_BALDURS), None);
    }

    #[test]
    fn modos_sin_steam_vacio_y_fallo() {
        assert_eq!(
            SteamSimulado::new(Modo::SinSteam).biblioteca().unwrap(),
            BibliotecaSteam::sin_steam()
        );
        let vacio = SteamSimulado::new(Modo::Vacio).biblioteca().unwrap();
        assert_eq!(vacio.estado, EstadoBiblioteca::Ok);
        assert!(vacio.juegos.is_empty());
        assert!(
            SteamSimulado::new(Modo::Fallo)
                .biblioteca()
                .unwrap_err()
                .es(ErrorApp::FALLO_STEAM)
        );
    }

    #[test]
    fn exes_de_juego_segun_la_config() {
        // Por defecto, el exe demo.
        assert_eq!(
            SteamSimulado::con_juegos()
                .exes_de_juego("C:/Steam", "400")
                .unwrap(),
            vec![EXE_DEMO.to_string()]
        );
        // Exes a medida.
        assert_eq!(
            SteamSimulado::con_juegos()
                .con_exes(vec!["a.exe", "b.exe"])
                .exes_de_juego("C:/Steam", "400")
                .unwrap(),
            vec!["a.exe".to_string(), "b.exe".to_string()]
        );
        // Sin carpeta, o appid inválido: FALLO_STEAM.
        assert!(
            SteamSimulado::con_juegos()
                .sin_carpeta()
                .exes_de_juego("C:/Steam", "400")
                .unwrap_err()
                .es(ErrorApp::FALLO_STEAM)
        );
        assert!(
            SteamSimulado::con_juegos()
                .exes_de_juego("C:/Steam", "40a")
                .unwrap_err()
                .es(ErrorApp::FALLO_STEAM)
        );
    }
}
