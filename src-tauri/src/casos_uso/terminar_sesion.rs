//! Terminar la sesión. Es el ÚNICO camino para
//! restaurar la pantalla.
//!
//! 1. Destino = el monitor de la sesión; si ya no existe, el principal
//!    (a stderr). Sin principal → `FALLO_RESTAURAR`.
//! 2. Si el destino ya está en `modo_original` → solo se borra la sesión.
//! 3. Si no: mismo monitor → `modo_original` (y, si falla, el registro);
//!    principal por caída → **solo** el modo del registro.
//! 4. Si falla → `FALLO_RESTAURAR` y la sesión se queda. Si sale bien → se borra.

use std::sync::Arc;

use crate::dominio::{ErrorApp, Modo, Sesion};
use crate::puertos::{Pantalla, RepoSesion};

pub struct TerminarSesion {
    pantalla: Arc<dyn Pantalla + Send + Sync>,
    repo: Arc<dyn RepoSesion + Send + Sync>,
}

impl TerminarSesion {
    pub fn new(
        pantalla: Arc<dyn Pantalla + Send + Sync>,
        repo: Arc<dyn RepoSesion + Send + Sync>,
    ) -> Self {
        Self { pantalla, repo }
    }

    /// Lo que usa el comando `restaurar`: siempre devuelve la sesión inactiva.
    /// Mismos errores que [`Self::terminar`].
    pub fn ejecutar(&self) -> Result<Sesion, ErrorApp> {
        self.terminar().map(|_| Sesion::inactiva())
    }

    /// Idempotente. `Ok(None)` si no había sesión activa; `Ok(Some(modo))`
    /// con el modo que quedó en el monitor destino.
    ///
    /// Errores: `FALLO_RESTAURAR` (la sesión NO se borra, para reintentar),
    /// y de la sesión `DATOS_INVALIDOS` / `FALLO_GUARDAR`.
    pub fn terminar(&self) -> Result<Option<Modo>, ErrorApp> {
        let Some(sesion) = self.repo.leer()? else {
            return Ok(None);
        };
        if !sesion.activa {
            return Ok(None);
        }
        let (Some(monitor_id), Some(original)) =
            (sesion.monitor_id.as_deref(), sesion.modo_original)
        else {
            registrar!("[terminar_sesion] sesión activa sin monitor_id o modo_original");
            return Err(ErrorApp::datos_invalidos());
        };

        // 1. Destino.
        let monitores = self.pantalla.monitores();
        let (destino, mismo_monitor) = match monitores.iter().find(|m| m.id == monitor_id) {
            Some(monitor) => (monitor, true),
            None => match monitores.iter().find(|m| m.principal) {
                Some(principal) => {
                    registrar!(
                        "[terminar_sesion] el monitor {monitor_id} ya no existe; se usa el principal {}",
                        principal.id
                    );
                    (principal, false)
                }
                None => {
                    registrar!(
                        "[terminar_sesion] el monitor {monitor_id} ya no existe y no hay principal"
                    );
                    return Err(ErrorApp::fallo_restaurar());
                }
            },
        };

        // 2. Ya está como antes: solo borrar.
        if destino.modo_actual == original {
            self.repo.borrar()?;
            return Ok(Some(original));
        }

        // 3. Restaurar.
        let resultado = if mismo_monitor {
            self.pantalla.restaurar(&destino.id, &original)
        } else {
            self.pantalla.volver_al_registro(&destino.id)
        };
        if let Err(error) = resultado {
            registrar!(
                "[terminar_sesion] falló al restaurar {}: {error}",
                destino.id
            );
            return Err(ErrorApp::fallo_restaurar());
        }

        // Se vuelve a leer: si entró el modo del registro puede no ser el original.
        let modo = self
            .pantalla
            .modo_actual(&destino.id)
            .unwrap_or_else(|error| {
                registrar!(
                    "[terminar_sesion] no se pudo leer el modo final de {}: {error}",
                    destino.id
                );
                original
            });
        self.repo.borrar()?;
        Ok(Some(modo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{Llamadas, PantallaSimulada, RepoSesionMemoria};
    use crate::casos_uso::AplicarModo;

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;
    const DISPLAY7: &str = r"\\.\DISPLAY7";
    const SECUNDARIO: &str = r"\\.\DISPLAY2";
    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const ESTIRADO: Modo = Modo::new(1440, 1080, 60);
    const SIN_LLAMADAS: Llamadas = Llamadas {
        aplicar: 0,
        restaurar: 0,
        registro: 0,
    };

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        aplicar: AplicarModo,
        terminar: TerminarSesion,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        Entorno {
            aplicar: AplicarModo::new(pantalla.clone(), repo.clone()),
            terminar: TerminarSesion::new(pantalla.clone(), repo.clone()),
            pantalla,
            repo,
        }
    }

    /// Sesión vieja guardada a mano (como la que quedó en `sesion.json`).
    fn sesion_vieja(e: &Entorno, monitor_id: &str, original: Modo, aplicado: Modo) -> Sesion {
        let sesion = Sesion::nueva(
            monitor_id,
            original,
            aplicado,
            "2026-11-28T14:05:00Z".into(),
        );
        e.repo.guardar(&sesion).unwrap();
        sesion
    }

    fn llamadas_desde(e: &Entorno, antes: Llamadas) -> Llamadas {
        let ahora = e.pantalla.llamadas();
        Llamadas {
            aplicar: ahora.aplicar - antes.aplicar,
            restaurar: ahora.restaurar - antes.restaurar,
            registro: ahora.registro - antes.registro,
        }
    }

    #[test]
    fn restaurar_sin_sesion_no_falla() {
        let e = entorno();
        assert_eq!(e.terminar.ejecutar().unwrap(), Sesion::inactiva());
        assert_eq!(e.terminar.terminar().unwrap(), None);
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
    }

    #[test]
    fn restaurar_vuelve_al_original_y_borra_la_sesion() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();

        assert_eq!(e.terminar.terminar().unwrap(), Some(ORIGINAL));

        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.llamadas().restaurar, 1);
        assert_eq!(e.pantalla.llamadas().registro, 0);
    }

