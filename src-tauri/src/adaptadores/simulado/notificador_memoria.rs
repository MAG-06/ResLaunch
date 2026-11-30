use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use super::bloquear;
use crate::dominio::Evento;
use crate::puertos::Notificador;

/// `Notificador` que guarda los eventos en orden, para los tests.
#[derive(Default)]
pub struct NotificadorMemoria {
    eventos: Mutex<Vec<Evento>>,
    aviso: Condvar,
}

impl NotificadorMemoria {
    /// Copia de los eventos emitidos hasta ahora, en orden.
    pub fn eventos(&self) -> Vec<Evento> {
        bloquear(&self.eventos).clone()
    }

    /// Solo los nombres (`"modo-restaurado"`, …), en orden.
    pub fn nombres(&self) -> Vec<&'static str> {
        bloquear(&self.eventos).iter().map(Evento::nombre).collect()
    }

    /// Espera hasta que `listo(&eventos)` sea `true` o pase `tope`.
    pub fn esperar(&self, tope: Duration, listo: impl Fn(&[Evento]) -> bool) -> bool {
        let eventos = bloquear(&self.eventos);
        let (_eventos, espera) = self
            .aviso
            .wait_timeout_while(eventos, tope, |e| !listo(e))
            .unwrap_or_else(PoisonError::into_inner);
        !espera.timed_out()
    }
}

impl Notificador for NotificadorMemoria {
    fn emitir(&self, evento: Evento) {
        bloquear(&self.eventos).push(evento);
        self.aviso.notify_all();
    }
}
