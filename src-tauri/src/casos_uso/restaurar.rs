//! `restaurar`, `detener` y el atajo de emergencia: terminar la sesión con
//! el turno tomado.
//!
//! - Con [`TerminarSesion`] (incluida la salida de emergencia si los datos
//!   están dañados). Si sale bien, corta la vigilancia (si hay); con un error
//!   la vigilancia sigue, para que pueda terminar sola.
//! - Siempre responde la sesión inactiva. No cierra el juego.
//! - Eventos: `detener` emite `modo-restaurado "detener"`, el atajo
//!   `"atajo"`, la bandeja `"detener"` (juego) o `"restaurar"` ("Aplicar"),
//!   y el comando `restaurar` nada. Con datos dañados, todos emiten
//!   `"sesion_danada"`. Sin sesión, nada.

use std::sync::Arc;

use super::{ControlSesion, Fin, TerminarSesion};
use crate::dominio::{ErrorApp, Evento, Motivo, Sesion};
use crate::puertos::{ControlVentana, Notificador, Pantalla, RepoSesion};

/// Quién pidió restaurar (decide el evento).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origen {
    /// Comando `restaurar`.
    Restaurar,
    /// Comando `detener`.
    Detener,
    /// Atajo de emergencia.
    Atajo,
    /// Menú de la bandeja: "Detener" con un juego, "Restaurar pantalla"
    /// con "Aplicar".
    Bandeja,
}

impl Origen {
    /// Motivo del evento cuando se restauró una sesión normal.
    fn motivo(self, fin: &Fin) -> Option<Motivo> {
        match self {
            Origen::Restaurar => None,
            Origen::Detener => Some(Motivo::Detener),
            Origen::Atajo => Some(Motivo::Atajo),
            Origen::Bandeja if fin.de_juego => Some(Motivo::Detener),
            Origen::Bandeja => Some(Motivo::Restaurar),
        }
    }
}

pub struct Restaurar {
    terminar: TerminarSesion,
    notificador: Arc<dyn Notificador + Send + Sync>,
    control: Arc<ControlSesion>,
    control_ventana: Arc<dyn ControlVentana + Send + Sync>,
}

impl Restaurar {
    pub fn new(
        pantalla: Arc<dyn Pantalla + Send + Sync>,
        repo: Arc<dyn RepoSesion + Send + Sync>,
        notificador: Arc<dyn Notificador + Send + Sync>,
        control: Arc<ControlSesion>,
        control_ventana: Arc<dyn ControlVentana + Send + Sync>,
    ) -> Self {
        Self {
            terminar: TerminarSesion::new(pantalla, repo),
            notificador,
            control,
            control_ventana,
        }
    }

    /// Errores: `FALLO_RESTAURAR`, `DATOS_INVALIDOS` (no se puede abrir) o
    /// `FALLO_GUARDAR`.
    pub fn ejecutar(&self, origen: Origen) -> Result<Sesion, ErrorApp> {
        self.terminar(origen).map(|_| Sesion::inactiva())
    }

