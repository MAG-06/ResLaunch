//! Casos de uso. Reciben puertos como `Arc<dyn Puerto + Send + Sync>` y
//! nunca un adaptador concreto.

pub mod aplicar_modo;
pub mod atajo;
pub mod avisos;
pub mod gestionar_juegos;
pub mod iniciar_juego;
pub mod inicio;
pub mod recuperar_sesion;
pub mod restaurar;
pub mod steam;
pub mod terminar_sesion;

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

pub use aplicar_modo::AplicarModo;
pub use atajo::TrabajadorAtajo;
pub use avisos::{Avisos, Buzon, NotificadorBuzon, RestauracionAviso};
pub use gestionar_juegos::GestionarJuegos;
pub use iniciar_juego::{IniciarJuego, PuertosJuego, TiemposVigilancia};
pub use inicio::GestionarInicio;
pub use recuperar_sesion::RecuperarSesion;
pub use restaurar::{Origen, Restaurar};
pub use steam::ConsultasSteam;
pub use terminar_sesion::{Fin, TerminarSesion};

use crate::dominio::{
    ErrorApp, Juego, Modo, Monitor, Sesion, data_url, revisar_imagen, ruta_relativa_segura,
};
use crate::puertos::{Pantalla, RepoJuegos, RepoPortadas, RepoSesion};

/// Turno compartido para que nada que cambie la pantalla o la sesión se pise
/// (aplicar, restaurar, recuperar, jugar, detener y el final de la
/// vigilancia). Además lleva la vigilancia vigente. Solo `std`.
#[derive(Default)]
pub struct ControlSesion {
    turno: Mutex<Turno>,
}

/// Lo que se puede tocar con el turno tomado.
///
/// - `generacion` sube cada vez que se corta o se arranca una vigilancia: un
///   hilo con otra generación ya no puede emitir ni restaurar.
/// - `despertador` es el `Sender` de la vigilancia vigente; soltarlo hace que
///   su espera (`recv_timeout`) vuelva enseguida.
#[derive(Default)]
pub struct Turno {
    generacion: u64,
    despertador: Option<Sender<()>>,
}

impl Turno {
    /// Corta la vigilancia que haya (si no hay, no pasa nada).
    pub fn cortar_vigilancia(&mut self) {
        self.generacion += 1;
        self.despertador = None;
    }

    /// Corta la anterior y arranca una nueva; el hilo se queda con la ficha.
    pub(crate) fn nueva_vigilancia(&mut self) -> Ficha {
        self.cortar_vigilancia();
        let (despertador, espera) = mpsc::channel();
        self.despertador = Some(despertador);
        Ficha {
            generacion: self.generacion,
            espera,
        }
    }

    pub(crate) fn es_vigente(&self, ficha: &Ficha) -> bool {
        self.generacion == ficha.generacion
    }
}

/// Lo que se lleva el hilo de vigilancia.
pub(crate) struct Ficha {
    generacion: u64,
    espera: Receiver<()>,
}

impl Ficha {
    /// Espera `tiempo` o hasta que corten la vigilancia. `true` = la cortaron.
    pub(crate) fn esperar(&self, tiempo: Duration) -> bool {
        match self.espera.recv_timeout(tiempo) {
            Err(RecvTimeoutError::Timeout) => false,
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
        }
    }
}

impl ControlSesion {
    pub fn new() -> Self {
        Self::default()
    }

    /// Espera el turno y ejecuta `accion`.
    pub fn con_turno<T>(&self, accion: impl FnOnce(&mut Turno) -> T) -> T {
        let mut turno = self.turno.lock().unwrap_or_else(PoisonError::into_inner);
        accion(&mut turno)
    }

    /// Como [`Self::con_turno`], pero si el turno sigue tomado después de
    /// `espera` no ejecuta nada y devuelve `None` (para salir sin trabarse).
    pub fn con_turno_si_puede<T>(
        &self,
        espera: Duration,
        accion: impl FnOnce(&mut Turno) -> T,
    ) -> Option<T> {
        let limite = Instant::now() + espera;
        loop {
            match self.turno.try_lock() {
                Ok(mut turno) => return Some(accion(&mut turno)),
                Err(TryLockError::Poisoned(envenenado)) => {
                    let mut turno = envenenado.into_inner();
                    return Some(accion(&mut turno));
                }
                Err(TryLockError::WouldBlock) if Instant::now() < limite => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(TryLockError::WouldBlock) => return None,
            }
        }
    }
}

