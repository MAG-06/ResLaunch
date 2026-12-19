//! Buzón de avisos: lo que pasó mientras React no escuchaba.
//!
//! Con la ventana destruida no hay WebView ni quien reciba los eventos. El
//! buzón guarda en memoria el último `modo-restaurado`, el último `error` y si
//! quedó un "Salir" pendiente, para que React los pida al montar
//! (`tomar_avisos`) y no se pierdan. Todo vive en memoria, nunca en disco.
//!
//! "React escucha" arranca cuando llama a `tomar_avisos` (al montar, después de
//! suscribirse) y termina cuando se destruye la ventana. Mientras no escucha,
//! se guarda; mientras escucha, se emite como siempre.
//!
//! `NotificadorBuzon` envuelve al notificador real: **siempre emite** (si no
//! hay ventana, el emit no llega a nadie) y, si React no escucha, además
//! guarda. Desde que React llama a `tomar_avisos`, deja de guardar.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use crate::dominio::{ErrorApp, Evento, Modo, Motivo};
use crate::puertos::Notificador;

/// Lo que devuelve `tomar_avisos`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Avisos {
    pub salir: bool,
    pub restauracion: Option<RestauracionAviso>,
    pub error: Option<ErrorApp>,
}

/// El último `modo-restaurado` guardado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestauracionAviso {
    pub motivo: Motivo,
    pub modo: Modo,
    /// La sesión restaurada era de un juego (`true`) o de "Aplicar" (`false`).
    pub de_juego: bool,
}

#[derive(Default)]
struct Estado {
    /// React pidió `tomar_avisos` y la ventana sigue viva.
    react_escucha: bool,
    /// Si la sesión en curso es de un juego (para `de_juego` de la restauración).
    de_juego_actual: bool,
    salir: bool,
    restauracion: Option<RestauracionAviso>,
    error: Option<ErrorApp>,
}

/// Buzón compartido. Lo escribe [`NotificadorBuzon`] (y algún caso de uso que
/// marca el tipo de sesión); lo lee el comando `tomar_avisos`; la ventana lo
/// avisa al destruirse.
#[derive(Default)]
pub struct Buzon {
    estado: Mutex<Estado>,
}

impl Buzon {
    pub fn new() -> Self {
        Self::default()
    }

    fn con<T>(&self, accion: impl FnOnce(&mut Estado) -> T) -> T {
        let mut estado = self.estado.lock().unwrap_or_else(PoisonError::into_inner);
        accion(&mut estado)
    }

    /// React llama a `tomar_avisos`: entrega lo guardado (una sola vez), lo
    /// borra y, desde ahora, se considera que React escucha.
    pub fn tomar(&self) -> Avisos {
        self.con(|e| {
            e.react_escucha = true;
            Avisos {
                salir: std::mem::take(&mut e.salir),
                restauracion: e.restauracion.take(),
                error: e.error.take(),
            }
        })
    }

    /// La ventana (y con ella el WebView) se destruyó: React deja de escuchar.
    pub fn ventana_destruida(&self) {
        self.con(|e| e.react_escucha = false);
    }

    /// Empieza otra sesión: se fija su tipo y se borran los avisos de la
    /// anterior (`restauracion` y `error`). No toca `salir`.
    pub fn nueva_partida(&self, de_juego: bool) {
        self.con(|e| {
            e.de_juego_actual = de_juego;
            e.restauracion = None;
            e.error = None;
        });
    }

    /// Fija el tipo de la sesión que se está restaurando sin borrar nada (para
    /// el arranque, que recupera una sesión vieja y la restaura en el acto).
    pub fn marcar_de_juego(&self, de_juego: bool) {
        self.con(|e| e.de_juego_actual = de_juego);
    }

    /// Observa un evento: si React no escucha, lo guarda.
    pub fn observar(&self, evento: &Evento) {
        match evento {
            Evento::SesionIniciada(_) => self.nueva_partida(true),
            Evento::ModoRestaurado(r) => self.con(|e| {
                // Una restauración cierra cualquier "Salir" pendiente.
                e.salir = false;
                if !e.react_escucha {
                    e.restauracion = Some(RestauracionAviso {
                        motivo: r.motivo,
                        modo: r.modo,
                        de_juego: e.de_juego_actual,
                    });
                }
            }),
            Evento::Error(err) => self.con(|e| {
                if !e.react_escucha {
                    e.error = Some(err.clone());
                }
            }),
            Evento::SalirSolicitado(_) => self.con(|e| {
                if !e.react_escucha {
                    e.salir = true;
                }
            }),
            Evento::JuegoDetectado(_) | Evento::JuegoCerrado(_) => {}
        }
    }
}

/// Notificador que, además de emitir, alimenta el [`Buzon`].
pub struct NotificadorBuzon {
    interno: Arc<dyn Notificador + Send + Sync>,
    buzon: Arc<Buzon>,
}

impl NotificadorBuzon {
    pub fn new(interno: Arc<dyn Notificador + Send + Sync>, buzon: Arc<Buzon>) -> Self {
        Self { interno, buzon }
    }
}

