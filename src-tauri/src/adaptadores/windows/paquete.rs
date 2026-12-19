//! Detección del paquete (MSIX) y carpeta de datos propia del paquete
//! (`LocalState`). Aquí solo se **lee** el estado del proceso; nada escribe.
//!
//! No conoce Tauri: `lib.rs` resuelve la ruta normal (`app_data_dir()`) y la
//! pasa; este módulo decide la carpeta final.
//!
//! - [`hay_paquete`]: una sola llamada a `GetCurrentPackageFullName`.
//!   `APPMODEL_ERROR_NO_PACKAGE` = versión normal; cualquier otro código de
//!   fallo también se trata como normal (y se registra).
//! - [`carpeta_datos`]: normal = la ruta que recibe, sin cambios; empaquetada =
//!   `LocalState` por WinRT, con respaldo `GetCurrentPackageFamilyName` +
//!   `%LOCALAPPDATA%`. Estando empaquetada **nunca** cae a la ruta normal: si
//!   no hay LocalState, devuelve error y la app no abre (al registro). La
//!   decisión en sí es [`elegir_carpeta`], pura y con tests.
//! - Las llamadas WinRT van en un hilo propio y corto en **MTA** ([`en_mta`]),
//!   porque el hilo principal lo necesita en STA para Tauri. `en_mta` es la
//!   única función auxiliar para eso; la reutilizan los demás módulos WinRT.
//!
//! La WinAPI/WinRT no se prueba; solo la función pura [`elegir_carpeta`].

use std::error::Error;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{
    APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS,
};
use windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, GetCurrentPackageFullName,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::PWSTR;

use super::desde_wide;

/// ¿Corre dentro de un paquete MSIX? Una sola llamada; cualquier código que no
/// sea `APPMODEL_ERROR_NO_PACKAGE` se trata como "normal" y se registra.
pub fn hay_paquete() -> bool {
    let mut largo: u32 = 0;
    // SAFETY: con buffer nulo y largo 0, la API solo devuelve el código y el
    // tamaño que haría falta; no escribe nada.
    let codigo = unsafe { GetCurrentPackageFullName(&mut largo, None) };
    let empaquetada = if codigo == APPMODEL_ERROR_NO_PACKAGE {
        false
    } else if codigo == ERROR_SUCCESS || codigo == ERROR_INSUFFICIENT_BUFFER {
        true
    } else {
        registrar!(
            "[paquete] GetCurrentPackageFullName dio un código inesperado ({}); se trata como normal",
            codigo.0
        );
        false
    };
    registrar!(
        "[paquete] empaquetada: {}",
        if empaquetada { "sí" } else { "no" }
    );
    empaquetada
}

/// Carpeta de datos según si hay paquete. Normal: `ruta_normal` tal cual.
/// Empaquetada: `LocalState` (WinRT; si falla, familia + `%LOCALAPPDATA%`).
/// Error solo estando empaquetada y sin poder resolver `LocalState` (la app no
/// abre; queda en el registro).
pub fn carpeta_datos(empaquetada: bool, ruta_normal: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let (winrt, respaldo) = if empaquetada {
        let winrt = local_state_winrt();
        if winrt.is_some() {
            registrar!("[paquete] carpeta de datos: LocalState (WinRT)");
        }
        let respaldo = if winrt.is_none() {
            let respaldo = local_state_respaldo();
            if respaldo.is_some() {
                registrar!("[paquete] carpeta de datos: LocalState (familia + LocalAppData)");
            }
            respaldo
        } else {
            None
        };
        (winrt, respaldo)
    } else {
        (None, None)
    };
    elegir_carpeta(empaquetada, ruta_normal, winrt, respaldo).ok_or_else(|| {
        registrar!("[paquete] empaquetada pero no se pudo resolver LocalState: la app no abre");
        "no se pudo resolver LocalState del paquete".into()
    })
}

/// Decisión pura: normal → la ruta que recibe; empaquetada → `winrt`, o
/// `respaldo` si WinRT falló; si fallan las dos, `None` (la app no abre, y
/// nunca cae a la ruta normal).
fn elegir_carpeta(
    empaquetada: bool,
    ruta_normal: &Path,
    winrt: Option<PathBuf>,
    respaldo: Option<PathBuf>,
) -> Option<PathBuf> {
    if !empaquetada {
        return Some(ruta_normal.to_path_buf());
    }
    winrt.or(respaldo)
}

