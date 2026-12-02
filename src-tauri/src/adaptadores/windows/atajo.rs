//! `Atajo` con `RegisterHotKey` (`Ctrl+Alt+Shift+R`).
//!
//! - Hilo propio `reslaunch-atajo` con su cola de mensajes: registra el
//!   atajo sin ventana (`HWND` nulo, el atajo es de este hilo) con
//!   `MOD_NOREPEAT` (mantener apretado no repite) y espera con `GetMessageW`.
//! - Con `WM_HOTKEY` solo hace `try_send(())`: nunca restaura aquí, así el
//!   bucle de mensajes no se traba. Si ya hay un aviso pendiente, se descarta.
//! - Parada: `PostThreadMessageW(WM_QUIT)` → sale del bucle → el **mismo
//!   hilo** llama `UnregisterHotKey` (desde otro hilo no se puede) y suelta
//!   el `SyncSender`. Si no llega a hacerlo, Windows lo libera al cerrar el
//!   proceso.
//! - Si la combinación está ocupada: registro técnico y `false`; la app
//!   sigue sin atajo.

use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey, VK_R,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT, WM_USER,
};

use crate::puertos::Atajo;

/// Identificador del atajo dentro de este hilo.
const ID_ATAJO: i32 = 1;

/// Cuánto se espera a que el hilo diga si pudo registrar.
const ESPERA_REGISTRO: Duration = Duration::from_secs(2);

/// `Ctrl+Alt+Shift`, sin repetición al mantener.
fn modificadores() -> HOT_KEY_MODIFIERS {
    MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT
}

#[derive(Default)]
pub struct AtajoWindows {
    /// Id del hilo (para `PostThreadMessageW`) y su `JoinHandle`.
    hilo: Mutex<Option<(u32, JoinHandle<()>)>>,
}

impl AtajoWindows {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Atajo for AtajoWindows {
    fn iniciar(&self, aviso: SyncSender<()>) -> bool {
        let (listo, esperar_listo) = mpsc::channel::<(u32, bool)>();
        let creado = thread::Builder::new()
            .name("reslaunch-atajo".into())
            .spawn(move || correr(aviso, listo));
        let hilo = match creado {
            Ok(hilo) => hilo,
            Err(error) => {
                registrar!("[atajo] no se pudo crear el hilo del atajo: {error}");
                return false;
            }
        };
        match esperar_listo.recv_timeout(ESPERA_REGISTRO) {
            Ok((id_hilo, true)) => {
                registrar!("[atajo] Ctrl+Alt+Shift+R registrado");
                *self.hilo.lock().unwrap_or_else(PoisonError::into_inner) = Some((id_hilo, hilo));
                true
            }
            Ok((_, false)) => {
                let _ = hilo.join();
                false
            }
            Err(error) => {
                registrar!("[atajo] el hilo del atajo no respondió: {error}");
                false
            }
        }
    }

    fn detener(&self) {
        let tomado = self
            .hilo
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some((id_hilo, hilo)) = tomado else {
            return;
        };
        // SAFETY: solo deja un mensaje en la cola del hilo del atajo, que
        // existe (se creó con `PeekMessageW` antes de avisar que estaba listo).
        let enviado = unsafe { PostThreadMessageW(id_hilo, WM_QUIT, WPARAM(0), LPARAM(0)) };
        match enviado {
            Ok(()) => {
                if hilo.join().is_err() {
                    registrar!("[atajo] el hilo del atajo entró en pánico");
                }
            }
            // Sin `join`: si el mensaje no llegó, el hilo seguiría esperando.
            Err(error) => registrar!("[atajo] no se pudo parar el hilo del atajo: {error}"),
        }
    }
}

/// Cuerpo del hilo `reslaunch-atajo`.
fn correr(aviso: SyncSender<()>, listo: mpsc::Sender<(u32, bool)>) {
    // SAFETY: llamadas Win32 del propio hilo sobre un `MSG` local. El atajo
    // se registra y se quita en este mismo hilo.
    unsafe {
        let mut msg = MSG::default();
        // Crea la cola de mensajes del hilo antes de que nadie le escriba.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let id_hilo = GetCurrentThreadId();

        if let Err(error) = RegisterHotKey(None, ID_ATAJO, modificadores(), u32::from(VK_R.0)) {
            registrar!(
                "[atajo] Ctrl+Alt+Shift+R está ocupado por otra app; la app sigue sin atajo ({error}, código {})",
                GetLastError().0
            );
            let _ = listo.send((id_hilo, false));
            return;
        }
        let _ = listo.send((id_hilo, true));

        // 0 = WM_QUIT; -1 = error.
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_HOTKEY && msg.wParam.0 == ID_ATAJO as usize {
                match aviso.try_send(()) {
                    Ok(()) | Err(TrySendError::Full(())) => {}
                    Err(TrySendError::Disconnected(())) => {
                        registrar!("[atajo] el trabajador ya no escucha");
                    }
                }
            }
        }

        if let Err(error) = UnregisterHotKey(None, ID_ATAJO) {
            registrar!("[atajo] no se pudo quitar el atajo: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_combinacion_es_ctrl_alt_shift_r_sin_repeticion() {
        let m = modificadores();
        for parte in [MOD_CONTROL, MOD_ALT, MOD_SHIFT, MOD_NOREPEAT] {
            assert_eq!(m.0 & parte.0, parte.0);
        }
        assert_eq!(VK_R.0, 0x52);
    }
}
