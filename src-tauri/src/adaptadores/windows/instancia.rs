//! Instancia única: una sola copia de ResLaunch a la vez, y aviso a la que ya
//! corre para que muestre su ventana.
//!
//! Corre **lo primero** en `run()`, antes de `recuperar_al_arrancar`, del
//! atajo y de la bandeja, para que una 2.ª copia no toque `sesion.json` ni la
//! pantalla.
//!
//! Mecanismo (solo WinAPI, sin plugins ni crates nuevos):
//! - Todas las copias crean/abren primero un **evento con nombre** (auto-reset,
//!   sin señal): así la señal queda guardada hasta que la 1.ª la espere.
//! - Después crean/abren un **mutex con nombre** y prueban tomarlo sin esperar.
//!   `WAIT_OBJECT_0`/`WAIT_ABANDONED` = somos la 1.ª (no lo soltamos: Windows lo
//!   libera al morir el proceso, tras `terminar_al_salir`).
//! - 2.ª copia normal: `AllowSetForegroundWindow(ASFW_ANY)` → señal → espera el
//!   mutex hasta 2 s. Si lo obtiene (la 1.ª murió), limpia el evento y arranca
//!   como 1.ª; si no, sale.
//! - 2.ª copia con `--minimized`: sale en silencio, sin señal ni espera.
//! - Acceso denegado (otra copia con más permisos): sale sin tocar nada. Otro
//!   fallo: arranque normal + log.
//!
//! La **decisión** (`decidir`, `tras_avisar`, `nombres`) es pura y con tests; la
//! WinAPI no se prueba (como el resto de `adaptadores/windows`).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::AppHandle;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, ResetEvent, SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::PCWSTR;

use super::a_wide;
use crate::adaptadores::tauri::bandeja;

/// Cuánto espera la 2.ª copia normal a quedarse con el mutex si la 1.ª se está
/// cerrando.
const ESPERA_MUTEX: Duration = Duration::from_secs(2);

/// Resultado de intentar crear/tomar el mutex, tal como lo ve la WinAPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intento {
    /// Tomamos el mutex: no había otra copia (o la anterior lo abandonó).
    Duenos,
    /// Otra copia tiene el mutex: somos la segunda.
    Ocupado,
    /// Acceso denegado: hay otra copia con más permisos.
    AccesoDenegado,
    /// Cualquier otro fallo de la WinAPI.
    OtroFallo,
}

/// Qué hace la copia según el intento y si arrancó con `--minimized`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    /// Seguir el arranque como primera instancia.
    Primera,
    /// Segunda normal: avisar a la primera y esperar el mutex.
    Avisar,
    /// Segunda con `--minimized`: salir en silencio.
    SalirCallado,
    /// Salir sin tocar nada (acceso denegado).
    SalirSinTocar,
}

/// Decisión inicial a partir del intento con el mutex y de `--minimized`.
pub fn decidir(intento: Intento, minimizado: bool) -> Accion {
    match intento {
        // Otro fallo: arranque normal (mejor abrir que quedarse sin app).
        Intento::Duenos | Intento::OtroFallo => Accion::Primera,
        Intento::AccesoDenegado => Accion::SalirSinTocar,
        Intento::Ocupado if minimizado => Accion::SalirCallado,
        Intento::Ocupado => Accion::Avisar,
    }
}

/// Tras avisar y esperar el mutex: si lo obtuvo, la 1.ª murió y esta pasa a ser
/// la 1.ª; si no, sale.
pub fn tras_avisar(obtuvo_mutex: bool) -> Accion {
    if obtuvo_mutex {
        Accion::Primera
    } else {
        Accion::SalirSinTocar
    }
}

/// Nombres del mutex y del evento (con prefijo `Local\`). Distintos en
/// `simulado` para no chocar con la app real.
pub fn nombres(simulado: bool) -> (String, String) {
    let sufijo = if simulado { "-simulado" } else { "" };
    (
        format!(r"Local\ResLaunch-instancia{sufijo}"),
        format!(r"Local\ResLaunch-instancia-evento{sufijo}"),
    )
}

/// Lo que guarda la primera instancia: el evento con nombre (como `isize`, para
/// poder moverlo a un hilo) y el hilo que espera avisos de otras copias.
pub struct Instancia {
    evento: isize,
    saliendo: Arc<AtomicBool>,
    hilo: Mutex<Option<JoinHandle<()>>>,
}