/// Consultas de solo lectura: `listar_monitores`, `listar_modos`,
/// `estado_sesion`, `listar_juegos` y `leer_portada`. Ninguna toma el turno.
pub struct Consultas {
    pantalla: Arc<dyn Pantalla + Send + Sync>,
    repo: Arc<dyn RepoSesion + Send + Sync>,
    juegos: Arc<dyn RepoJuegos + Send + Sync>,
    portadas: Arc<dyn RepoPortadas + Send + Sync>,
}

impl Consultas {
    pub fn new(
        pantalla: Arc<dyn Pantalla + Send + Sync>,
        repo: Arc<dyn RepoSesion + Send + Sync>,
        juegos: Arc<dyn RepoJuegos + Send + Sync>,
        portadas: Arc<dyn RepoPortadas + Send + Sync>,
    ) -> Self {
        Self {
            pantalla,
            repo,
            juegos,
            portadas,
        }
    }

    /// Los juegos de `games.json`. Error: `DATOS_INVALIDOS`.
    pub fn listar_juegos(&self) -> Result<Vec<Juego>, ErrorApp> {
        self.juegos.listar()
    }

    /// La portada como data URL (`data:image/png;base64,…`, con el tipo
    /// real de los bytes). `None` si no tiene, si la ruta es absoluta o
    /// tiene `..`, si el archivo no está, no es PNG/JPG/WebP o pasa de 2 MB.
    ///
    /// Errores: `JUEGO_NO_EXISTE`, `DATOS_INVALIDOS` (`games.json` dañado).
    pub fn leer_portada(&self, id: &str) -> Result<Option<String>, ErrorApp> {
        let juego = self
            .juegos
            .buscar(id)?
            .ok_or_else(ErrorApp::juego_no_existe)?;
        let Some(ruta) = juego.portada.as_deref() else {
            return Ok(None);
        };
        if !ruta_relativa_segura(ruta) {
            registrar!("[portadas] «{id}» tiene una ruta no permitida: {ruta}");
            return Ok(None);
        }
        let Some(bytes) = self.portadas.leer(ruta) else {
            return Ok(None);
        };
        match revisar_imagen(&bytes) {
            Ok(tipo) => Ok(Some(data_url(tipo, &bytes))),
            Err(motivo) => {
                registrar!("[portadas] la portada de «{id}» no sirve: {motivo}");
                Ok(None)
            }
        }
    }

    pub fn listar_monitores(&self) -> Vec<Monitor> {
        self.pantalla.monitores()
    }

    /// Modos del monitor, sin repetidos y de mayor a menor.
    /// Error: `MONITOR_NO_EXISTE`.
    pub fn listar_modos(&self, monitor_id: &str) -> Result<Vec<Modo>, ErrorApp> {
        exigir_monitor(&*self.pantalla, monitor_id)?;
        Ok(ordenar_sin_repetidos(self.pantalla.modos(monitor_id)?))
    }

    /// La sesión guardada o, si no hay, la inactiva.
    /// Error: `DATOS_INVALIDOS`.
    pub fn estado_sesion(&self) -> Result<Sesion, ErrorApp> {
        Ok(self.repo.leer()?.unwrap_or_else(Sesion::inactiva))
    }
}

/// Quita repetidos por `(ancho, alto, hz)` y ordena de mayor a menor.
pub fn ordenar_sin_repetidos(modos: Vec<Modo>) -> Vec<Modo> {
    let unicos: BTreeSet<Modo> = modos.into_iter().collect();
    unicos.into_iter().rev().collect()
}

