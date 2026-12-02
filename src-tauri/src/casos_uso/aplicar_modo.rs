//! Aplicar un modo: valida → guarda la sesión → aplica.
//! Si aplicar falla, borra la sesión.

use std::sync::Arc;
use std::time::SystemTime;

use super::exigir_monitor;
use crate::dominio::{ErrorApp, Modo, Sesion, iso8601_utc};
use crate::puertos::{Pantalla, RepoSesion};

pub struct AplicarModo {
    pantalla: Arc<dyn Pantalla + Send + Sync>,
    repo: Arc<dyn RepoSesion + Send + Sync>,
}

impl AplicarModo {
    pub fn new(
        pantalla: Arc<dyn Pantalla + Send + Sync>,
        repo: Arc<dyn RepoSesion + Send + Sync>,
    ) -> Self {
        Self { pantalla, repo }
    }

    /// Errores: `SESION_ACTIVA`, `MONITOR_NO_EXISTE`, `MODO_NO_SOPORTADO`,
    /// `FALLO_APLICAR_MODO`, y de la sesión `DATOS_INVALIDOS` / `FALLO_GUARDAR`.
    pub fn ejecutar(&self, monitor_id: &str, modo: Modo) -> Result<Sesion, ErrorApp> {
        self.ejecutar_para(monitor_id, modo, None)
    }

    /// Lo mismo, pero la sesión guarda `juego_id` (lo usa `iniciar_juego`).
    pub fn ejecutar_para(
        &self,
        monitor_id: &str,
        modo: Modo,
        juego_id: Option<String>,
    ) -> Result<Sesion, ErrorApp> {
        // 1. Validar.
        if let Some(sesion) = self.repo.leer()?
            && sesion.activa
        {
            return Err(ErrorApp::sesion_activa());
        }
        exigir_monitor(&*self.pantalla, monitor_id)?;
        if !self.pantalla.modos(monitor_id)?.contains(&modo) {
            return Err(ErrorApp::modo_no_soportado());
        }

        // 2. Guardar el modo original ANTES de tocar la pantalla.
        let original = self.pantalla.modo_actual(monitor_id)?;
        let sesion = Sesion::nueva(monitor_id, original, modo, iso8601_utc(SystemTime::now()))
            .con_juego(juego_id);
        self.repo.guardar(&sesion)?;

        // 3. Aplicar. Si falla, la sesión no sirve: se borra.
        if let Err(error) = self.pantalla.aplicar(monitor_id, &modo) {
            registrar!("[aplicar_modo] falló al aplicar el modo: {error}");
            if let Err(error_borrar) = self.repo.borrar() {
                registrar!("[aplicar_modo] no se pudo borrar la sesión: {error_borrar}");
            }
            return Err(if error.es(ErrorApp::MODO_NO_SOPORTADO) {
                ErrorApp::modo_no_soportado()
            } else {
                ErrorApp::fallo_aplicar_modo()
            });
        }

        Ok(sesion)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::adaptadores::simulado::{PantallaSimulada, RepoSesionMemoria};
    use crate::dominio::Monitor;

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;
    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const ESTIRADO: Modo = Modo::new(1440, 1080, 60);

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        caso: AplicarModo,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let caso = AplicarModo::new(pantalla.clone(), repo.clone());
        Entorno {
            pantalla,
            repo,
            caso,
        }
    }

    /// Pantalla que anota qué sesión había guardada en el momento de aplicar.
    struct PantallaEspia {
        interna: PantallaSimulada,
        repo: Arc<RepoSesionMemoria>,
        sesion_al_aplicar: Mutex<Option<Option<Sesion>>>,
    }