/// Corre lo primero en `run()`. `Some(Instancia)` = seguir el arranque como
/// primera; `None` = esta copia debe salir ya.
pub fn reservar(minimizado: bool) -> Option<Instancia> {
    let (nombre_mutex, nombre_evento) = nombres(cfg!(feature = "simulado"));

    // 1) Evento primero (auto-reset, sin señal): crea o abre.
    let evento = match crear_o_abrir_evento(&nombre_evento) {
        Ok(h) => h,
        Err(Intento::AccesoDenegado) => {
            registrar!("[instancia] evento con acceso denegado: otra copia manda; esta sale");
            return None;
        }
        Err(_) => {
            registrar!(
                "[instancia] no se pudo crear el evento; se sigue sin avisar a otras copias"
            );
            HANDLE::default()
        }
    };

    // 2) Mutex: crear/abrir y probar tomarlo sin esperar.
    let (mutex, intento) = crear_mutex_y_probar(&nombre_mutex);

    match decidir(intento, minimizado) {
        Accion::Primera => Some(Instancia::nueva(evento)),
        Accion::SalirCallado => {
            registrar!("[instancia] ya hay otra copia y arrancamos con --minimized: salir callado");
            cerrar(evento);
            cerrar(mutex);
            None
        }
        Accion::SalirSinTocar => {
            cerrar(evento);
            cerrar(mutex);
            None
        }
        Accion::Avisar => avisar_y_esperar(evento, mutex),
    }
}

/// 2.ª copia normal: pide el primer plano para la 1.ª, la avisa y espera el
/// mutex. Si la 1.ª murió, se queda con él y arranca como 1.ª.
fn avisar_y_esperar(evento: HANDLE, mutex: HANDLE) -> Option<Instancia> {
    // SAFETY: handles con nombre creados arriba; `ASFW_ANY` deja que cualquier
    // proceso pase su ventana al frente (lo hará la 1.ª al recibir el aviso).
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if !evento.is_invalid() {
            let _ = SetEvent(evento);
        }
    }
    let obtuvo = !mutex.is_invalid() && espera_tomar(mutex, ESPERA_MUTEX);
    match tras_avisar(obtuvo) {
        Accion::Primera => {
            registrar!("[instancia] la copia anterior ya no está: esta arranca como primera");
            // Limpia la señal que mandamos (la 1.ª muerta no la consumió).
            if !evento.is_invalid() {
                // SAFETY: evento con nombre válido.
                unsafe {
                    let _ = ResetEvent(evento);
                }
            }
            Some(Instancia::nueva(evento))
        }
        _ => {
            registrar!("[instancia] ya hay otra copia corriendo: esta avisó y sale");
            cerrar(evento);
            cerrar(mutex);
            None
        }
    }
}

/// Crea o abre el evento con nombre (auto-reset, sin señal).
fn crear_o_abrir_evento(nombre: &str) -> Result<HANDLE, Intento> {
    let nombre_w = a_wide(nombre);
    // SAFETY: `nombre_w` termina en 0 y vive toda la llamada.
    let creado = unsafe { CreateEventW(None, false, false, PCWSTR(nombre_w.as_ptr())) };
    creado.map_err(|_| clasificar_error())
}

/// Crea o abre el mutex y prueba tomarlo sin esperar.
fn crear_mutex_y_probar(nombre: &str) -> (HANDLE, Intento) {
    let nombre_w = a_wide(nombre);
    // SAFETY: `nombre_w` termina en 0 y vive toda la llamada. `bInitialOwner`
    // en `false`: el dueño se decide con la espera de abajo.
    match unsafe { CreateMutexW(None, false, PCWSTR(nombre_w.as_ptr())) } {
        Ok(mutex) => {
            let intento = if espera_tomar(mutex, Duration::ZERO) {
                Intento::Duenos
            } else {
                Intento::Ocupado
            };
            (mutex, intento)
        }
        Err(_) => (HANDLE::default(), clasificar_error()),
    }
}

/// `true` si se toma el mutex dentro de `tiempo` (`WAIT_OBJECT_0` o
/// `WAIT_ABANDONED`, que también significa que es nuestro).
fn espera_tomar(mutex: HANDLE, tiempo: Duration) -> bool {
    let ms = tiempo.as_millis().min(u128::from(u32::MAX)) as u32;
    // SAFETY: `mutex` es un handle válido de `CreateMutexW`.
    let r = unsafe { WaitForSingleObject(mutex, ms) };
    r == WAIT_OBJECT_0 || r == WAIT_ABANDONED
}

/// Traduce `GetLastError` a `Intento` tras un fallo de creación.
fn clasificar_error() -> Intento {
    // SAFETY: lectura del último error del hilo, sin efectos.
    let codigo = unsafe { GetLastError() };
    if codigo == ERROR_ACCESS_DENIED {
        Intento::AccesoDenegado
    } else {
        registrar!("[instancia] fallo de la WinAPI (código {})", codigo.0);
        Intento::OtroFallo
    }
}

