//! `Pantalla` con la WinAPI (GDI).
//!
//! - Monitores: `EnumDisplayDevicesW`; solo los que están en el escritorio y
//!   no son drivers espejo. `id` = `DeviceName` (`\\.\DISPLAY1`).
//! - Modos: `EnumDisplaySettingsW`.
//! - Aplicar: primero `CDS_TEST` y después `CDS_FULLSCREEN` (temporal).
//!   **Nunca** `CDS_UPDATEREGISTRY`.
//! - Restaurar: `modo_original` con `CDS_FULLSCREEN`; si falla, se vuelve al
//!   modo del registro con `ChangeDisplaySettingsExW(dispositivo, null, …, 0)`.
//! - Volver al registro: solo ese último paso (lee el registro, no lo escribe).
//! - Nombres: "Pantalla N" por posición con `numerar_monitores` (el principal
//!   primero); el número de `DISPLAYn` no importa.
//!
//! El detalle técnico (`DISP_CHANGE_*`) va a stderr, nunca al `mensaje`.

use std::mem::size_of;

use ::windows::Win32::Graphics::Gdi::{
    CDS_FULLSCREEN, CDS_TEST, CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE,
    DISP_CHANGE_BADDUALVIEW, DISP_CHANGE_BADFLAGS, DISP_CHANGE_BADMODE, DISP_CHANGE_BADPARAM,
    DISP_CHANGE_FAILED, DISP_CHANGE_NOTUPDATED, DISP_CHANGE_RESTART, DISP_CHANGE_SUCCESSFUL,
    DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_MIRRORING_DRIVER,
    DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT,
    DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplayDevicesW,
    EnumDisplaySettingsW,
};
use ::windows::core::PCWSTR;

use super::{a_wide, desde_wide};
use crate::dominio::{ErrorApp, Modo, Monitor, numerar_monitores};
use crate::puertos::Pantalla;

/// Tope de seguridad para los bucles de enumeración.
const MAX_DISPOSITIVOS: u32 = 64;
const MAX_MODOS: u32 = 10_000;

pub struct PantallaWindows;

impl PantallaWindows {
    pub fn new() -> Self {
        Self
    }
}

impl Default for PantallaWindows {
    fn default() -> Self {
        Self::new()
    }
}

impl Pantalla for PantallaWindows {
    fn monitores(&self) -> Vec<Monitor> {
        let mut monitores = Vec::new();
        for dispositivo in dispositivos_en_escritorio() {
            let id = desde_wide(&dispositivo.DeviceName);
            let Some(actual) = leer_modo(&id, ENUM_CURRENT_SETTINGS) else {
                registrar!("[pantalla] no se pudo leer el modo actual de {id}; se omite");
                continue;
            };
            let principal = dispositivo.StateFlags.0 & DISPLAY_DEVICE_PRIMARY_DEVICE.0 != 0;
            monitores.push(Monitor {
                id,
                nombre: String::new(), // lo pone `numerar_monitores`
                principal,
                modo_actual: modo_desde_devmode(&actual),
            });
        }
        numerar_monitores(monitores)
    }

    fn modos(&self, monitor_id: &str) -> Result<Vec<Modo>, ErrorApp> {
        let mut crudos = Vec::new();
        for indice in 0..MAX_MODOS {
            let Some(dm) = leer_modo(monitor_id, ENUM_DISPLAY_SETTINGS_MODE(indice)) else {
                break;
            };
            crudos.push(ModoCrudo {
                modo: modo_desde_devmode(&dm),
                bpp: dm.dmBitsPerPel,
            });
        }
        if crudos.is_empty() {
            registrar!("[pantalla] {monitor_id} no devolvió ningún modo");
            return Err(ErrorApp::monitor_no_existe());
        }
        Ok(filtrar_modos(crudos))
    }

    fn modo_actual(&self, monitor_id: &str) -> Result<Modo, ErrorApp> {
        leer_modo(monitor_id, ENUM_CURRENT_SETTINGS)
            .map(|dm| modo_desde_devmode(&dm))
            .ok_or_else(|| {
                registrar!("[pantalla] no se pudo leer el modo actual de {monitor_id}");
                ErrorApp::monitor_no_existe()
            })
    }

