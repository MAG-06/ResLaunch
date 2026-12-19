//! `ControlVentana` falso para los tests: no hay ventana ni WebView, solo
//! cuenta las órdenes que recibe. Las decisiones puras se prueban aparte, en
//! `crate::ventana` ([`crate::ventana::MaquinaVentana`]); aquí solo interesa que
//! los casos de uso avisen al control cuando toca (detectar, sesión
//! iniciada/terminada).

use std::sync::Mutex;

use super::bloquear;
use crate::puertos::ControlVentana;

#[derive(Default)]
pub struct ControlVentanaSimulado {
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    detectar: usize,
    sesion_iniciada: usize,
    sesion_terminada: usize,
}

impl ControlVentanaSimulado {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cuántas veces se avisó "juego detectado" (debe ser una por partida).
    pub fn detectar_llamado(&self) -> usize {
        bloquear(&self.estado).detectar
    }

    /// Cuántas veces se avisó que empezó una sesión de juego.
    pub fn sesion_iniciada_llamado(&self) -> usize {
        bloquear(&self.estado).sesion_iniciada
    }

    /// Cuántas veces se avisó que terminó la sesión de juego.
    pub fn sesion_terminada_llamado(&self) -> usize {
        bloquear(&self.estado).sesion_terminada
    }
}

impl ControlVentana for ControlVentanaSimulado {
    fn crear_o_mostrar(&self) {}

    fn crear_al_arrancar(&self) {}

    fn cerrar(&self, _es_sesion_juego: bool) -> bool {
        false
    }

    fn al_detectar_juego(&self) {
        bloquear(&self.estado).detectar += 1;
    }

    fn foco(&self, _tiene: bool, _es_juego: bool) {}

    fn sesion_iniciada(&self) {
        bloquear(&self.estado).sesion_iniciada += 1;
    }

    fn sesion_terminada(&self) {
        bloquear(&self.estado).sesion_terminada += 1;
    }

    fn hwnd(&self) -> Option<isize> {
        None
    }

    fn dialogo(&self, _abierto: bool) {}

    fn marcar_bandeja(&self, _ok: bool) {}
}
