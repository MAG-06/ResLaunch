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
//! - Modelo (EDID): una vez por `monitores()`, `QueryDisplayConfig`
//!   (`QDC_ONLY_ACTIVE_PATHS`) y, por cada path, `DisplayConfigGetDeviceInfo`
//!   para el `viewGdiDeviceName` del source y el `monitorFriendlyDeviceName`
//!   del target. Se empareja por `DeviceName`. Clonados (un source con varios
//!   targets): los modelos distintos unidos con " / ". Si Windows no da el
//!   nombre (vacío, no viene del EDID o falla) → `None` y una línea al log
//!   (solo la primera vez por monitor).
//!
//! El detalle técnico (`DISP_CHANGE_*`) va a stderr, nunca al `mensaje`.

use std::collections::HashSet;
use std::mem::size_of;
use std::sync::{Mutex, PoisonError};

use ::windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use ::windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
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
/// Reintentos de `QueryDisplayConfig` si la topología cambia entre llamadas.
const INTENTOS_TOPOLOGIA: u32 = 3;

/// `(viewGdiDeviceName del source, modelo del target)` de un path activo.
type PathModelo = (String, Option<String>);

pub struct PantallaWindows {
    /// `DeviceName` de los monitores ya avisados como "sin modelo" (el aviso
    /// sale una sola vez por monitor).
    sin_modelo_avisados: Mutex<HashSet<String>>,
}

impl PantallaWindows {
    pub fn new() -> Self {
        Self {
            sin_modelo_avisados: Mutex::new(HashSet::new()),
        }
    }
}

impl Default for PantallaWindows {
    fn default() -> Self {
        Self::new()
    }
}

impl Pantalla for PantallaWindows {
    fn monitores(&self) -> Vec<Monitor> {
        let paths = modelos_de_paths();
        let mut monitores = Vec::new();
        for dispositivo in dispositivos_en_escritorio() {
            let id = desde_wide(&dispositivo.DeviceName);
            let Some(actual) = leer_modo(&id, ENUM_CURRENT_SETTINGS) else {
                registrar!("[pantalla] no se pudo leer el modo actual de {id}; se omite");
                continue;
            };
            let principal = dispositivo.StateFlags.0 & DISPLAY_DEVICE_PRIMARY_DEVICE.0 != 0;
            let modelo = modelo_para(&paths, &id);
            if modelo.is_none() && primera_vez(&self.sin_modelo_avisados, &id) {
                registrar!("[pantalla] {id} sin modelo (Windows no da el nombre del EDID)");
            }
            monitores.push(Monitor {
                id,
                nombre: String::new(), // lo pone `numerar_monitores`
                principal,
                modo_actual: modo_desde_devmode(&actual),
                modelo,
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

/// Los paths activos con su `DeviceName` y su modelo. Si algo falla, lista
/// vacía (o sin ese path) y línea al log: los monitores salen sin modelo.
fn modelos_de_paths() -> Vec<PathModelo> {
    let Some(paths) = paths_activos() else {
        return Vec::new();
    };
    paths
        .iter()
        .filter_map(|path| {
            let gdi = nombre_source(path)?;
            let modelo = modelo_target(path, &gdi);
            Some((gdi, modelo))
        })
        .collect()
}

/// `QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS)`, con reintentos si la
/// topología cambia entre `GetDisplayConfigBufferSizes` y la consulta.
fn paths_activos() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    for _ in 0..INTENTOS_TOPOLOGIA {
        let mut n_paths = 0u32;
        let mut n_modos = 0u32;
        // SAFETY: solo escribe los dos contadores locales.
        let tamanos = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modos)
        };
        if tamanos != ERROR_SUCCESS {
            registrar!(
                "[pantalla] GetDisplayConfigBufferSizes falló ({}); sin modelos",
                tamanos.0
            );
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
        let mut modos = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modos as usize];
        // SAFETY: los buffers tienen exactamente `n_paths` y `n_modos`
        // elementos y viven durante la llamada, que actualiza los contadores.
        let resultado = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut n_paths,
                paths.as_mut_ptr(),
                &mut n_modos,
                modos.as_mut_ptr(),
                None,
            )
        };
        if resultado == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if resultado != ERROR_SUCCESS {
            registrar!(
                "[pantalla] QueryDisplayConfig falló ({}); sin modelos",
                resultado.0
            );
            return None;
        }
        paths.truncate(n_paths as usize);
        return Some(paths);
    }
    registrar!("[pantalla] la topología cambió {INTENTOS_TOPOLOGIA} veces seguidas; sin modelos");
    None
}

