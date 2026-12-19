//! Decisiones puras de la ventana principal, **sin Tauri**.
//!
//! Es una máquina de estados ([`MaquinaVentana`]) que recibe un [`Suceso`] y
//! responde una [`Accion`]: "qué hacer" (crear/mostrar, destruir, salir o
//! nada). El adaptador `adaptadores::tauri::ventana` solo traduce la acción a
//! llamadas de Tauri (crear/destruir el WebView en su hilo trabajador); toda
//! la lógica se prueba aquí.
//!
//! La máquina es la **única dueña** del estado de la ventana: si tiene el
//! foco, si quedó una espera de "ocultar al perder el foco" armada, si hay un
//! diálogo de archivos abierto (y, por eso, una destrucción aplazada) y si la
//! bandeja existe. El adaptador no guarda nada de eso (solo el `HWND`, que es
//! de Tauri).
//!
//! Reglas que codifica:
//! - Sin bandeja **nunca** se destruye la ventana (no dejar al usuario sin
//!   ninguna interfaz): ni al detectar el juego, ni con la X en una sesión de
//!   juego.
//! - Al detectar el juego (una vez por partida): si la ventana no tiene el
//!   foco, a la bandeja ya; si lo tiene, se espera a que lo pierda. La espera
//!   se cancela al abrir desde la bandeja, al empezar otra sesión y al
//!   terminar la de ahora (así no queda armada para la próxima partida).
//! - La X: sin sesión de juego pide salir; con sesión de juego y bandeja, a la
//!   bandeja; con sesión de juego y sin bandeja, se mantiene la ventana.
//! - Mientras hay un diálogo de archivos abierto no se destruye: la
//!   destrucción se aplaza y corre al cerrarlo, salvo que antes se abra la
//!   ventana desde la bandeja (que la cancela).

/// Qué le pasa a la ventana. El adaptador lo arma a partir de eventos de Tauri
/// (foco, cierre), del selector de archivos (diálogo) y de la vigilancia
/// (juego detectado, sesión iniciada/terminada).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suceso {
    /// Se creó (`true`) o no (`false`) la bandeja. Una sola vez, al arrancar.
    BandejaCreada(bool),
    /// Abrir desde la bandeja (clic, ítem "Mostrar", 2.ª copia): crear si no
    /// hay o mostrar y enfocar. Cancela una espera de ocultar y una
    /// destrucción aplazada por un diálogo.
    AbrirDesdeBandeja,
    /// La vigilancia detectó el juego (una vez por partida). La decisión usa el
    /// foco que la máquina ya conoce (lo actualizan los sucesos [`Self::CambioFoco`]).
    JuegoDetectado,
    /// Cambió el foco de la ventana (`tiene`: lo ganó o lo perdió).
    /// `es_sesion_juego`: la sesión de ahora es de un juego.
    CambioFoco { tiene: bool, es_sesion_juego: bool },
    /// Empezó una sesión de juego (`jugar`): apaga una espera de ocultar que
    /// hubiera quedado de la partida anterior.
    SesionIniciada,
    /// Terminó la sesión de juego (se cerró, `detener`, atajo…): apaga la
    /// espera de ocultar.
    SesionTerminada,
    /// La X de la ventana. `es_sesion_juego`: hay una sesión de juego.
    CerrarVentana { es_sesion_juego: bool },
    /// Antes de destruir de verdad (en el hilo trabajador): si hay un diálogo
    /// abierto, se aplaza; si no, se destruye.
    IntentarDestruir,
    /// El selector abrió (`true`) o cerró (`false`) un diálogo de archivos.
    Dialogo(bool),
    /// La ventana se destruyó (o ya no estaba): se limpia el estado de ventana.
    VentanaDestruida,
    /// Falló crear la ventana: se limpia el estado (como si no hubiera
    /// ventana), para que el próximo intento parta de cero.
    CreacionFallida,
}

