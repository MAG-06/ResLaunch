use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{
    ErrorApp, Juego, MONITOR_PRINCIPAL, Perfil, poner_juego, quitar_juego, validar_juegos,
};
use crate::puertos::RepoJuegos;

/// `RepoJuegos` en memoria. Se comporta como el de JSON: valida igual
/// (`DATOS_INVALIDOS` con el nombre del juego), con datos dañados no escribe
/// nada, y se le pueden forzar un `games.json` dañado y `FALLO_GUARDAR`.
/// Lo guardado se pierde al cerrar.
pub struct RepoJuegosMemoria {
    estado: Mutex<Estado>,
}

struct Estado {
    juegos: Vec<Juego>,
    danado: bool,
    fallo_guardar: bool,
    escrituras: usize,
}

impl RepoJuegosMemoria {
    pub const ID_DEMO: &'static str = "juego-demo";
    pub const RUTA_DEMO: &'static str = r"C:\Juegos\Demo\demo.exe";
    pub const ID_SIN_EXE: &'static str = "juego-sin-exe";
    pub const RUTA_SIN_EXE: &'static str = r"C:\Juegos\Falta\falta.exe";
    pub const ID_STEAM: &'static str = "juego-steam";
    pub const RUTA_STEAM: &'static str = r"C:\Steam\steam.exe";
    pub const APPID_STEAM: &'static str = "480";

    pub fn new(juegos: Vec<Juego>) -> Self {
        Self {
            estado: Mutex::new(Estado {
                juegos,
                danado: false,
                fallo_guardar: false,
                escrituras: 0,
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

    /// Los de ejemplo más uno que se lanza con Steam (`steam.exe
    /// -applaunch`) y se vigila por carpeta, para ver ese flujo en simulado.
    pub fn con_ejemplos_y_steam() -> Self {
        let mut steam = Self::juego(Self::ID_STEAM, "Juego de Steam (demo)", Self::RUTA_STEAM);
        steam.argumentos = format!("-applaunch {}", Self::APPID_STEAM);
        Self::new(vec![
            Self::juego(Self::ID_DEMO, "Juego de prueba", Self::RUTA_DEMO),
            Self::juego(Self::ID_SIN_EXE, "Juego sin exe", Self::RUTA_SIN_EXE),
            steam,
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

    /// Con `true`, `guardar` y `borrar` devuelven `FALLO_GUARDAR` sin cambiar
    /// nada.
    pub fn forzar_fallo_guardar(&self, fallar: bool) {
        bloquear(&self.estado).fallo_guardar = fallar;
    }

    /// Cuántas veces se escribió con éxito (para comprobar "sin escribir").
    pub fn escrituras(&self) -> usize {
        bloquear(&self.estado).escrituras
    }

    /// Lee como `listar`, con el estado ya bloqueado.
    fn leer(estado: &Estado) -> Result<Vec<Juego>, ErrorApp> {
        if estado.danado {
            return Err(ErrorApp::juegos_danados());
        }
        validar_juegos(&estado.juegos)?;
        Ok(estado.juegos.clone())
    }

    /// Escribe la lista nueva, salvo que se haya forzado el fallo.
    fn escribir(estado: &mut Estado, juegos: Vec<Juego>) -> Result<(), ErrorApp> {
        if estado.fallo_guardar {
            return Err(ErrorApp::fallo_guardar_juegos());
        }
        estado.juegos = juegos;
        estado.escrituras += 1;
        Ok(())
    }
}

impl RepoJuegos for RepoJuegosMemoria {
    fn listar(&self) -> Result<Vec<Juego>, ErrorApp> {
        Self::leer(&bloquear(&self.estado))
    }

    fn guardar(&self, juego: &Juego) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        let mut juegos = Self::leer(&estado)?;
        poner_juego(&mut juegos, juego);
        validar_juegos(&juegos)?;
        Self::escribir(&mut estado, juegos)
    }

    fn borrar(&self, id: &str) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        let mut juegos = Self::leer(&estado)?;
        if !quitar_juego(&mut juegos, id) {
            return Err(ErrorApp::juego_no_existe());
        }
        Self::escribir(&mut estado, juegos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(repo: &RepoJuegosMemoria) -> Vec<String> {
        repo.listar().unwrap().into_iter().map(|j| j.id).collect()
    }

    #[test]
    fn guarda_al_final_reemplaza_en_su_lugar_y_borra() {
        let repo = RepoJuegosMemoria::con_ejemplos();
        repo.guardar(&RepoJuegosMemoria::juego("nuevo", "Nuevo", "n.exe"))
            .unwrap();
        assert_eq!(ids(&repo), ["juego-demo", "juego-sin-exe", "nuevo"]);

        let editado = RepoJuegosMemoria::juego(RepoJuegosMemoria::ID_DEMO, "Otro", "o.exe");
        repo.guardar(&editado).unwrap();
        assert_eq!(ids(&repo), ["juego-demo", "juego-sin-exe", "nuevo"]);
        assert_eq!(repo.listar().unwrap()[0].nombre, "Otro");

        repo.borrar("juego-sin-exe").unwrap();
        assert_eq!(ids(&repo), ["juego-demo", "nuevo"]);
        assert!(
            repo.borrar("no-esta")
                .unwrap_err()
                .es(ErrorApp::JUEGO_NO_EXISTE)
        );
        assert_eq!(repo.escrituras(), 3);
    }

    #[test]
    fn danado_o_fallo_no_cambian_nada() {
        let repo = RepoJuegosMemoria::con_ejemplos();
        let nuevo = RepoJuegosMemoria::juego("nuevo", "Nuevo", "n.exe");

        repo.forzar_danado(true);
        assert!(
            repo.guardar(&nuevo)
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        assert!(
            repo.borrar(RepoJuegosMemoria::ID_DEMO)
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        repo.forzar_danado(false);

        repo.forzar_fallo_guardar(true);
        assert!(
            repo.guardar(&nuevo)
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert!(
            repo.borrar(RepoJuegosMemoria::ID_DEMO)
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );

        assert_eq!(ids(&repo), ["juego-demo", "juego-sin-exe"]);
        assert_eq!(repo.escrituras(), 0);
    }
}