/// `LocalState` por WinRT (`ApplicationData.Current.LocalFolder.Path`), en un
/// hilo MTA. `None` si falla o viene vacío.
fn local_state_winrt() -> Option<PathBuf> {
    let resultado = en_mta(|| {
        use windows::Storage::ApplicationData;
        ApplicationData::Current()
            .and_then(|datos| datos.LocalFolder())
            .and_then(|carpeta| carpeta.Path())
            .map(|ruta| ruta.to_string())
    })?;
    match resultado {
        Ok(texto) if !texto.is_empty() => Some(PathBuf::from(texto)),
        Ok(_) => None,
        Err(error) => {
            registrar!(
                "[paquete] WinRT LocalFolder falló (HRESULT {:#010x})",
                error.code().0
            );
            None
        }
    }
}

/// Respaldo sin WinRT: `%LOCALAPPDATA%\Packages\<familia>\LocalState`, con la
/// familia del paquete (`GetCurrentPackageFamilyName`).
fn local_state_respaldo() -> Option<PathBuf> {
    let familia = familia_paquete()?;
    let local = std::env::var_os("LOCALAPPDATA")?;
    let mut ruta = PathBuf::from(local);
    ruta.push("Packages");
    ruta.push(familia);
    ruta.push("LocalState");
    Some(ruta)
}

/// Nombre de familia del paquete (p. ej. `com.reslaunch.app_xxxx`). `None` si
/// la API falla.
fn familia_paquete() -> Option<String> {
    let mut largo: u32 = 0;
    // 1.ª llamada: tamaño en unidades UTF-16 (con NUL).
    // SAFETY: buffer nulo con largo 0 solo mide; no escribe.
    let codigo = unsafe { GetCurrentPackageFamilyName(&mut largo, None) };
    if codigo != ERROR_INSUFFICIENT_BUFFER || largo == 0 {
        registrar!(
            "[paquete] GetCurrentPackageFamilyName (medir) dio {}",
            codigo.0
        );
        return None;
    }
    let mut buffer = vec![0u16; largo as usize];
    // SAFETY: `buffer` tiene `largo` unidades; la API escribe hasta ahí.
    let codigo =
        unsafe { GetCurrentPackageFamilyName(&mut largo, Some(PWSTR(buffer.as_mut_ptr()))) };
    if codigo != ERROR_SUCCESS {
        registrar!(
            "[paquete] GetCurrentPackageFamilyName (leer) dio {}",
            codigo.0
        );
        return None;
    }
    Some(desde_wide(&buffer))
}

/// Corre `f` en un hilo propio y corto inicializado en **MTA**, y espera su
/// resultado. Única función para llamar a WinRT fuera del hilo principal (que
/// Tauri necesita en STA). `None` si el hilo no se pudo crear o entró en
/// pánico.
pub(super) fn en_mta<T, F>(f: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let creado = std::thread::Builder::new()
        .name("reslaunch-winrt".into())
        .spawn(move || {
            // SAFETY: inicializa COM en MTA para este hilo; se equilibra abajo
            // solo si la inicialización fue exitosa.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let resultado = f();
            if hr.is_ok() {
                // SAFETY: equilibra el `CoInitializeEx` exitoso de este hilo.
                unsafe { CoUninitialize() };
            }
            resultado
        });
    match creado {
        Ok(hilo) => match hilo.join() {
            Ok(valor) => Some(valor),
            Err(_) => {
                registrar!("[paquete] el hilo WinRT entró en pánico");
                None
            }
        },
        Err(error) => {
            registrar!("[paquete] no se pudo crear el hilo WinRT: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_usa_la_ruta_que_recibe() {
        let normal = Path::new(r"C:\Users\x\AppData\Roaming\com.reslaunch.app");
        // Da igual lo que pase en winrt/respaldo: normal usa su ruta.
        assert_eq!(
            elegir_carpeta(false, normal, None, None).as_deref(),
            Some(normal)
        );
        assert_eq!(
            elegir_carpeta(false, normal, Some(PathBuf::from(r"C:\otra")), None).as_deref(),
            Some(normal)
        );
    }

    #[test]
    fn empaquetada_usa_winrt_y_si_no_el_respaldo() {
        let normal = Path::new(r"C:\normal");
        let winrt = PathBuf::from(r"C:\ls-winrt");
        let respaldo = PathBuf::from(r"C:\ls-respaldo");

        // WinRT disponible: gana WinRT.
        assert_eq!(
            elegir_carpeta(true, normal, Some(winrt.clone()), Some(respaldo.clone())),
            Some(winrt)
        );
        // Falla WinRT: cae al respaldo.
        assert_eq!(
            elegir_carpeta(true, normal, None, Some(respaldo.clone())),
            Some(respaldo)
        );
    }

    #[test]
    fn empaquetada_sin_ninguna_es_error_y_nunca_la_normal() {
        let normal = Path::new(r"C:\normal");
        let elegida = elegir_carpeta(true, normal, None, None);
        assert_eq!(elegida, None, "las dos fallan → error");
        assert_ne!(elegida.as_deref(), Some(normal), "nunca la ruta normal");
    }
}
