//! Al arrancar la app: si quedó una sesión vieja (la app se cerró o la
//! mataron), se termina con la misma lógica de [`TerminarSesion`].
//!
//! - Sin sesión → no hace nada ni emite.
//! - Bien → `modo-restaurado { motivo: "arranque" }`; si los datos estaban
//!   dañados (salida de emergencia) → `motivo: "sesion_danada"`.
//! - Mal → evento `error` con el código real (`FALLO_RESTAURAR`,
//!   `DATOS_INVALIDOS`, …) y la sesión se queda.
//!
//! React todavía no escucha: el [`Buzon`] guarda los avisos y React los pide
//! al montar (`tomar_avisos`), después de leer `estado_sesion`.

use std::sync::Arc;

use super::{Buzon, TerminarSesion};
use crate::dominio::{ErrorApp, Evento, Modo, Motivo};
use crate::puertos::{Notificador, Pantalla, RepoSesion};

pub struct RecuperarSesion {
    terminar: TerminarSesion,
    notificador: Arc<dyn Notificador + Send + Sync>,
    buzon: Arc<Buzon>,
}

impl RecuperarSesion {
    pub fn new(
        pantalla: Arc<dyn Pantalla + Send + Sync>,
        repo: Arc<dyn RepoSesion + Send + Sync>,
        notificador: Arc<dyn Notificador + Send + Sync>,
        buzon: Arc<Buzon>,
    ) -> Self {
        Self {
            terminar: TerminarSesion::new(pantalla, repo),
            notificador,
            buzon,
        }
    }

    /// Devuelve el modo que quedó, si se terminó algo (para el log); los
    /// avisos al frontend ya salieron por el `Notificador`.
    pub fn ejecutar(&self) -> Result<Option<Modo>, ErrorApp> {
        let resultado = self.terminar.terminar();
        match &resultado {
            Ok(None) => {}
            Ok(Some(fin)) => {
                registrar!("[recuperar_sesion] se terminó una sesión vieja al arrancar");
                let motivo = if fin.por_danado {
                    Motivo::SesionDanada
                } else {
                    Motivo::Arranque
                };
                // Para que el aviso guardado lleve si era un juego: el arranque
                // restaura una sesión vieja, no pasa por `sesion-iniciada`.
                self.buzon.marcar_de_juego(fin.de_juego);
                self.notificador
                    .emitir(Evento::modo_restaurado(motivo, fin.modo));
            }
            Err(error) => {
                registrar!("[recuperar_sesion] no se pudo terminar la sesión vieja: {error}");
                self.notificador.emitir(Evento::Error(error.clone()));
            }
        }
        resultado.map(|fin| fin.map(|f| f.modo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{NotificadorMemoria, PantallaSimulada, RepoSesionMemoria};
    use crate::dominio::Sesion;

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;
    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const ESTIRADO: Modo = Modo::new(1440, 1080, 60);

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        notificador: Arc<NotificadorMemoria>,
        caso: RecuperarSesion,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let notificador = Arc::new(NotificadorMemoria::default());
        Entorno {
            caso: RecuperarSesion::new(
                pantalla.clone(),
                repo.clone(),
                notificador.clone(),
                Arc::new(Buzon::new()),
            ),
            pantalla,
            repo,
            notificador,
        }
    }

    fn guardar_sesion_vieja(e: &Entorno) -> Sesion {
        let sesion = Sesion::nueva(ID, ORIGINAL, ESTIRADO, "2026-11-28T14:05:00Z".into());
        e.repo.guardar(&sesion).unwrap();
        sesion
    }

    #[test]
    fn sin_sesion_no_hace_nada_ni_emite() {
        let e = entorno();
        assert_eq!(e.caso.ejecutar().unwrap(), None);
        assert!(e.notificador.eventos().is_empty());
        assert_eq!(e.pantalla.cambios(), 0);
    }

    #[test]
    fn sesion_inactiva_guardada_no_emite() {
        let e = entorno();
        e.repo.guardar(&Sesion::inactiva()).unwrap();
        assert_eq!(e.caso.ejecutar().unwrap(), None);
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn sesion_vieja_se_borra_y_emite_arranque() {
        // Lo normal: la app murió y Windows ya devolvió el modo original.
        let e = entorno();
        guardar_sesion_vieja(&e);

        assert_eq!(e.caso.ejecutar().unwrap(), Some(ORIGINAL));

        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::Arranque, ORIGINAL)]
        );
        assert_eq!(e.pantalla.cambios(), 0, "ya estaba en el original");
    }

    #[test]
    fn sesion_vieja_con_la_pantalla_aun_cambiada_restaura_y_emite_arranque() {
        let e = entorno();
        guardar_sesion_vieja(&e);
        e.pantalla.fijar_modo_actual(ID, ESTIRADO);

        e.caso.ejecutar().unwrap();

        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.notificador.nombres(), vec!["modo-restaurado"]);
    }

    #[test]
    fn si_falla_emite_error_fallo_restaurar_y_la_sesion_sigue() {
        let e = entorno();
        let sesion = guardar_sesion_vieja(&e);
        e.pantalla.fijar_modo_actual(ID, ESTIRADO);
        e.pantalla.forzar_fallo_restaurar(true);

        let error = e.caso.ejecutar().unwrap_err();

        assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.repo.leer().unwrap(), Some(sesion));
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::Error(ErrorApp::fallo_restaurar())]
        );
    }

    #[test]
    fn con_sesion_danada_emite_el_codigo_real() {
        let e = entorno();
        e.repo.forzar_datos_invalidos(true);

        assert!(e.caso.ejecutar().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::Error(ErrorApp::datos_invalidos())]
        );
        // "No se puede abrir" no es dañado: sin salida ni copia.
        assert_eq!(e.pantalla.llamadas().registro, 0);
        assert_eq!(e.repo.apartados(), 0);
    }

    #[test]
    fn con_datos_danados_hace_la_salida_y_emite_sesion_danada() {
        let e = entorno();
        e.repo.forzar_danado(true);
        e.pantalla.fijar_modo_actual(ID, ESTIRADO);

        assert_eq!(e.caso.ejecutar().unwrap(), Some(ORIGINAL));

        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.apartados(), 1);
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::SesionDanada, ORIGINAL)]
        );
    }

    #[test]
    fn con_datos_danados_y_fallo_del_registro_emite_fallo_restaurar() {
        let e = entorno();
        e.repo.forzar_danado(true);
        e.pantalla.forzar_fallo_registro(true);

        assert!(e.caso.ejecutar().unwrap_err().es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.repo.apartados(), 0);
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::Error(ErrorApp::fallo_restaurar())]
        );
    }

    #[test]
    fn e03_al_arrancar_con_display7() {
        let e = entorno();
        guardar_sesion_vieja(&e);
        e.pantalla.cambiar_device_name(ID, r"\\.\DISPLAY7");

        assert_eq!(e.caso.ejecutar().unwrap(), Some(ORIGINAL));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.notificador.nombres(), vec!["modo-restaurado"]);
    }
}
