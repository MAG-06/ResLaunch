//! `Ventanas` real con la WinAPI.
//!
//! - `EnumWindows` recorre las ventanas top-level. Se conservan las visibles,
//!   con título, que no son de herramienta (`WS_EX_TOOLWINDOW`) ni están
//!   ocultas por el compositor (`DWMWA_CLOAKED`, típico de apps UWP
//!   suspendidas), y que no son de ResLaunch.
//! - El nombre del proceso se saca **sin abrirlo**: una sola foto
//!   `CreateToolhelp32Snapshot` arma un mapa `pid → nombre.exe`.
//! - Los títulos pueden traer datos personales: **no** se escriben en el
//!   registro técnico.
//!
//! Solo se prueban las funciones puras; la WinAPI no.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use super::desde_wide;
use crate::dominio::{Ventana, ordenar_sin_repetidas};
use crate::puertos::Ventanas;

/// Tope de seguridad para la foto de procesos.
const MAX_PROCESOS: usize = 100_000;

#[derive(Default)]
pub struct VentanasWindows;

impl VentanasWindows {
    pub fn new() -> Self {
        Self
    }
}

impl Ventanas for VentanasWindows {
    fn listar(&self) -> Vec<Ventana> {
        let mut colector = Colector {
            mapa: mapa_pid_exe(),
            // SAFETY: GetCurrentProcessId no tiene parámetros ni falla.
            propio: unsafe { GetCurrentProcessId() },
            ventanas: Vec::new(),
        };
        let lparam = LPARAM(&mut colector as *mut Colector as isize);
        // SAFETY: `callback` es válido durante toda la enumeración y `lparam`
        // apunta a `colector`, vivo hasta después de `EnumWindows`.
        if let Err(error) = unsafe { EnumWindows(Some(callback), lparam) } {
            registrar!("[ventanas] EnumWindows falló: {error}");
        }
        ordenar_sin_repetidas(colector.ventanas)
    }
}

/// Lo que junta la enumeración.
struct Colector {
    mapa: HashMap<u32, String>,
    propio: u32,
    ventanas: Vec<Ventana>,
}

/// `true` si una ventana con estos datos se conserva. Pura (sin WinAPI).
fn conservar(
    visible: bool,
    titulo: &str,
    es_herramienta: bool,
    cloaked: bool,
    propia: bool,
) -> bool {
    visible && !titulo.trim().is_empty() && !es_herramienta && !cloaked && !propia
}

unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` lo pusimos nosotros apuntando a un `Colector` vivo.
    let colector = unsafe { &mut *(lparam.0 as *mut Colector) };

    // SAFETY: `hwnd` lo da la enumeración; estas llamadas solo lo consultan.
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let titulo = unsafe { titulo_de(hwnd) };
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    let es_herramienta = exstyle & WS_EX_TOOLWINDOW.0 != 0;
    let cloaked = esta_cloaked(hwnd);

    let mut pid = 0u32;
    // SAFETY: escribe el pid en `pid`.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let propia = pid == colector.propio;

    if conservar(visible, &titulo, es_herramienta, cloaked, propia) {
        let proceso = colector.mapa.get(&pid).cloned().unwrap_or_default();
        colector.ventanas.push(Ventana { titulo, proceso });
    }
    BOOL(1) // seguir enumerando
}

/// Título de la ventana (vacío si no tiene o falla).
///
/// # Safety
/// `hwnd` tiene que ser una ventana válida.
unsafe fn titulo_de(hwnd: HWND) -> String {
    let largo = unsafe { GetWindowTextLengthW(hwnd) };
    if largo <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; largo as usize + 1];
    let escritos = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if escritos <= 0 {
        return String::new();
    }
    desde_wide(&buffer)
}

/// `true` si la ventana está oculta por el compositor (DWM). Ante cualquier
/// fallo, `false` (no se descarta).
fn esta_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: escribe un u32 en `cloaked`; el tamaño coincide.
    let resultado = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    resultado.is_ok() && cloaked != 0
}

/// Mapa `pid → nombre.exe` de una sola foto de procesos. Sin abrir procesos.
fn mapa_pid_exe() -> HashMap<u32, String> {
    let mut mapa = HashMap::new();
    // SAFETY: devuelve un handle que se cierra abajo.
    let foto = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(foto) => foto,
        Err(error) => {
            registrar!("[ventanas] la foto de procesos falló: {error}");
            return mapa;
        }
    };
    let mut entrada = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `foto` es válido y `entrada` tiene `dwSize` puesto.
    let mut paso = unsafe { Process32FirstW(foto, &mut entrada) };
    while paso.is_ok() {
        mapa.insert(entrada.th32ProcessID, desde_wide(&entrada.szExeFile));
        if mapa.len() >= MAX_PROCESOS {
            registrar!("[ventanas] la foto de procesos se cortó en {MAX_PROCESOS}");
            break;
        }
        // SAFETY: igual que arriba; avanza a la siguiente entrada.
        paso = unsafe { Process32NextW(foto, &mut entrada) };
    }
    if let Err(error) = paso
        && error.code() != ERROR_NO_MORE_FILES.to_hresult()
    {
        registrar!("[ventanas] la foto de procesos se cortó: {error}");
    }
    // SAFETY: `foto` es nuestro y no se usa después.
    unsafe {
        let _ = CloseHandle(foto);
    }
    mapa
}

#[cfg(test)]
mod tests {
    //! Solo la función pura `conservar`; la WinAPI no se prueba.
    use super::*;

    #[test]
    fn conserva_solo_las_visibles_con_titulo_no_herramienta_no_cloaked_ajenas() {
        assert!(conservar(true, "Bloc de notas", false, false, false));
        // Invisible, sin título, de herramienta, cloaked o propia: fuera.
        assert!(!conservar(false, "x", false, false, false));
        assert!(!conservar(true, "   ", false, false, false));
        assert!(!conservar(true, "x", true, false, false));
        assert!(!conservar(true, "x", false, true, false));
        assert!(!conservar(true, "x", false, false, true));
    }
}
