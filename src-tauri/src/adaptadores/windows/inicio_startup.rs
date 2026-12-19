//! `Inicio` para la versión **empaquetada**: usa la tarea de inicio del
//! paquete (WinRT `StartupTask`), **nunca** `Run` ni `StartupApproved`.
//!
//! - `TaskId` fijo: [`TAREA_ID`] (`ResLaunchStartup`). Debe coincidir con el
//!   `TaskId` que el manifiesto del paquete declara para la tarea de inicio.
//! - Toda llamada WinRT va en un hilo MTA (ver [`super::paquete::en_mta`]); el
//!   hilo principal queda en STA para Tauri.
//! - El mapeo de estados es puro y vive en el dominio
//!   ([`estado_inicio_de_tarea`]); aquí solo se traduce el `StartupTaskState`
//!   crudo a [`EstadoTarea`] (un valor que no reconocemos se registra con su
//!   número y se pasa como `None`).
//! - Cualquier fallo WinRT → `FALLO_INICIO`. Al cambiar, el caso de uso relee
//!   el estado (`poner` aquí solo hace la acción).
//!
//! Ningún test llama a la WinAPI: la decisión está en el dominio (función pura
//! con tests) y el adaptador simulado cubre el contrato del puerto.

use std::future::{Future, IntoFuture};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::core::HSTRING;

use super::paquete::en_mta;
use crate::dominio::{ErrorApp, EstadoInicio, EstadoTarea, estado_inicio_de_tarea};
use crate::puertos::Inicio;

/// Id de la tarea de inicio; coincide con el manifiesto del paquete.
const TAREA_ID: &str = "ResLaunchStartup";

#[derive(Default)]
pub struct InicioStartup;

impl InicioStartup {
    pub fn new() -> Self {
        Self
    }
}

impl Inicio for InicioStartup {
    fn estado(&self) -> Result<EstadoInicio, ErrorApp> {
        let estado_crudo = en_mta(|| -> windows::core::Result<StartupTaskState> {
            let tarea = esperar(StartupTask::GetAsync(&HSTRING::from(TAREA_ID))?)?;
            tarea.State()
        });
        let estado_crudo = traer(estado_crudo, "leer el estado de la tarea de inicio")?;
        estado_inicio_de_tarea(mapear(estado_crudo))
    }

    fn poner(&self, activo: bool) -> Result<(), ErrorApp> {
        if activo {
            let resultado = en_mta(|| -> windows::core::Result<StartupTaskState> {
                let tarea = esperar(StartupTask::GetAsync(&HSTRING::from(TAREA_ID))?)?;
                esperar(tarea.RequestEnableAsync()?)
            });
            traer(resultado, "habilitar la tarea de inicio")?;
        } else {
            let resultado = en_mta(|| -> windows::core::Result<()> {
                let tarea = esperar(StartupTask::GetAsync(&HSTRING::from(TAREA_ID))?)?;
                tarea.Disable()
            });
            traer(resultado, "deshabilitar la tarea de inicio")?;
        }
        Ok(())
    }
}

/// Espera (bloqueando) a que una operación WinRT asíncrona termine y devuelve
/// su resultado. Se llama solo dentro del hilo MTA de [`en_mta`]. En
/// `windows-future` 0.3 no hay un `get()` que bloquee, pero la operación es un
/// `Future`: se agota con un ejecutor mínimo (`park`/`unpark`), sin crates
/// extra. Estas operaciones de `StartupTask` terminan en el acto.
fn esperar<T, O>(op: O) -> windows::core::Result<T>
where
    O: IntoFuture<Output = windows::core::Result<T>>,
{
    agotar(op.into_future())
}

/// Despierta al hilo que espera en [`agotar`].
struct Despertar(std::thread::Thread);

impl Wake for Despertar {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

/// Ejecutor de bloqueo mínimo: sondea el futuro y, mientras no esté listo,
/// aparca el hilo hasta que el `Waker` lo despierte. Solo `std`.
fn agotar<F: Future>(futuro: F) -> F::Output {
    let waker = Waker::from(Arc::new(Despertar(std::thread::current())));
    let mut contexto = Context::from_waker(&waker);
    let mut futuro = pin!(futuro);
    loop {
        match futuro.as_mut().poll(&mut contexto) {
            Poll::Ready(valor) => return valor,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// Convierte el resultado del hilo MTA en `Result<_, ErrorApp>`: `None` (el
/// hilo falló) y `Err` (fallo WinRT) → `FALLO_INICIO`, con el detalle al
/// registro.
fn traer<T>(resultado: Option<windows::core::Result<T>>, que: &str) -> Result<T, ErrorApp> {
    match resultado {
        Some(Ok(valor)) => Ok(valor),
        Some(Err(error)) => {
            registrar!(
                "[inicio] no se pudo {que} (HRESULT {:#010x})",
                error.code().0
            );
            Err(ErrorApp::fallo_inicio())
        }
        None => {
            registrar!("[inicio] el hilo WinRT falló al {que}");
            Err(ErrorApp::fallo_inicio())
        }
    }
}

/// `StartupTaskState` crudo → [`EstadoTarea`] del dominio. Un valor que no
/// reconocemos se registra con su número y se devuelve `None` (→ `FALLO_INICIO`
/// en el dominio). Se compara con `==` (no con patrones) porque las variantes
/// WinRT son constantes de un `struct`, no variantes de `enum`.
fn mapear(estado: StartupTaskState) -> Option<EstadoTarea> {
    Some(if estado == StartupTaskState::Enabled {
        EstadoTarea::Habilitada
    } else if estado == StartupTaskState::EnabledByPolicy {
        EstadoTarea::HabilitadaPorPolitica
    } else if estado == StartupTaskState::Disabled {
        EstadoTarea::Deshabilitada
    } else if estado == StartupTaskState::DisabledByUser {
        EstadoTarea::DeshabilitadaPorUsuario
    } else if estado == StartupTaskState::DisabledByPolicy {
        EstadoTarea::DeshabilitadaPorPolitica
    } else {
        registrar!(
            "[inicio] StartupTaskState desconocido ({}): FALLO_INICIO",
            estado.0
        );
        return None;
    })
}
