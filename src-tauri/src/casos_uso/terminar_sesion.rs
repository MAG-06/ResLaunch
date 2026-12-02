//! Terminar la sesión. Es el ÚNICO camino para
//! restaurar la pantalla.
//!
//! 1. Destino = el monitor de la sesión; si ya no existe, el principal
//!    (a stderr). Sin principal → `FALLO_RESTAURAR`.
//! 2. Si el destino ya está en `modo_original` → solo se borra la sesión.
//! 3. Si no: mismo monitor → `modo_original` (y, si falla, el registro);
//!    principal por caída → **solo** el modo del registro.
//! 4. Si falla → `FALLO_RESTAURAR` y la sesión se queda. Si sale bien → se borra.
//!
//! Paso 0, salida de emergencia: si lo guardado está dañado (JSON roto, otra
//! forma o una sesión activa sin `monitor_id` o sin `modo_original`), todos
//! los monitores vuelven al modo del registro, se aparta el archivo (copia
//! `.dañado` + borrar) y el resultado lleva `por_danado`. Si algún monitor
//! falla → `FALLO_RESTAURAR` y el archivo queda quieto. Si el archivo no se
//! puede ni abrir → `DATOS_INVALIDOS`, sin tocar nada.

use std::sync::Arc;

use crate::dominio::{ErrorApp, LecturaSesion, Modo, Sesion};
use crate::puertos::{Pantalla, RepoSesion};

/// Cómo terminó una sesión.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fin {
    /// El modo que quedó en el monitor destino (con `por_danado`, el principal).
    pub modo: Modo,
    /// `true` si fue la salida de emergencia por datos dañados.
    pub por_danado: bool,
    /// `true` si era una sesión de juego (con `juego_id`).
    pub de_juego: bool,
}