impl Notificador for NotificadorBuzon {
    fn emitir(&self, evento: Evento) {
        self.buzon.observar(&evento);
        self.interno.emitir(evento);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::NotificadorMemoria;
    use crate::dominio::{JuegoCerrado, ModoRestaurado, SalirSolicitado, SesionIniciada};

    const MODO: Modo = Modo::new(1920, 1080, 60);

    fn entorno() -> (Arc<Buzon>, Arc<NotificadorMemoria>, NotificadorBuzon) {
        let buzon = Arc::new(Buzon::new());
        let memoria = Arc::new(NotificadorMemoria::default());
        let notificador = NotificadorBuzon::new(memoria.clone(), buzon.clone());
        (buzon, memoria, notificador)
    }

    fn restaurado(motivo: Motivo) -> Evento {
        Evento::ModoRestaurado(ModoRestaurado { motivo, modo: MODO })
    }

    fn iniciada() -> Evento {
        Evento::SesionIniciada(SesionIniciada {
            juego_id: "demo".into(),
            monitor_id: "m".into(),
            modo_aplicado: MODO,
        })
    }

    #[test]
    fn sin_ventana_guarda_y_siempre_emite() {
        let (buzon, memoria, n) = entorno();
        // Empieza una partida de juego y después se restaura por cierre.
        n.emitir(iniciada());
        n.emitir(restaurado(Motivo::JuegoCerrado));

        // Se emitió todo (como hoy), haya o no ventana.
        assert_eq!(
            memoria.nombres(),
            vec!["sesion-iniciada", "modo-restaurado"]
        );

        // Y quedó guardado para cuando React monte.
        let avisos = buzon.tomar();
        assert_eq!(
            avisos,
            Avisos {
                salir: false,
                restauracion: Some(RestauracionAviso {
                    motivo: Motivo::JuegoCerrado,
                    modo: MODO,
                    de_juego: true,
                }),
                error: None,
            }
        );
    }

    #[test]
    fn tomar_entrega_una_sola_vez() {
        let (buzon, _m, n) = entorno();
        n.emitir(restaurado(Motivo::Detener));
        assert!(buzon.tomar().restauracion.is_some());
        // La segunda vez ya no hay nada.
        assert_eq!(
            buzon.tomar(),
            Avisos {
                salir: false,
                restauracion: None,
                error: None,
            }
        );
    }

    #[test]
    fn mientras_react_escucha_no_guarda() {
        let (buzon, _m, n) = entorno();
        buzon.tomar(); // ahora React escucha
        n.emitir(restaurado(Motivo::Detener));
        n.emitir(Evento::Error(ErrorApp::fallo_restaurar()));
        assert_eq!(
            buzon.tomar(),
            Avisos {
                salir: false,
                restauracion: None,
                error: None,
            },
            "escuchando, no se guarda nada"
        );
    }

    #[test]
    fn al_destruir_la_ventana_vuelve_a_guardar() {
        let (buzon, _m, n) = entorno();
        buzon.tomar(); // React escucha
        buzon.ventana_destruida(); // y deja de escuchar
        n.emitir(Evento::Error(ErrorApp::fallo_restaurar()));
        assert_eq!(buzon.tomar().error, Some(ErrorApp::fallo_restaurar()));
    }

    #[test]
    fn guarda_error_y_restauracion_juntos() {
        // El caso "el juego no se detecta": salen los dos.
        let (buzon, _m, n) = entorno();
        n.emitir(iniciada());
        n.emitir(Evento::Error(ErrorApp::proceso_no_detectado()));
        n.emitir(restaurado(Motivo::Error));

        let avisos = buzon.tomar();
        assert_eq!(avisos.error, Some(ErrorApp::proceso_no_detectado()));
        assert_eq!(avisos.restauracion.map(|r| r.motivo), Some(Motivo::Error));
    }

    #[test]
    fn otra_partida_limpia_los_avisos_viejos() {
        let (buzon, _m, n) = entorno();
        n.emitir(restaurado(Motivo::JuegoCerrado));
        n.emitir(Evento::Error(ErrorApp::fallo_restaurar()));
        // Empieza otra partida: se borran restauración y error.
        n.emitir(iniciada());
        let avisos = buzon.tomar();
        assert_eq!(avisos.restauracion, None);
        assert_eq!(avisos.error, None);
    }

    #[test]
    fn de_juego_es_falso_para_aplicar_y_verdadero_para_juego() {
        // Aplicar: nueva_partida(false) explícito (lo hace el comando aplicar_modo).
        let (buzon, _m, n) = entorno();
        buzon.nueva_partida(false);
        n.emitir(restaurado(Motivo::Restaurar));
        assert!(!buzon.tomar().restauracion.unwrap().de_juego);

        // Juego: sesion-iniciada marca de_juego true.
        let (buzon, _m, n) = entorno();
        n.emitir(iniciada());
        n.emitir(restaurado(Motivo::JuegoCerrado));
        assert!(buzon.tomar().restauracion.unwrap().de_juego);
    }

    #[test]
    fn de_juego_del_arranque_se_marca_aparte() {
        // El arranque recupera una sesión de juego vieja y la restaura.
        let (buzon, _m, n) = entorno();
        buzon.marcar_de_juego(true);
        n.emitir(restaurado(Motivo::Arranque));
        assert!(buzon.tomar().restauracion.unwrap().de_juego);
    }

    #[test]
    fn salir_se_guarda_sin_ventana_y_una_restauracion_lo_cancela() {
        let (buzon, _m, n) = entorno();
        n.emitir(Evento::SalirSolicitado(SalirSolicitado {}));
        // Si no se entrega y la sesión termina, salir vuelve a false.
        let (buzon2, _m2, n2) = entorno();
        n2.emitir(Evento::SalirSolicitado(SalirSolicitado {}));
        n2.emitir(restaurado(Motivo::JuegoCerrado));
        assert!(!buzon2.tomar().salir, "la restauración canceló el salir");

        // Sin restauración de por medio, salir sobrevive hasta tomarlo.
        assert!(buzon.tomar().salir);
    }

    #[test]
    fn eventos_que_no_se_guardan_no_estorban() {
        let (buzon, _m, n) = entorno();
        n.emitir(Evento::JuegoCerrado(JuegoCerrado {
            juego_id: "demo".into(),
        }));
        assert_eq!(
            buzon.tomar(),
            Avisos {
                salir: false,
                restauracion: None,
                error: None,
            }
        );
    }
}