    #[test]
    fn restaurar_dos_veces_no_rompe() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();

        assert_eq!(e.terminar.ejecutar().unwrap(), Sesion::inactiva());
        let antes = e.pantalla.llamadas();
        assert_eq!(e.terminar.ejecutar().unwrap(), Sesion::inactiva());

        assert_eq!(
            llamadas_desde(&e, antes),
            SIN_LLAMADAS,
            "la segunda no toca la pantalla"
        );
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
    }

    #[test]
    fn fallo_al_restaurar_no_borra_la_sesion() {
        let e = entorno();
        let sesion = e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        e.pantalla.forzar_fallo_restaurar(true);

        let error = e.terminar.ejecutar().unwrap_err();

        assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.repo.leer().unwrap(), Some(sesion));

        // Se puede reintentar cuando el fallo desaparece.
        e.pantalla.forzar_fallo_restaurar(false);
        assert_eq!(e.terminar.ejecutar().unwrap(), Sesion::inactiva());
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn se_puede_aplicar_otra_vez_despues_de_restaurar() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        e.terminar.ejecutar().unwrap();

        assert!(e.aplicar.ejecutar(ID, Modo::new(1280, 720, 60)).is_ok());
    }

    #[test]
    fn sesion_activa_incompleta_da_datos_invalidos_y_no_se_borra() {
        let e = entorno();
        let mut rota = Sesion::nueva(ID, ORIGINAL, ESTIRADO, "2026-11-28T14:05:00Z".into());
        rota.modo_original = None;
        e.repo.guardar(&rota).unwrap();

        let error = e.terminar.ejecutar().unwrap_err();

        assert!(error.es(ErrorApp::DATOS_INVALIDOS));
        assert_eq!(e.repo.leer().unwrap(), Some(rota));
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
    }

    // ---------- Al arrancar, o con el monitor de la sesión que ya no existe ----------

    #[test]
    fn modo_actual_igual_al_original_solo_borra() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        // La app se cerró: con CDS_FULLSCREEN Windows ya volvió solo.
        e.pantalla.fijar_modo_actual(ID, ORIGINAL);
        let antes = e.pantalla.llamadas();

        assert_eq!(e.terminar.terminar().unwrap(), Some(ORIGINAL));

        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(llamadas_desde(&e, antes), SIN_LLAMADAS);
    }

    #[test]
    fn monitor_que_ya_no_existe_cae_al_principal_con_el_registro_y_borra() {
        // Se reinstaló el driver: DISPLAY1 pasó a DISPLAY7 y la pantalla sigue estirada.
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        e.pantalla.cambiar_device_name(ID, DISPLAY7);
        let antes = e.pantalla.llamadas();

        assert_eq!(e.terminar.terminar().unwrap(), Some(ORIGINAL));

        assert_eq!(
            llamadas_desde(&e, antes),
            Llamadas {
                aplicar: 0,
                restaurar: 0,
                registro: 1
            },
            "solo el modo del registro, nunca restaurar con modo_original"
        );
        assert_eq!(e.pantalla.modo_actual(DISPLAY7).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn monitor_que_ya_no_existe_y_principal_ya_en_el_original_solo_borra() {
        let e = entorno();
        sesion_vieja(&e, ID, ORIGINAL, ESTIRADO);
        e.pantalla.cambiar_device_name(ID, DISPLAY7); // ya está en 1920x1080@60

        assert_eq!(e.terminar.terminar().unwrap(), Some(ORIGINAL));

        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS, "no se llamó a aplicar");
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn secundario_desconectado_no_pone_al_principal_en_su_modo() {
        // Opción A: la sesión era del secundario (1280x1024) y se desconectó.
        // El principal (1920x1080) no coincide → solo el registro, y el
        // principal nunca pasa a 1280x1024.
        let e = entorno();
        let original_secundario = Modo::new(1280, 1024, 60);
        let estirado_secundario = Modo::new(1024, 768, 60);
        e.pantalla.agregar_monitor(
            SECUNDARIO,
            original_secundario,
            vec![original_secundario, estirado_secundario],
        );
        e.aplicar.ejecutar(SECUNDARIO, estirado_secundario).unwrap();
        e.pantalla.quitar_monitor(SECUNDARIO);
        let antes = e.pantalla.llamadas();

        assert_eq!(e.terminar.terminar().unwrap(), Some(ORIGINAL));

        let llamadas = llamadas_desde(&e, antes);
        assert_eq!(llamadas.restaurar, 0, "no se restaura con modo_original");
        assert_eq!(llamadas.registro, 1, "se llama a volver_al_registro");
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn falla_el_registro_en_el_principal_da_fallo_restaurar_y_la_sesion_sigue() {
        let e = entorno();
        let sesion = e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        e.pantalla.cambiar_device_name(ID, DISPLAY7);
        e.pantalla.forzar_fallo_registro(true);

        let error = e.terminar.terminar().unwrap_err();

        assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.repo.leer().unwrap(), Some(sesion));
    }

    #[test]
    fn sin_ningun_monitor_da_fallo_restaurar_y_la_sesion_sigue() {
        let e = entorno();
        let sesion = sesion_vieja(&e, r"\\.\DISPLAY9", ORIGINAL, ESTIRADO);
        e.pantalla.quitar_monitor(ID);

        let error = e.terminar.terminar().unwrap_err();

        assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.repo.leer().unwrap(), Some(sesion));
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
    }

    #[test]
    fn despues_de_e03_es_idempotente_y_se_puede_aplicar_de_nuevo() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        e.pantalla.cambiar_device_name(ID, DISPLAY7);

        e.terminar.terminar().unwrap();
        assert_eq!(e.terminar.terminar().unwrap(), None);
        assert!(e.aplicar.ejecutar(DISPLAY7, ESTIRADO).is_ok());
    }
}