    fn aplicar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
        let dm = devmode_para(modo);

        let prueba = cambiar(monitor_id, Some(&dm), CDS_TEST);
        if prueba != DISP_CHANGE_SUCCESSFUL {
            registrar!(
                "[pantalla] CDS_TEST rechazó {modo:?} en {monitor_id}: {}",
                nombre_disp_change(prueba)
            );
            return Err(traducir_disp_change(prueba));
        }

        let resultado = cambiar(monitor_id, Some(&dm), CDS_FULLSCREEN);
        if resultado != DISP_CHANGE_SUCCESSFUL {
            registrar!(
                "[pantalla] CDS_FULLSCREEN falló con {modo:?} en {monitor_id}: {}",
                nombre_disp_change(resultado)
            );
            return Err(traducir_disp_change(resultado));
        }
        Ok(())
    }

    fn restaurar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
        let dm = devmode_para(modo);
        let resultado = cambiar(monitor_id, Some(&dm), CDS_FULLSCREEN);
        if resultado == DISP_CHANGE_SUCCESSFUL {
            return Ok(());
        }
        registrar!(
            "[pantalla] no se pudo restaurar {modo:?} en {monitor_id}: {}; se intenta el modo del registro",
            nombre_disp_change(resultado)
        );
        self.volver_al_registro(monitor_id)
    }

    fn volver_al_registro(&self, monitor_id: &str) -> Result<(), ErrorApp> {
        // Devmode nulo y flags 0 = volver al modo guardado en el registro
        // (solo lo lee; no escribe nada en el registro).
        let resultado = cambiar(monitor_id, None, CDS_TYPE(0));
        if resultado == DISP_CHANGE_SUCCESSFUL {
            registrar!("[pantalla] {monitor_id} volvió al modo del registro");
            return Ok(());
        }
        registrar!(
            "[pantalla] falló el modo del registro en {monitor_id}: {}",
            nombre_disp_change(resultado)
        );
        Err(ErrorApp::fallo_restaurar())
    }
}

// ---------- WinAPI ----------

fn dispositivos_en_escritorio() -> Vec<DISPLAY_DEVICEW> {
    let mut lista = Vec::new();
    for indice in 0..MAX_DISPOSITIVOS {
        let mut dd = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: `dd` es un DISPLAY_DEVICEW válido con `cb` inicializado;
        // un dispositivo nulo enumera los adaptadores.
        let hay = unsafe { EnumDisplayDevicesW(PCWSTR::null(), indice, &mut dd, 0) };
        if !hay.as_bool() {
            break;
        }
        let flags = dd.StateFlags.0;
        let en_escritorio = flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP.0 != 0;
        let espejo = flags & DISPLAY_DEVICE_MIRRORING_DRIVER.0 != 0;
        if en_escritorio && !espejo {
            lista.push(dd);
        }
    }
    lista
}

fn leer_modo(monitor_id: &str, indice: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let nombre = a_wide(monitor_id);
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `nombre` termina en 0 y vive durante la llamada; `dm` es válido
    // con `dmSize` inicializado.
    let hay = unsafe { EnumDisplaySettingsW(PCWSTR(nombre.as_ptr()), indice, &mut dm) };
    hay.as_bool().then_some(dm)
}

fn cambiar(monitor_id: &str, dm: Option<&DEVMODEW>, flags: CDS_TYPE) -> DISP_CHANGE {
    let nombre = a_wide(monitor_id);
    // SAFETY: `nombre` termina en 0 y `dm` (si hay) es un DEVMODEW válido;
    // los dos viven durante la llamada.
    unsafe {
        ChangeDisplaySettingsExW(
            PCWSTR(nombre.as_ptr()),
            dm.map(|d| d as *const DEVMODEW),
            None,
            flags,
            None,
        )
    }
}

/// Solo ancho, alto y frecuencia: el bpp se queda como esté.
fn devmode_para(modo: &Modo) -> DEVMODEW {
    DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
        dmPelsWidth: modo.ancho,
        dmPelsHeight: modo.alto,
        dmDisplayFrequency: modo.hz,
        ..Default::default()
    }
}

fn modo_desde_devmode(dm: &DEVMODEW) -> Modo {
    Modo::new(dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency)
}

