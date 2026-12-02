use std::sync::Mutex;
use std::sync::mpsc::SyncSender;

use super::bloquear;
use crate::puertos::Atajo;

/// Atajo falso: no registra nada en Windows. `pulsar()` hace lo que haría
/// el adaptador real con `WM_HOTKEY`.
pub struct AtajoSimulado {
    registra: bool,
    aviso: Mutex<Option<SyncSender<()>>>,
}

impl AtajoSimulado {
    /// `registra = false` imita una combinación ocupada por otra app.
    pub fn new(registra: bool) -> Self {
        Self {
            registra,
            aviso: Mutex::new(None),
        }
    }

    /// Una pulsación. `true` si el aviso entró en la cola; `false` si ya
    /// había uno pendiente (se descarta) o el atajo no está activo.
    pub fn pulsar(&self) -> bool {
        bloquear(&self.aviso)
            .as_ref()
            .is_some_and(|aviso| aviso.try_send(()).is_ok())
    }
}

impl Atajo for AtajoSimulado {
    fn iniciar(&self, aviso: SyncSender<()>) -> bool {
        if !self.registra {
            registrar!("[atajo] (simulado) la combinación está ocupada");
            return false;
        }
        *bloquear(&self.aviso) = Some(aviso);
        true
    }

    fn detener(&self) {
        bloquear(&self.aviso).take();
    }
}