    impl Pantalla for PantallaEspia {
        fn monitores(&self) -> Vec<Monitor> {
            self.interna.monitores()
        }
        fn modos(&self, monitor_id: &str) -> Result<Vec<Modo>, ErrorApp> {
            self.interna.modos(monitor_id)
        }
        fn modo_actual(&self, monitor_id: &str) -> Result<Modo, ErrorApp> {
            self.interna.modo_actual(monitor_id)
        }
        fn aplicar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
            *self.sesion_al_aplicar.lock().unwrap() = Some(self.repo.leer().unwrap());
            self.interna.aplicar(monitor_id, modo)
        }
        fn restaurar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
            self.interna.restaurar(monitor_id, modo)
        }
        fn volver_al_registro(&self, monitor_id: &str) -> Result<(), ErrorApp> {
            self.interna.volver_al_registro(monitor_id)
        }
    }

    #[test]
    fn guarda_el_original_antes_de_cambiar() {
        let repo = Arc::new(RepoSesionMemoria::default());
        let espia = Arc::new(PantallaEspia {
            interna: PantallaSimulada::new(),
            repo: repo.clone(),
            sesion_al_aplicar: Mutex::new(None),
        });
        let caso = AplicarModo::new(espia.clone(), repo.clone());

        caso.ejecutar(ID, ESTIRADO).unwrap();

        let vista = espia.sesion_al_aplicar.lock().unwrap().clone();
        let guardada = vista
            .expect("se llamó a aplicar")
            .expect("ya había sesión guardada al aplicar");
        assert!(guardada.activa);
        assert_eq!(guardada.modo_original, Some(ORIGINAL));
        assert_eq!(guardada.modo_aplicado, Some(ESTIRADO));
    }

    #[test]
    fn aplicar_bien_devuelve_la_sesion_y_cambia_la_pantalla() {
        let e = entorno();
        let sesion = e.caso.ejecutar(ID, ESTIRADO).unwrap();

        assert!(sesion.activa);
        assert_eq!(sesion.juego_id, None);
        assert_eq!(sesion.monitor_id.as_deref(), Some(ID));
        assert_eq!(sesion.modo_original, Some(ORIGINAL));
        assert_eq!(sesion.modo_aplicado, Some(ESTIRADO));
        let iniciada = sesion.iniciada.clone().unwrap();
        assert_eq!(iniciada.len(), 20);
        assert!(iniciada.ends_with('Z'));

        assert_eq!(e.repo.leer().unwrap(), Some(sesion));
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ESTIRADO);
    }

    #[test]
    fn fallo_al_aplicar_borra_la_sesion() {
        let e = entorno();
        e.pantalla
            .forzar_fallo_aplicar(Some(ErrorApp::fallo_aplicar_modo()));

        let error = e.caso.ejecutar(ID, ESTIRADO).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_APLICAR_MODO));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
    }

    #[test]
    fn modo_rechazado_por_el_sistema_da_modo_no_soportado_y_borra() {
        let e = entorno();
        e.pantalla
            .forzar_fallo_aplicar(Some(ErrorApp::modo_no_soportado()));

        let error = e.caso.ejecutar(ID, ESTIRADO).unwrap_err();

        assert!(error.es(ErrorApp::MODO_NO_SOPORTADO));
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn sesion_activa() {
        let e = entorno();
        e.caso.ejecutar(ID, ESTIRADO).unwrap();

        let error = e.caso.ejecutar(ID, Modo::new(1280, 720, 60)).unwrap_err();

        assert!(error.es(ErrorApp::SESION_ACTIVA));
        // La sesión original sigue intacta.
        let guardada = e.repo.leer().unwrap().unwrap();
        assert_eq!(guardada.modo_original, Some(ORIGINAL));
        assert_eq!(guardada.modo_aplicado, Some(ESTIRADO));
    }

    #[test]
    fn modo_no_soportado() {
        let e = entorno();
        let error = e.caso.ejecutar(ID, Modo::new(800, 600, 75)).unwrap_err();

        assert!(error.es(ErrorApp::MODO_NO_SOPORTADO));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.cambios(), 0);
    }

    #[test]
    fn monitor_no_existe() {
        let e = entorno();
        let error = e.caso.ejecutar(r"\\.\DISPLAY9", ESTIRADO).unwrap_err();

        assert!(error.es(ErrorApp::MONITOR_NO_EXISTE));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.cambios(), 0);
    }

    #[test]
    fn si_no_se_puede_guardar_no_se_toca_la_pantalla() {
        let e = entorno();
        e.repo.forzar_fallo_guardar(true);

        let error = e.caso.ejecutar(ID, ESTIRADO).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_GUARDAR));
        assert_eq!(e.pantalla.cambios(), 0);
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
    }

    #[test]
    fn con_datos_invalidos_no_se_toca_nada() {
        let e = entorno();
        e.repo.forzar_datos_invalidos(true);

        let error = e.caso.ejecutar(ID, ESTIRADO).unwrap_err();

        assert!(error.es(ErrorApp::DATOS_INVALIDOS));
        assert_eq!(e.pantalla.cambios(), 0);
    }

    #[test]
    fn sesion_danada_o_activa_incompleta_da_datos_invalidos_no_sesion_activa() {
        for forma in 0..3 {
            let e = entorno();
            let mut incompleta =
                Sesion::nueva(ID, ORIGINAL, ESTIRADO, "2026-11-28T14:05:00Z".into());
            match forma {
                0 => e.repo.forzar_danado(true),
                1 => {
                    incompleta.monitor_id = None;
                    e.repo.guardar(&incompleta).unwrap();
                }
                _ => {
                    incompleta.modo_original = None;
                    e.repo.guardar(&incompleta).unwrap();
                }
            }

            let error = e.caso.ejecutar(ID, ESTIRADO).unwrap_err();

            assert!(
                error.es(ErrorApp::DATOS_INVALIDOS),
                "forma {forma}: {error}"
            );
            assert_eq!(e.pantalla.cambios(), 0);
        }
    }

    #[test]
    fn la_sesion_de_aplicar_tiene_pid_null() {
        let e = entorno();
        assert_eq!(e.caso.ejecutar(ID, ESTIRADO).unwrap().pid, None);
        assert_eq!(e.repo.leer().unwrap().unwrap().pid, None);
    }

    #[test]
    fn sesion_guardada_inactiva_no_bloquea() {
        let e = entorno();
        e.repo.guardar(&Sesion::inactiva()).unwrap();

        assert!(e.caso.ejecutar(ID, ESTIRADO).is_ok());
    }
}