/// Cierra un handle si es válido.
fn cerrar(handle: HANDLE) {
    if !handle.is_invalid() {
        // SAFETY: handle propio y válido; se cierra una sola vez.
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
}

impl Instancia {
    fn nueva(evento: HANDLE) -> Self {
        Self {
            evento: evento.0 as isize,
            saliendo: Arc::new(AtomicBool::new(false)),
            hilo: Mutex::new(None),
        }
    }

    /// Arranca el hilo que espera avisos de otras copias y muestra la ventana.
    /// Hay que llamarlo después de `build()` (el estado de la app ya está listo).
    pub fn escuchar(&self, app: AppHandle) {
        if self.evento == 0 {
            registrar!("[instancia] sin evento: no se escucha a otras copias");
            return;
        }
        let evento = self.evento;
        let saliendo = self.saliendo.clone();
        let creado = thread::Builder::new()
            .name("reslaunch-instancia".into())
            .spawn(move || {
                let h = HANDLE(evento as *mut c_void);
                loop {
                    // SAFETY: `h` es el evento con nombre que creó `reservar`.
                    unsafe {
                        WaitForSingleObject(h, INFINITE);
                    }
                    if saliendo.load(Ordering::Relaxed) {
                        break;
                    }
                    registrar!("[instancia] otra copia pidió mostrar la ventana");
                    bandeja::mostrar_ventana(&app);
                }
            });
        match creado {
            Ok(hilo) => *self.hilo.lock().unwrap_or_else(PoisonError::into_inner) = Some(hilo),
            Err(error) => registrar!("[instancia] no se pudo crear el hilo: {error}"),
        }
    }

    /// En `RunEvent::Exit`: marca salida y despierta al hilo con la señal, sin
    /// mostrar la ventana. No cierra el mutex: Windows lo libera al morir el
    /// proceso, después de `terminar_al_salir`.
    pub fn detener(&self) {
        self.saliendo.store(true, Ordering::Relaxed);
        if self.evento != 0 {
            // SAFETY: evento con nombre válido mientras viva el proceso.
            unsafe {
                let _ = SetEvent(HANDLE(self.evento as *mut c_void));
            }
        }
        if let Some(hilo) = self
            .hilo
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            && hilo.join().is_err()
        {
            registrar!("[instancia] el hilo de instancia entró en pánico");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primera_cuando_somos_duenos() {
        assert_eq!(decidir(Intento::Duenos, false), Accion::Primera);
        assert_eq!(decidir(Intento::Duenos, true), Accion::Primera);
    }

    #[test]
    fn segunda_normal_avisa_y_oculta_sale_callada() {
        assert_eq!(decidir(Intento::Ocupado, false), Accion::Avisar);
        assert_eq!(decidir(Intento::Ocupado, true), Accion::SalirCallado);
    }

    #[test]
    fn acceso_denegado_sale_sin_tocar() {
        assert_eq!(
            decidir(Intento::AccesoDenegado, false),
            Accion::SalirSinTocar
        );
        assert_eq!(
            decidir(Intento::AccesoDenegado, true),
            Accion::SalirSinTocar
        );
    }

    #[test]
    fn otro_fallo_arranca_normal() {
        assert_eq!(decidir(Intento::OtroFallo, false), Accion::Primera);
        assert_eq!(decidir(Intento::OtroFallo, true), Accion::Primera);
    }

    #[test]
    fn primera_que_se_cierra_deja_pasar_a_la_segunda() {
        // La 2.ª esperó el mutex: si lo obtuvo, la 1.ª murió → arranca como 1.ª.
        assert_eq!(tras_avisar(true), Accion::Primera);
        // Si no lo obtuvo, la 1.ª sigue viva → sale.
        assert_eq!(tras_avisar(false), Accion::SalirSinTocar);
    }

    #[test]
    fn los_nombres_son_distintos_en_simulado_y_llevan_local() {
        let real = nombres(false);
        let simulado = nombres(true);
        assert_ne!(real, simulado);
        for (mutex, evento) in [&real, &simulado] {
            assert!(mutex.starts_with(r"Local\"));
            assert!(evento.starts_with(r"Local\"));
            assert_ne!(mutex, evento);
        }
        assert_eq!(real.0, r"Local\ResLaunch-instancia");
        assert_eq!(simulado.0, r"Local\ResLaunch-instancia-simulado");
    }
}