// ---------- Funciones puras (se prueban sin WinAPI) ----------

#[derive(Debug, Clone, Copy)]
struct ModoCrudo {
    modo: Modo,
    bpp: u32,
}

/// Criterio acordado: solo modos de 32 bpp (si no hay ninguno, todos) y sin
/// `hz` 0 o 1 ("frecuencia por defecto del hardware"). Los repetidos (por
/// bpp, `dmDisplayFixedOutput` u orientación) los quita el caso de uso.
fn filtrar_modos(crudos: Vec<ModoCrudo>) -> Vec<Modo> {
    let hay_32 = crudos.iter().any(|c| c.bpp == 32);
    crudos
        .into_iter()
        .filter(|c| !hay_32 || c.bpp == 32)
        .filter(|c| c.modo.hz > 1)
        .map(|c| c.modo)
        .collect()
}

/// `BADMODE` → `MODO_NO_SOPORTADO`; cualquier otro fallo → `FALLO_APLICAR_MODO`.
fn traducir_disp_change(codigo: DISP_CHANGE) -> ErrorApp {
    if codigo == DISP_CHANGE_BADMODE {
        ErrorApp::modo_no_soportado()
    } else {
        ErrorApp::fallo_aplicar_modo()
    }
}

fn nombre_disp_change(codigo: DISP_CHANGE) -> String {
    let nombre = match codigo {
        DISP_CHANGE_SUCCESSFUL => "DISP_CHANGE_SUCCESSFUL",
        DISP_CHANGE_RESTART => "DISP_CHANGE_RESTART",
        DISP_CHANGE_FAILED => "DISP_CHANGE_FAILED",
        DISP_CHANGE_BADMODE => "DISP_CHANGE_BADMODE",
        DISP_CHANGE_NOTUPDATED => "DISP_CHANGE_NOTUPDATED",
        DISP_CHANGE_BADFLAGS => "DISP_CHANGE_BADFLAGS",
        DISP_CHANGE_BADPARAM => "DISP_CHANGE_BADPARAM",
        DISP_CHANGE_BADDUALVIEW => "DISP_CHANGE_BADDUALVIEW",
        _ => "DISP_CHANGE desconocido",
    };
    format!("{nombre} ({})", codigo.0)
}

#[cfg(test)]
mod tests {
    //! Solo funciones puras: ningún test llama a la WinAPI.
    use super::*;

    #[test]
    fn filtra_32_bpp_y_hz_por_defecto() {
        let c = |ancho, alto, hz, bpp| ModoCrudo {
            modo: Modo::new(ancho, alto, hz),
            bpp,
        };
        let modos = filtrar_modos(vec![
            c(1920, 1080, 60, 32),
            c(1920, 1080, 60, 16),
            c(1024, 768, 60, 8),
            c(1440, 1080, 60, 32),
            c(1280, 720, 1, 32),
            c(1280, 720, 0, 32),
        ]);
        assert_eq!(
            modos,
            vec![Modo::new(1920, 1080, 60), Modo::new(1440, 1080, 60)]
        );
    }

    #[test]
    fn sin_32_bpp_se_usan_todos() {
        let modos = filtrar_modos(vec![ModoCrudo {
            modo: Modo::new(1024, 768, 60),
            bpp: 16,
        }]);
        assert_eq!(modos, vec![Modo::new(1024, 768, 60)]);
    }

    #[test]
    fn traduce_disp_change_a_codigos_del_contrato() {
        assert!(traducir_disp_change(DISP_CHANGE_BADMODE).es(ErrorApp::MODO_NO_SOPORTADO));
        for codigo in [
            DISP_CHANGE_RESTART,
            DISP_CHANGE_FAILED,
            DISP_CHANGE_NOTUPDATED,
            DISP_CHANGE_BADFLAGS,
            DISP_CHANGE_BADPARAM,
            DISP_CHANGE_BADDUALVIEW,
        ] {
            let error = traducir_disp_change(codigo);
            assert!(error.es(ErrorApp::FALLO_APLICAR_MODO));
            assert!(!error.mensaje.contains("DISP_CHANGE"));
        }
        assert!(nombre_disp_change(DISP_CHANGE_BADMODE).contains("BADMODE"));
    }
}