/// Qué tiene que hacer el adaptador. Nunca más de una cosa por suceso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    /// Nada.
    Ninguna,
    /// Crear la ventana si no hay, o mostrarla y enfocarla.
    CrearOMostrar,
    /// Destruir la ventana y su WebView (pasa antes por [`Suceso::IntentarDestruir`]).
    Destruir,
    /// Cerrar la app (la X sin sesión de juego).
    Salir,
}

/// El estado de la ventana, todo aquí (el adaptador no duplica nada).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MaquinaVentana {
    /// La bandeja se creó. Sin bandeja, la ventana no se destruye nunca.
    hay_bandeja: bool,
    /// Último foco conocido de la ventana.
    tiene_foco: bool,
    /// Se detectó el juego con la ventana enfocada: se oculta al perder foco.
    esperando_ocultar: bool,
    /// Hay un diálogo de archivos abierto: no destruir por debajo.
    dialogo_abierto: bool,
    /// Se quiso destruir con un diálogo abierto: hacerlo al cerrarlo.
    destruir_pendiente: bool,
}

impl MaquinaVentana {
    pub fn new() -> Self {
        Self::default()
    }

    /// Si la bandeja se creó.
    pub fn hay_bandeja(&self) -> bool {
        self.hay_bandeja
    }

    /// Recibe un suceso, cambia el estado y responde qué hacer.
    pub fn recibir(&mut self, suceso: Suceso) -> Accion {
        match suceso {
            Suceso::BandejaCreada(ok) => {
                self.hay_bandeja = ok;
                Accion::Ninguna
            }
            Suceso::AbrirDesdeBandeja => {
                // Abrir cancela una espera de ocultar y una destrucción aplazada.
                self.esperando_ocultar = false;
                self.destruir_pendiente = false;
                Accion::CrearOMostrar
            }
            Suceso::JuegoDetectado => {
                if !self.hay_bandeja {
                    // Sin bandeja no se destruye ni se arma nada.
                    return Accion::Ninguna;
                }
                // Arma primero, mira después: así, si el foco se pierde justo
                // entre leerlo y armar, el `CambioFoco(false)` encuentra la
                // espera armada y destruye igual (sin sondeo ni temporizador).
                self.esperando_ocultar = true;
                if self.tiene_foco {
                    Accion::Ninguna
                } else {
                    // Ya estaba sin foco: a la bandeja ya (gateada por el diálogo
                    // en el hilo trabajador, vía `IntentarDestruir`).
                    self.esperando_ocultar = false;
                    Accion::Destruir
                }
            }
            Suceso::CambioFoco {
                tiene,
                es_sesion_juego,
            } => {
                self.tiene_foco = tiene;
                if !tiene && self.esperando_ocultar && es_sesion_juego && self.hay_bandeja {
                    self.esperando_ocultar = false;
                    Accion::Destruir
                } else {
                    Accion::Ninguna
                }
            }
            // Empezar otra partida o terminar la de ahora apaga la espera, para
            // que no quede armada de una partida para la siguiente.
            Suceso::SesionIniciada | Suceso::SesionTerminada => {
                self.esperando_ocultar = false;
                Accion::Ninguna
            }
            Suceso::CerrarVentana { es_sesion_juego } => {
                if !es_sesion_juego {
                    Accion::Salir
                } else if self.hay_bandeja {
                    Accion::Destruir
                } else {
                    // Sin bandeja se mantiene la ventana (no dejar sin UI).
                    Accion::Ninguna
                }
            }
            Suceso::IntentarDestruir => {
                if self.dialogo_abierto {
                    self.destruir_pendiente = true;
                    Accion::Ninguna
                } else {
                    Accion::Destruir
                }
            }
            Suceso::Dialogo(abierto) => {
                self.dialogo_abierto = abierto;
                if !abierto && self.destruir_pendiente {
                    self.destruir_pendiente = false;
                    // El adaptador re-encola la destrucción; como el diálogo ya
                    // está cerrado, `IntentarDestruir` la hará de verdad.
                    Accion::Destruir
                } else {
                    Accion::Ninguna
                }
            }
            Suceso::VentanaDestruida => {
                self.limpiar_estado_ventana();
                Accion::Ninguna
            }
            Suceso::CreacionFallida => {
                self.limpiar_estado_ventana();
                Accion::Ninguna
            }
        }
    }