/// Devuelve el monitor con ese id o `MONITOR_NO_EXISTE`.
pub(crate) fn exigir_monitor(
    pantalla: &dyn Pantalla,
    monitor_id: &str,
) -> Result<Monitor, ErrorApp> {
    pantalla
        .monitores()
        .into_iter()
        .find(|m| m.id == monitor_id)
        .ok_or_else(ErrorApp::monitor_no_existe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{
        PantallaSimulada, RepoJuegosMemoria, RepoPortadasMemoria, RepoSesionMemoria,
    };
    use crate::dominio::{MAX_PORTADA, TipoImagen, imagen_de_prueba};

    fn consultas() -> (Consultas, Arc<RepoSesionMemoria>) {
        let repo = Arc::new(RepoSesionMemoria::default());
        let c = Consultas::new(
            Arc::new(PantallaSimulada::new()),
            repo.clone(),
            Arc::new(RepoJuegosMemoria::con_ejemplos()),
            Arc::new(RepoPortadasMemoria::new()),
        );
        (c, repo)
    }

    /// Consultas con un juego `x` cuya `portada` es `ruta` y, si hay
    /// `bytes`, ese archivo guardado en esa ruta.
    fn con_portada(
        ruta: Option<&str>,
        bytes: Option<&[u8]>,
    ) -> (Consultas, Arc<RepoJuegosMemoria>) {
        let mut juego = RepoJuegosMemoria::juego("x", "X", r"C:\x.exe");
        juego.portada = ruta.map(str::to_string);
        let juegos = Arc::new(RepoJuegosMemoria::new(vec![juego]));
        let portadas = Arc::new(RepoPortadasMemoria::new());
        if let (Some(ruta), Some(bytes)) = (ruta, bytes) {
            portadas.poner_guardada(ruta, bytes);
        }
        let c = Consultas::new(
            Arc::new(PantallaSimulada::new()),
            Arc::new(RepoSesionMemoria::default()),
            juegos.clone(),
            portadas,
        );
        (c, juegos)
    }

    #[test]
    fn leer_portada_da_data_url_con_el_tipo_real() {
        let png = RepoPortadasMemoria::PNG_DEMO;
        let (c, _) = con_portada(Some("portadas/x.png"), Some(&png));
        let url = c.leer_portada("x").unwrap().unwrap();
        assert!(
            url.starts_with("data:image/png;base64,iVBORw0KGgo"),
            "{url}"
        );

        // La extensión miente: manda el contenido.
        let jpg = imagen_de_prueba(TipoImagen::Jpg, 10);
        let (c, _) = con_portada(Some("portadas/x.png"), Some(&jpg));
        let url = c.leer_portada("x").unwrap().unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,/9j/"), "{url}");

        let webp = imagen_de_prueba(TipoImagen::Webp, MAX_PORTADA);
        let (c, _) = con_portada(Some(r"portadas\x.webp"), Some(&webp));
        let url = c.leer_portada("x").unwrap().unwrap();
        assert!(url.starts_with("data:image/webp;base64,UklGR"), "{url}");
    }

    #[test]
    fn leer_portada_sin_portada_o_que_no_sirve_es_null() {
        let png = imagen_de_prueba(TipoImagen::Png, 10);
        let grande = imagen_de_prueba(TipoImagen::Png, MAX_PORTADA + 1);
        let casos: [(Option<&str>, Option<&[u8]>); 8] = [
            (None, None),
            (Some("portadas/x.png"), None),
            (Some("portadas/x.png"), Some(b"texto")),
            (Some("portadas/x.png"), Some(b"")),
            (Some("portadas/x.png"), Some(&grande)),
            (Some(r"C:\Imagenes\x.png"), Some(&png)),
            (Some("../x.png"), Some(&png)),
            (Some(r"portadas\..\..\x.png"), Some(&png)),
        ];
        for (ruta, bytes) in casos {
            let (c, _) = con_portada(ruta, bytes);
            assert_eq!(c.leer_portada("x").unwrap(), None, "{ruta:?}");
        }
    }

    #[test]
    fn leer_portada_de_juego_que_no_existe_o_con_games_json_danado() {
        let (c, juegos) = con_portada(None, None);
        assert!(
            c.leer_portada("no-esta")
                .unwrap_err()
                .es(ErrorApp::JUEGO_NO_EXISTE)
        );
        juegos.forzar_danado(true);
        assert!(
            c.leer_portada("x")
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
    }

    #[test]
    fn listar_juegos_devuelve_los_del_repo() {
        let (c, _) = consultas();
        let ids: Vec<String> = c
            .listar_juegos()
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        assert_eq!(
            ids,
            vec![RepoJuegosMemoria::ID_DEMO, RepoJuegosMemoria::ID_SIN_EXE]
        );
    }

    #[test]
    fn listar_monitores_devuelve_el_principal() {
        let (c, _) = consultas();
        let monitores = c.listar_monitores();
        assert_eq!(monitores.len(), 1);
        assert!(monitores[0].principal);
        assert_eq!(monitores[0].id, PantallaSimulada::ID_PRINCIPAL);
        assert_eq!(monitores[0].nombre, "Pantalla 1");
    }

    #[test]
    fn listar_modos_sin_repetidos_y_de_mayor_a_menor() {
        let (c, _) = consultas();
        let modos = c.listar_modos(PantallaSimulada::ID_PRINCIPAL).unwrap();
        assert_eq!(
            modos,
            vec![
                Modo::new(1920, 1080, 144),
                Modo::new(1920, 1080, 60),
                Modo::new(1440, 1080, 60),
                Modo::new(1280, 720, 60),
                Modo::new(1024, 768, 60),
            ]
        );
    }

    #[test]
    fn listar_modos_de_monitor_inexistente() {
        let (c, _) = consultas();
        let error = c.listar_modos(r"\\.\DISPLAY9").unwrap_err();
        assert!(error.es(ErrorApp::MONITOR_NO_EXISTE));
    }

    #[test]
    fn ordenar_sin_repetidos_con_lista_vacia() {
        assert!(ordenar_sin_repetidos(Vec::new()).is_empty());
    }

    #[test]
    fn estado_sesion_inactiva_y_guardada() {
        let (c, repo) = consultas();
        assert_eq!(c.estado_sesion().unwrap(), Sesion::inactiva());

        let sesion = Sesion::nueva(
            PantallaSimulada::ID_PRINCIPAL,
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-28T14:05:00Z".to_string(),
        );
        repo.guardar(&sesion).unwrap();
        assert_eq!(c.estado_sesion().unwrap(), sesion);
    }

    #[test]
    fn con_turno_si_puede_se_salta_si_esta_tomado() {
        let control = ControlSesion::new();
        assert_eq!(
            control.con_turno_si_puede(Duration::ZERO, |_| 1),
            Some(1),
            "libre: se ejecuta"
        );
        let resultado = control.con_turno(|_| {
            control.con_turno_si_puede(Duration::from_millis(30), |_| -> i32 { unreachable!() })
        });
        assert_eq!(resultado, None, "tomado: no se traba y no ejecuta");
    }

    #[test]
    fn cortar_despierta_a_la_ficha_y_la_deja_vieja() {
        let control = ControlSesion::new();
        let ficha = control.con_turno(|t| t.nueva_vigilancia());
        assert!(
            !ficha.esperar(Duration::from_millis(1)),
            "sin cortar: timeout"
        );
        assert!(control.con_turno(|t| t.es_vigente(&ficha)));

        control.con_turno(|t| t.cortar_vigilancia());

        assert!(ficha.esperar(Duration::from_secs(5)), "vuelve enseguida");
        assert!(!control.con_turno(|t| t.es_vigente(&ficha)));
    }

    #[test]
    fn una_vigilancia_nueva_deja_vieja_a_la_anterior() {
        let control = ControlSesion::new();
        let vieja = control.con_turno(|t| t.nueva_vigilancia());
        let nueva = control.con_turno(|t| t.nueva_vigilancia());
        assert!(vieja.esperar(Duration::from_secs(5)));
        assert!(!control.con_turno(|t| t.es_vigente(&vieja)));
        assert!(control.con_turno(|t| t.es_vigente(&nueva)));
    }

    #[test]
    fn estado_sesion_con_danado_o_activa_incompleta_da_datos_invalidos() {
        let (c, repo) = consultas();
        let mut incompleta = Sesion::nueva(
            PantallaSimulada::ID_PRINCIPAL,
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-28T14:05:00Z".to_string(),
        );
        incompleta.modo_original = None;
        repo.guardar(&incompleta).unwrap();
        assert!(c.estado_sesion().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));

        let (c, repo) = consultas();
        repo.forzar_danado(true);
        assert!(c.estado_sesion().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
    }

    #[test]
    fn estado_sesion_con_datos_invalidos() {
        let (c, repo) = consultas();
        repo.forzar_datos_invalidos(true);
        assert!(c.estado_sesion().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
    }
}