/// `viewGdiDeviceName` del source del path (`\\.\DISPLAY1`).
fn nombre_source(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: `source` es un paquete válido con `header.size` y `type` puestos.
    let resultado = unsafe { DisplayConfigGetDeviceInfo(&mut source.header) };
    if resultado != 0 {
        registrar!("[pantalla] no se pudo leer el source de un path ({resultado})");
        return None;
    }
    Some(desde_wide(&source.viewGdiDeviceName))
}

/// Modelo del target del path, ya limpio (`None` si no hay).
fn modelo_target(path: &DISPLAYCONFIG_PATH_INFO, gdi: &str) -> Option<String> {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: `target` es un paquete válido con `header.size` y `type` puestos.
    let resultado = unsafe { DisplayConfigGetDeviceInfo(&mut target.header) };
    if resultado != 0 {
        registrar!("[pantalla] no se pudo leer el monitor de {gdi} ({resultado})");
        return None;
    }
    // SAFETY: unión de C; `value` es el `u32` con todos los bits y cualquier
    // valor es válido. El bit 0 es `friendlyNameFromEdid`.
    let bits = unsafe { target.flags.Anonymous.value };
    limpiar_modelo(
        &desde_wide(&target.monitorFriendlyDeviceName),
        bits & 1 != 0,
    )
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

/// Criterio: solo modos de 32 bpp (si no hay ninguno, todos) y sin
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

/// `true` solo la primera vez que se pregunta por `id` (lo anota).
fn primera_vez(avisados: &Mutex<HashSet<String>>, id: &str) -> bool {
    let mut avisados = avisados.lock().unwrap_or_else(PoisonError::into_inner);
    !avisados.contains(id) && avisados.insert(id.to_string())
}

/// Nombre del EDID → modelo: corta en el primer `\0` y quita espacios. Vacío,
/// solo espacios o un nombre que no viene del EDID (`friendlyNameFromEdid`
/// apagado, p. ej. "Monitor PnP genérico") → `None`.
fn limpiar_modelo(crudo: &str, desde_edid: bool) -> Option<String> {
    if !desde_edid {
        return None;
    }
    let hasta_cero = crudo.split('\0').next().unwrap_or_default();
    let limpio = hasta_cero.trim();
    (!limpio.is_empty()).then(|| limpio.to_string())
}

/// Modelo del monitor `device_name` (sin importar mayúsculas). Si varios
/// paths comparten el source (monitores clonados), une los modelos distintos
/// en el orden de los paths con " / ". Sin coincidencia o sin nombres → `None`.
fn modelo_para(paths: &[PathModelo], device_name: &str) -> Option<String> {
    let mut modelos: Vec<&str> = Vec::new();
    for (gdi, modelo) in paths {
        if let Some(modelo) = modelo.as_deref()
            && gdi.eq_ignore_ascii_case(device_name)
            && !modelos.contains(&modelo)
        {
            modelos.push(modelo);
        }
    }
    (!modelos.is_empty()).then(|| modelos.join(" / "))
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

    fn path(gdi: &str, modelo: Option<&str>) -> PathModelo {
        (gdi.to_string(), modelo.map(str::to_string))
    }

    #[test]
    fn limpiar_modelo_quita_espacios_y_lo_que_va_tras_el_cero() {
        assert_eq!(
            limpiar_modelo("AOC 24G2", true).as_deref(),
            Some("AOC 24G2")
        );
        assert_eq!(
            limpiar_modelo("  ASUS VG248  ", true).as_deref(),
            Some("ASUS VG248")
        );
        assert_eq!(
            limpiar_modelo("LG TV\0basura", true).as_deref(),
            Some("LG TV")
        );
        // Buffer real de 64 u16 terminado en 0 y con basura después.
        let mut buffer = [b'X' as u16; 64];
        let wide: Vec<u16> = "AOC 24G2".encode_utf16().collect();
        buffer[..wide.len()].copy_from_slice(&wide);
        buffer[wide.len()] = 0;
        assert_eq!(
            limpiar_modelo(&desde_wide(&buffer), true).as_deref(),
            Some("AOC 24G2")
        );
    }

    #[test]
    fn primera_vez_solo_una_vez_por_device_name() {
        let avisados = Mutex::new(HashSet::new());
        assert!(primera_vez(&avisados, r"\\.\DISPLAY1"));
        assert!(!primera_vez(&avisados, r"\\.\DISPLAY1"));
        assert!(primera_vez(&avisados, r"\\.\DISPLAY2"));
        assert!(!primera_vez(&avisados, r"\\.\DISPLAY2"));
        assert!(!primera_vez(&avisados, r"\\.\DISPLAY1"));
    }

    #[test]
    fn limpiar_modelo_vacio_o_solo_espacios_es_none() {
        for crudo in ["", "   ", "\t \t", "\0AOC", "  \0AOC"] {
            assert_eq!(limpiar_modelo(crudo, true), None, "{crudo:?}");
        }
    }

    #[test]
    fn limpiar_modelo_que_no_viene_del_edid_es_none() {
        assert_eq!(limpiar_modelo("Monitor PnP genérico", false), None);
    }

    #[test]
    fn modelo_para_empareja_por_device_name() {
        let paths = vec![
            path(r"\\.\DISPLAY1", Some("ASUS VG248")),
            path(r"\\.\DISPLAY2", Some("AOC 24G2")),
        ];
        assert_eq!(
            modelo_para(&paths, r"\\.\DISPLAY2").as_deref(),
            Some("AOC 24G2")
        );
        assert_eq!(
            modelo_para(&paths, r"\\.\display1").as_deref(),
            Some("ASUS VG248")
        );
    }

    #[test]
    fn modelo_para_sin_coincidencia_o_sin_nombre_es_none() {
        let paths = vec![
            path(r"\\.\DISPLAY1", Some("ASUS VG248")),
            path(r"\\.\DISPLAY2", None),
        ];
        assert_eq!(modelo_para(&paths, r"\\.\DISPLAY3"), None);
        assert_eq!(modelo_para(&paths, r"\\.\DISPLAY2"), None);
        assert_eq!(modelo_para(&[], r"\\.\DISPLAY1"), None);
        // DISPLAY1 no se confunde con DISPLAY10.
        assert_eq!(
            modelo_para(&[path(r"\\.\DISPLAY10", Some("X"))], r"\\.\DISPLAY1"),
            None
        );
    }

    #[test]
    fn modelo_para_clonados_une_los_distintos_en_orden() {
        let paths = vec![
            path(r"\\.\DISPLAY1", Some("AOC 24G2")),
            path(r"\\.\DISPLAY2", Some("OTRO")),
            path(r"\\.\DISPLAY1", None),
            path(r"\\.\DISPLAY1", Some("LG TV")),
            path(r"\\.\DISPLAY1", Some("AOC 24G2")),
        ];
        assert_eq!(
            modelo_para(&paths, r"\\.\DISPLAY1").as_deref(),
            Some("AOC 24G2 / LG TV")
        );
        let sin_nombres = vec![path(r"\\.\DISPLAY1", None), path(r"\\.\DISPLAY1", None)];
        assert_eq!(modelo_para(&sin_nombres, r"\\.\DISPLAY1"), None);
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