impl Fin {
    fn normal(modo: Modo, sesion: &Sesion) -> Self {
        Self {
            modo,
            por_danado: false,
            de_juego: sesion.juego_id.is_some(),
        }
    }
}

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

    /// Idempotente. `Ok(None)` si no había sesión activa; `Ok(Some(fin))`
    /// con el modo que quedó y si fue por datos dañados.
    ///
    /// Errores: `FALLO_RESTAURAR` (la sesión NO se borra, para reintentar),
    /// y de la sesión `DATOS_INVALIDOS` (no se puede abrir) / `FALLO_GUARDAR`.
    pub fn terminar(&self) -> Result<Option<Fin>, ErrorApp> {
        let sesion = match self.repo.revisar()? {
            LecturaSesion::Nada => return Ok(None),
            LecturaSesion::Danada => return self.salida_de_emergencia().map(Some),
            LecturaSesion::Sesion(sesion) => sesion,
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
            return Ok(Some(Fin::normal(original, &sesion)));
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
        Ok(Some(Fin::normal(modo, &sesion)))
    }

    /// Paso 0: todos los monitores al modo del registro → apartar lo dañado.
    fn salida_de_emergencia(&self) -> Result<Fin, ErrorApp> {
        let monitores = self.pantalla.monitores();
        let Some(principal) = monitores
            .iter()
            .find(|m| m.principal)
            .or_else(|| monitores.first())
        else {
            registrar!("[terminar_sesion] sesión dañada y no hay ningún monitor");
            return Err(ErrorApp::fallo_restaurar());
        };

        // Se intenta en todos aunque alguno falle.
        let mut fallo = false;
        for monitor in &monitores {
            if let Err(error) = self.pantalla.volver_al_registro(&monitor.id) {
                registrar!(
                    "[terminar_sesion] sesión dañada: falló el registro en {}: {error}",
                    monitor.id
                );
                fallo = true;
            }
        }
        if fallo {
            return Err(ErrorApp::fallo_restaurar());
        }

        let modo = self
            .pantalla
            .modo_actual(&principal.id)
            .unwrap_or_else(|error| {
                registrar!(
                    "[terminar_sesion] no se pudo leer el modo final de {}: {error}",
                    principal.id
                );
                principal.modo_actual
            });
        self.repo.apartar_danado()?;
        registrar!(
            "[terminar_sesion] Se restauró la pantalla porque los datos de la sesión estaban dañados"
        );
        Ok(Fin {
            modo,
            por_danado: true,
            de_juego: false,
        })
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

        assert_eq!(
            e.terminar.terminar().unwrap().map(|f| f.modo),
            Some(ORIGINAL)
        );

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

    // ---------- Salida de emergencia (datos dañados) ----------

    /// Las cuatro formas de dañado: JSON roto, otra forma (las dos como
    /// `forzar_danado`), sin `monitor_id` y sin `modo_original`.
    fn danar(e: &Entorno, forma: usize) {
        let mut rota = Sesion::nueva(ID, ORIGINAL, ESTIRADO, "2026-11-28T14:05:00Z".into());
        match forma {
            0 | 1 => e.repo.forzar_danado(true),
            2 => {
                rota.monitor_id = None;
                e.repo.guardar(&rota).unwrap();
            }
            _ => {
                rota.modo_original = None;
                e.repo.guardar(&rota).unwrap();
            }
        }
    }

    #[test]
    fn cada_forma_de_danado_vuelve_al_registro_en_todos_y_aparta() {
        for forma in 0..4 {
            let e = entorno();
            let secundario = Modo::new(1280, 1024, 60);
            e.pantalla
                .agregar_monitor(SECUNDARIO, secundario, vec![secundario]);
            e.pantalla.fijar_modo_actual(ID, ESTIRADO);
            danar(&e, forma);

            let fin = e.terminar.terminar().unwrap().unwrap();

            assert_eq!(
                fin,
                Fin {
                    modo: ORIGINAL,
                    por_danado: true,
                    de_juego: false
                },
                "forma {forma}"
            );
            assert_eq!(
                e.pantalla.llamadas(),
                Llamadas {
                    aplicar: 0,
                    restaurar: 0,
                    registro: 2
                },
                "un registro por monitor, nunca restaurar con modo_original"
            );
            assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
            assert_eq!(e.repo.apartados(), 1);
            assert_eq!(e.repo.leer().unwrap(), None);
        }
    }

    #[test]
    fn danado_y_ejecutar_responde_la_sesion_inactiva() {
        let e = entorno();
        danar(&e, 0);
        assert_eq!(e.terminar.ejecutar().unwrap(), Sesion::inactiva());
        assert_eq!(e.terminar.terminar().unwrap(), None, "ya no queda nada");
    }

    #[test]
    fn danado_y_falla_el_registro_da_fallo_restaurar_sin_apartar() {
        let e = entorno();
        let secundario = Modo::new(1280, 1024, 60);
        e.pantalla
            .agregar_monitor(SECUNDARIO, secundario, vec![secundario]);
        danar(&e, 3);
        e.pantalla.forzar_fallo_registro(true);

        let error = e.terminar.terminar().unwrap_err();

        assert!(error.es(ErrorApp::FALLO_RESTAURAR));
        assert_eq!(e.pantalla.llamadas().registro, 2, "se intenta en todos");
        assert_eq!(e.repo.apartados(), 0, "el archivo queda quieto");
        assert_eq!(e.repo.revisar().unwrap(), LecturaSesion::Danada);
    }

    #[test]
    fn danado_sin_monitores_da_fallo_restaurar() {
        let e = entorno();
        danar(&e, 0);
        e.pantalla.quitar_monitor(ID);

        assert!(
            e.terminar
                .terminar()
                .unwrap_err()
                .es(ErrorApp::FALLO_RESTAURAR)
        );
        assert_eq!(e.repo.apartados(), 0);
    }

    #[test]
    fn danado_y_no_se_puede_apartar_da_fallo_guardar() {
        let e = entorno();
        danar(&e, 0);
        e.repo.forzar_fallo_guardar(true);

        assert!(
            e.terminar
                .terminar()
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
    }

    #[test]
    fn si_no_se_puede_abrir_da_datos_invalidos_sin_tocar_nada() {
        let e = entorno();
        e.repo.forzar_datos_invalidos(true);

        assert!(
            e.terminar
                .terminar()
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
        assert_eq!(e.repo.apartados(), 0);
    }

    #[test]
    fn una_sesion_sin_pid_termina_normal() {
        let e = entorno();
        let sesion = sesion_vieja(&e, ID, ORIGINAL, ESTIRADO);
        assert_eq!(sesion.pid, None);
        e.pantalla.fijar_modo_actual(ID, ESTIRADO);

        let fin = e.terminar.terminar().unwrap().unwrap();

        assert!(!fin.por_danado);
        assert_eq!(e.repo.apartados(), 0);
        assert_eq!(e.pantalla.llamadas().registro, 0);
    }

    // ---------- Al arrancar, o con el monitor de la sesión que ya no existe ----------

    #[test]
    fn modo_actual_igual_al_original_solo_borra() {
        let e = entorno();
        e.aplicar.ejecutar(ID, ESTIRADO).unwrap();
        // La app se cerró: con CDS_FULLSCREEN Windows ya volvió solo.
        e.pantalla.fijar_modo_actual(ID, ORIGINAL);
        let antes = e.pantalla.llamadas();

        assert_eq!(
            e.terminar.terminar().unwrap().map(|f| f.modo),
            Some(ORIGINAL)
        );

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

        assert_eq!(
            e.terminar.terminar().unwrap().map(|f| f.modo),
            Some(ORIGINAL)
        );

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

        assert_eq!(
            e.terminar.terminar().unwrap().map(|f| f.modo),
            Some(ORIGINAL)
        );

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

        assert_eq!(
            e.terminar.terminar().unwrap().map(|f| f.modo),
            Some(ORIGINAL)
        );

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