    /// Deja el estado de ventana en cero (sin foco, sin espera y sin
    /// destrucción pendiente): la usan tanto destruir como fallar al crear.
    fn limpiar_estado_ventana(&mut self) {
        self.esperando_ocultar = false;
        self.destruir_pendiente = false;
        // El foco de una ventana que ya no existe no vale.
        self.tiene_foco = false;
    }
}

/// `true` si hay que impedir la salida en `RunEvent::ExitRequested`. `code`
/// `None` = se cerró la última ventana (destruir a la bandeja): la app sigue.
/// `Some(_)` = `app.exit(n)` / `restart`: se deja salir.
pub fn debe_prevenir_salida(code: Option<i32>) -> bool {
    code.is_none()
}

/// `true` si, al no poder crear la ventana, la app debe cerrarse: solo en el
/// **arranque** y **sin bandeja** (quedaría viva sin ninguna interfaz). Si hay
/// bandeja, la app sigue y el próximo clic en la bandeja reintenta crearla; si
/// no es el arranque (un clic de bandeja), tampoco se cierra.
pub fn debe_salir_si_no_se_crea(es_arranque: bool, hay_bandeja: bool) -> bool {
    es_arranque && !hay_bandeja
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Máquina con bandeja ya creada y la ventana enfocada (el caso normal
    /// cuando el usuario está mirando la ventana y arranca un juego).
    fn con_bandeja_y_foco() -> MaquinaVentana {
        let mut m = MaquinaVentana::new();
        assert_eq!(m.recibir(Suceso::BandejaCreada(true)), Accion::Ninguna);
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: true,
                es_sesion_juego: false
            }),
            Accion::Ninguna
        );
        m
    }

    #[test]
    fn sin_foco_al_detectar_el_juego_se_destruye_ya() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        // La ventana no tiene el foco (el juego ya está al frente).
        m.recibir(Suceso::CambioFoco {
            tiene: false,
            es_sesion_juego: true,
        });
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Destruir);
    }

    #[test]
    fn recien_creada_sin_foco_conocido_al_detectar_se_destruye() {
        // No se supone el foco al crear: sin ningún evento `Focused`, la
        // máquina parte "sin foco". Si `set_focus` no trajo la ventana al
        // frente y nunca llega un `Focused(true)`, al detectar el juego se la
        // da por sin foco y se oculta ya (no queda viva toda la partida).
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Destruir);
    }

    #[test]
    fn con_foco_al_detectar_espera_y_se_destruye_al_perderlo() {
        let mut m = con_bandeja_y_foco();
        // Detecta con foco: espera, no destruye todavía.
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Ninguna);
        // Al perder el foco con el juego activo: a la bandeja.
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Destruir
        );
    }

    #[test]
    fn perder_el_foco_antes_de_detectar_destruye_igual() {
        // La carrera del foco: el foco se pierde justo antes de detectar.
        let mut m = con_bandeja_y_foco();
        // Llega primero el `CambioFoco(false)` (no hay espera armada: nada).
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
        // Y después la detección: como la máquina ya sabe que no hay foco,
        // destruye en el acto (no queda esperando un evento que no vendrá).
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Destruir);
    }

    #[test]
    fn abrir_desde_la_bandeja_cancela_la_espera() {
        let mut m = con_bandeja_y_foco();
        m.recibir(Suceso::JuegoDetectado); // arma la espera
        assert_eq!(m.recibir(Suceso::AbrirDesdeBandeja), Accion::CrearOMostrar);
        // Ya no se oculta al perder el foco (la abrí a propósito en la partida).
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
    }

    #[test]
    fn terminar_la_sesion_cancela_la_espera() {
        let mut m = con_bandeja_y_foco();
        m.recibir(Suceso::JuegoDetectado); // arma la espera
        m.recibir(Suceso::SesionTerminada);
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
    }

    #[test]
    fn empezar_otra_partida_no_hereda_la_espera_vieja() {
        // Detecta el juego con foco (arma), el juego se cierra
        // SIN que la ventana pierda el foco (la espera queda armada), se da
        // JUGAR otra vez y recién ahí la ventana pierde el foco, antes de
        // detectar el segundo juego: NO debe cerrarse.
        let mut m = con_bandeja_y_foco();
        m.recibir(Suceso::JuegoDetectado); // partida 1: arma
        m.recibir(Suceso::SesionTerminada); // el juego 1 se cerró
        m.recibir(Suceso::SesionIniciada); // JUGAR otra vez (juego 2)
        // Pierde el foco antes de detectar el juego 2: no se cierra.
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna,
            "la espera del juego 1 no debe cerrar la ventana en el juego 2"
        );
        // Y el juego 2, al detectarse sin foco, sí se oculta como corresponde.
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Destruir);
    }

    #[test]
    fn sin_bandeja_al_detectar_el_juego_no_hace_nada() {
        let mut m = MaquinaVentana::new(); // sin bandeja
        m.recibir(Suceso::CambioFoco {
            tiene: false,
            es_sesion_juego: true,
        });
        assert_eq!(m.recibir(Suceso::JuegoDetectado), Accion::Ninguna);
    }

    #[test]
    fn sin_bandeja_la_x_con_sesion_de_juego_mantiene_la_ventana() {
        let mut m = MaquinaVentana::new(); // sin bandeja
        assert_eq!(
            m.recibir(Suceso::CerrarVentana {
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
    }

    #[test]
    fn la_x_sin_sesion_de_juego_pide_salir() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        assert_eq!(
            m.recibir(Suceso::CerrarVentana {
                es_sesion_juego: false
            }),
            Accion::Salir
        );
    }

    #[test]
    fn la_x_con_sesion_de_juego_y_bandeja_va_a_la_bandeja() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        assert_eq!(
            m.recibir(Suceso::CerrarVentana {
                es_sesion_juego: true
            }),
            Accion::Destruir
        );
    }

    #[test]
    fn abrir_y_cerrar_varias_veces_da_siempre_la_misma_decision() {
        // La ventana única la garantiza el hilo trabajador (crea si no hay,
        // si no muestra); aquí se comprueba que las decisiones son las esperadas
        // en cualquier orden de abrir/cerrar.
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        for _ in 0..3 {
            assert_eq!(m.recibir(Suceso::AbrirDesdeBandeja), Accion::CrearOMostrar);
            assert_eq!(
                m.recibir(Suceso::CerrarVentana {
                    es_sesion_juego: true
                }),
                Accion::Destruir
            );
            m.recibir(Suceso::VentanaDestruida);
        }
    }

    #[test]
    fn varias_ordenes_de_abrir_seguidas_son_todas_crear_o_mostrar() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        // Tres clics casi a la vez: el trabajador las procesa de a una y deja
        // una sola ventana; la decisión siempre es "crear o mostrar".
        for _ in 0..3 {
            assert_eq!(m.recibir(Suceso::AbrirDesdeBandeja), Accion::CrearOMostrar);
        }
    }

    #[test]
    fn un_dialogo_abierto_aplaza_la_destruccion_y_al_cerrarlo_se_hace() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        m.recibir(Suceso::Dialogo(true));
        // Con el diálogo abierto, intentar destruir la aplaza.
        assert_eq!(m.recibir(Suceso::IntentarDestruir), Accion::Ninguna);
        // Al cerrar el diálogo, la destrucción aplazada corre.
        assert_eq!(m.recibir(Suceso::Dialogo(false)), Accion::Destruir);
    }

    #[test]
    fn abrir_desde_la_bandeja_cancela_la_destruccion_aplazada() {
        // Si abro la ventana desde la bandeja antes de que la
        // destrucción aplazada se ejecute, se cancela.
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        m.recibir(Suceso::Dialogo(true));
        assert_eq!(m.recibir(Suceso::IntentarDestruir), Accion::Ninguna); // aplazada
        assert_eq!(m.recibir(Suceso::AbrirDesdeBandeja), Accion::CrearOMostrar);
        // Al cerrarse el diálogo ya no se destruye: se canceló.
        assert_eq!(m.recibir(Suceso::Dialogo(false)), Accion::Ninguna);
    }

    #[test]
    fn sin_dialogo_intentar_destruir_destruye() {
        let mut m = MaquinaVentana::new();
        m.recibir(Suceso::BandejaCreada(true));
        assert_eq!(m.recibir(Suceso::IntentarDestruir), Accion::Destruir);
    }

    #[test]
    fn ventana_destruida_limpia_el_estado() {
        let mut m = con_bandeja_y_foco();
        m.recibir(Suceso::JuegoDetectado); // arma la espera
        m.recibir(Suceso::VentanaDestruida);
        // Sin ventana no hay foco ni espera: un `CambioFoco` no destruye nada.
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
    }

    #[test]
    fn tras_un_fallo_de_creacion_la_maquina_queda_limpia() {
        let mut m = con_bandeja_y_foco();
        m.recibir(Suceso::JuegoDetectado); // arma una espera
        // Falla crear la ventana: el estado queda en cero.
        assert_eq!(m.recibir(Suceso::CreacionFallida), Accion::Ninguna);
        // Sin foco y sin espera: un `CambioFoco(false)` no destruye nada.
        assert_eq!(
            m.recibir(Suceso::CambioFoco {
                tiene: false,
                es_sesion_juego: true
            }),
            Accion::Ninguna
        );
        // Y el próximo clic en la bandeja vuelve a crear/mostrar.
        assert_eq!(m.recibir(Suceso::AbrirDesdeBandeja), Accion::CrearOMostrar);
    }

    #[test]
    fn code_none_previene_la_salida_y_some_la_deja() {
        // Se cerró la última ventana (destruir a la bandeja): no salir.
        assert!(debe_prevenir_salida(None));
        // app.exit(0) / exit(n): dejar salir.
        assert!(!debe_prevenir_salida(Some(0)));
        assert!(!debe_prevenir_salida(Some(1)));
    }

    #[test]
    fn el_exit_del_fallo_de_creacion_no_se_frena() {
        // Al fallar la creación en el arranque sin bandeja, la app sale con
        // `app.exit(1)`: ese `ExitRequested` llega con `code: Some(1)`, que
        // `debe_prevenir_salida` NO debe frenar (si lo frenara, quedaría viva
        // sin interfaz).
        assert!(!debe_prevenir_salida(Some(1)));
    }

    #[test]
    fn solo_se_sale_si_falla_la_creacion_en_el_arranque_y_sin_bandeja() {
        // (es_arranque, hay_bandeja) -> ¿salir?
        assert!(
            debe_salir_si_no_se_crea(true, false),
            "arranque sin bandeja: sin UI, se cierra"
        );
        assert!(
            !debe_salir_si_no_se_crea(true, true),
            "arranque con bandeja: sigue, reintenta desde la bandeja"
        );
        assert!(
            !debe_salir_si_no_se_crea(false, false),
            "clic de bandeja (no arranque): no se cierra"
        );
        assert!(!debe_salir_si_no_se_crea(false, true));
    }
}