    /// Lo mismo, pero dice si se terminó algo (`None` = no había sesión).
    pub fn terminar(&self, origen: Origen) -> Result<Option<Fin>, ErrorApp> {
        // La sesión termina (o ya no había): apaga una espera de ocultar que
        // quedara armada, en todo camino que restaura (bandeja, comando
        // `restaurar`, atajo, `detener`), sin depender de leer el estado
        // después.
        self.control_ventana.sesion_terminada();
        self.control.con_turno(|turno| {
            let fin = self.terminar.terminar()?;
            turno.cortar_vigilancia();
            if let Some(fin) = fin {
                let motivo = if fin.por_danado {
                    Some(Motivo::SesionDanada)
                } else {
                    origen.motivo(&fin)
                };
                if let Some(motivo) = motivo {
                    self.notificador
                        .emitir(Evento::modo_restaurado(motivo, fin.modo));
                }
            }
            Ok(fin)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{
        ControlVentanaSimulado, NotificadorMemoria, PantallaSimulada, RepoSesionMemoria,
    };
    use crate::casos_uso::AplicarModo;
    use crate::dominio::Modo;

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;
    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const ESTIRADO: Modo = Modo::new(1440, 1080, 60);

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        notificador: Arc<NotificadorMemoria>,
        control: Arc<ControlSesion>,
        ventana: Arc<ControlVentanaSimulado>,
        caso: Restaurar,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let notificador = Arc::new(NotificadorMemoria::default());
        let control = Arc::new(ControlSesion::new());
        let ventana = Arc::new(ControlVentanaSimulado::new());
        Entorno {
            caso: Restaurar::new(
                pantalla.clone(),
                repo.clone(),
                notificador.clone(),
                control.clone(),
                ventana.clone(),
            ),
            pantalla,
            repo,
            notificador,
            control,
            ventana,
        }
    }

    #[test]
    fn restaurar_una_sesion_normal_no_emite() {
        let e = entorno();
        AplicarModo::new(e.pantalla.clone(), e.repo.clone())
            .ejecutar(ID, ESTIRADO)
            .unwrap();

        assert_eq!(
            e.caso.ejecutar(Origen::Restaurar).unwrap(),
            Sesion::inactiva()
        );

        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn restaurar_avisa_al_control_que_termino_la_sesion() {
        // Todo camino que restaura (bandeja, comando, atajo, detener) apaga la
        // espera de ocultar, sin depender de leer el estado después: incluso
        // sin sesión activa, el aviso va.
        for origen in [
            Origen::Restaurar,
            Origen::Detener,
            Origen::Atajo,
            Origen::Bandeja,
        ] {
            let e = entorno();
            e.caso.ejecutar(origen).unwrap();
            assert_eq!(
                e.ventana.sesion_terminada_llamado(),
                1,
                "{origen:?} avisa el fin de la sesión al control"
            );
        }
    }

    #[test]
    fn restaurar_y_detener_con_danado_responden_inactiva_y_emiten_sesion_danada() {
        for origen in [Origen::Restaurar, Origen::Detener] {
            let e = entorno();
            e.repo.forzar_danado(true);

            assert_eq!(e.caso.ejecutar(origen).unwrap(), Sesion::inactiva());

            assert_eq!(
                e.notificador.eventos(),
                vec![Evento::modo_restaurado(Motivo::SesionDanada, ORIGINAL)],
                "{origen:?}"
            );
            assert_eq!(e.repo.apartados(), 1);
            assert_eq!(e.repo.leer().unwrap(), None);
        }
    }

    #[test]
    fn bandeja_con_juego_emite_detener_y_con_aplicar_emite_restaurar() {
        for (juego, motivo) in [
            (Some("brawl".to_string()), Motivo::Detener),
            (None, Motivo::Restaurar),
        ] {
            let e = entorno();
            let sesion = Sesion::nueva(ID, ORIGINAL, ESTIRADO, "2026-11-30T12:00:00Z".into())
                .con_juego(juego);
            e.repo.guardar(&sesion).unwrap();
            e.pantalla.fijar_modo_actual(ID, ESTIRADO);

            assert_eq!(
                e.caso.ejecutar(Origen::Bandeja).unwrap(),
                Sesion::inactiva()
            );

            assert_eq!(
                e.notificador.eventos(),
                vec![Evento::modo_restaurado(motivo, ORIGINAL)]
            );
            assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        }
    }

    #[test]
    fn bandeja_con_danado_emite_sesion_danada_y_sin_sesion_nada() {
        let e = entorno();
        assert_eq!(e.caso.terminar(Origen::Bandeja).unwrap(), None);
        assert!(e.notificador.eventos().is_empty());

        e.repo.forzar_danado(true);
        e.caso.ejecutar(Origen::Bandeja).unwrap();
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::SesionDanada, ORIGINAL)]
        );
    }

    #[test]
    fn danado_corta_la_vigilancia() {
        let e = entorno();
        let ficha = e.control.con_turno(|t| t.nueva_vigilancia());
        e.repo.forzar_danado(true);

        e.caso.ejecutar(Origen::Detener).unwrap();

        assert!(!e.control.con_turno(|t| t.es_vigente(&ficha)));
    }

    #[test]
    fn danado_con_fallo_del_registro_da_fallo_restaurar_y_la_vigilancia_sigue() {
        let e = entorno();
        let ficha = e.control.con_turno(|t| t.nueva_vigilancia());
        e.repo.forzar_danado(true);
        e.pantalla.forzar_fallo_registro(true);

        for origen in [Origen::Restaurar, Origen::Detener] {
            let error = e.caso.ejecutar(origen).unwrap_err();
            assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        }

        assert!(e.notificador.eventos().is_empty());
        assert_eq!(e.repo.apartados(), 0);
        assert!(e.control.con_turno(|t| t.es_vigente(&ficha)));
    }

    #[test]
    fn si_no_se_puede_abrir_restaurar_y_detener_dan_datos_invalidos_sin_salida() {
        let e = entorno();
        e.repo.forzar_datos_invalidos(true);

        for origen in [Origen::Restaurar, Origen::Detener] {
            let error = e.caso.ejecutar(origen).unwrap_err();
            assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{origen:?}");
        }

        assert_eq!(e.pantalla.llamadas().registro, 0);
        assert_eq!(e.repo.apartados(), 0);
        assert!(e.notificador.eventos().is_empty());
    }
}
