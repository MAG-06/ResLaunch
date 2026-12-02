//! `Notificador` sobre los eventos de Tauri (`AppHandle::emit`).
//! Junto con `bandeja.rs`, `comandos.rs` y `lib.rs`, es lo único que conoce
//! Tauri.

use ::tauri::{AppHandle, Emitter};

use crate::dominio::Evento;
use crate::puertos::Notificador;

pub struct NotificadorTauri {
    app: AppHandle,
}

impl NotificadorTauri {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl Notificador for NotificadorTauri {
    /// `Evento` se serializa sin etiqueta: el payload sale tal cual.
    fn emitir(&self, evento: Evento) {
        // A stderr también, para seguir el flujo en la consola de la build
        // portable (los payloads no llevan datos sensibles).
        registrar!(
            "[evento] {} {}",
            evento.nombre(),
            serde_json::to_string(&evento).unwrap_or_default()
        );
        if let Err(error) = self.app.emit(evento.nombre(), &evento) {
            registrar!(
                "[notificador] no se pudo emitir {}: {error}",
                evento.nombre()
            );
        }
    }
}
