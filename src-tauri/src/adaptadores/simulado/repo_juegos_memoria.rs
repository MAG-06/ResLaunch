use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{ErrorApp, Juego, MONITOR_PRINCIPAL, Perfil, validar_juegos};
use crate::puertos::RepoJuegos;

/// `RepoJuegos` en memoria, de solo lectura como el de JSON. Valida igual
/// (`DATOS_INVALIDOS` con el nombre del juego) y se le puede forzar un
/// `games.json` dañado.
pub struct RepoJuegosMemoria {
    estado: Mutex<Estado>,
}

struct Estado {
    juegos: Vec<Juego>,
    danado: bool,
}

impl RepoJuegosMemoria {
    pub const ID_DEMO: &'static str = "juego-demo";
    pub const RUTA_DEMO: &'static str = r"C:\Juegos\Demo\demo.exe";
    pub const ID_SIN_EXE: &'static str = "juego-sin-exe";
    pub const RUTA_SIN_EXE: &'static str = r"C:\Juegos\Falta\falta.exe";

    pub fn new(juegos: Vec<Juego>) -> Self {
        Self {
            estado: Mutex::new(Estado {
                juegos,
                danado: false,
            }),
        }
    }

    /// Los 2 juegos de ejemplo: uno que funciona (`demo.exe`, se vigila
    /// por el nombre del exe) y otro cuyo exe no existe.
    pub fn con_ejemplos() -> Self {
        Self::new(vec![
            Self::juego(Self::ID_DEMO, "Juego de prueba", Self::RUTA_DEMO),
            Self::juego(Self::ID_SIN_EXE, "Juego sin exe", Self::RUTA_SIN_EXE),
        ])
    }

    /// Juego válido en el principal a 1440x1080@60, sin argumentos y con
    /// `proceso_vigilar` vacío.
    pub fn juego(id: &str, nombre: &str, ruta_exe: &str) -> Juego {
        Juego {
            id: id.to_string(),
            nombre: nombre.to_string(),
            ruta_exe: ruta_exe.to_string(),
            argumentos: String::new(),
            proceso_vigilar: String::new(),
            portada: None,
            perfil: Perfil {
                monitor_id: MONITOR_PRINCIPAL.to_string(),
                ancho: 1440,
                alto: 1080,
                hz: 60,
            },
            creado: "2026-11-28T14:05:00Z".to_string(),
            actualizado: "2026-11-28T14:05:00Z".to_string(),
        }
    }

    pub fn forzar_danado(&self, danado: bool) {
        bloquear(&self.estado).danado = danado;
    }
}

impl RepoJuegos for RepoJuegosMemoria {
    fn listar(&self) -> Result<Vec<Juego>, ErrorApp> {
        let estado = bloquear(&self.estado);
        if estado.danado {
            return Err(ErrorApp::juegos_danados());
        }
        validar_juegos(&estado.juegos)?;
        Ok(estado.juegos.clone())
    }
}
