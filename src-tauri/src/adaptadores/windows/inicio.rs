//! `Inicio` con el registro de Windows (solo `HKCU`, nunca `HKLM` ni admin).
//!
//! - Lee/escribe/borra el valor `ResLaunch` de
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`REG_SZ`).
//! - Lee —nunca escribe— el valor `ResLaunch` de `...\Explorer\StartupApproved\Run`
//!   (`REG_BINARY`) para saber si el usuario lo apagó en el Administrador de
//!   tareas.
//! - "La clave o el valor no existe" no es error (es `desactivado`); cualquier
//!   otro fallo es `FALLO_INICIO`. El detalle va a stderr con `registrar!`.
//!
//! Ningún test llama a la WinAPI: la lógica de decisión está en el dominio
//! (funciones puras) y se prueba con el adaptador simulado.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_EXPAND_SZ, REG_SAM_FLAGS,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::core::PCWSTR;

use super::{a_wide, desde_wide};
use crate::dominio::{
    Aprobacion, ErrorApp, EstadoInicio, NOMBRE_ENTRADA, aprobacion_de_bytes, comando_run,
    comando_run_cabe, derivar_estado, es_nuestra_entrada,
};
use crate::puertos::Inicio;

/// Dónde vive la entrada de inicio.
const RUTA_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Dónde Windows guarda si el usuario la apagó (solo lectura).
const RUTA_APROBADO: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[derive(Default)]
pub struct InicioWindows;

impl InicioWindows {
    pub fn new() -> Self {
        Self
    }
}

impl Inicio for InicioWindows {
    fn estado(&self) -> Result<EstadoInicio, ErrorApp> {
        let exe = exe_actual()?;
        let es_nuestra = entrada_es_nuestra(&exe)?;
        let apagada = esta_apagada()?;
        Ok(derivar_estado(es_nuestra, apagada))
    }

    fn poner(&self, activo: bool) -> Result<(), ErrorApp> {
        if activo {
            let exe = exe_actual()?;
            let comando = comando_run(&exe);
            if !comando_run_cabe(&comando) {
                registrar!(
                    "[inicio] el comando de Run pasa de 260 caracteres ({}): no se escribe",
                    comando.chars().count()
                );
                return Err(ErrorApp::fallo_inicio());
            }
            escribir_entrada(&comando)
        } else {
            borrar_entrada()
        }
    }
}

/// Ruta de este `.exe` como texto. Error: `FALLO_INICIO`.
fn exe_actual() -> Result<String, ErrorApp> {
    match std::env::current_exe() {
        Ok(ruta) => Ok(ruta.to_string_lossy().into_owned()),
        Err(error) => {
            registrar!("[inicio] no se pudo obtener la ruta del .exe: {error}");
            Err(ErrorApp::fallo_inicio())
        }
    }
}

/// ¿La entrada de `Run` apunta a `exe` con `--minimized`? Ausente o de otro
/// tipo = no. Error: `FALLO_INICIO`.
fn entrada_es_nuestra(exe: &str) -> Result<bool, ErrorApp> {
    let Some(clave) = abrir(RUTA_RUN, KEY_READ)? else {
        return Ok(false); // ni siquiera existe la clave Run
    };
    let Some((tipo, datos)) = leer_valor(&clave, NOMBRE_ENTRADA)? else {
        return Ok(false); // no hay valor ResLaunch
    };
    if tipo != REG_SZ && tipo != REG_EXPAND_SZ {
        registrar!(
            "[inicio] la entrada de Run no es texto (tipo {}): desactivado",
            tipo.0
        );
        return Ok(false);
    }
    Ok(es_nuestra_entrada(&bytes_a_texto(&datos), exe))
}

/// ¿El usuario apagó la entrada en el Administrador de tareas? Ausente = no.
/// Error: `FALLO_INICIO`.
fn esta_apagada() -> Result<bool, ErrorApp> {
    let Some(clave) = abrir(RUTA_APROBADO, KEY_READ)? else {
        return Ok(false);
    };
    let Some((tipo, datos)) = leer_valor(&clave, NOMBRE_ENTRADA)? else {
        return Ok(false);
    };
    let aprobacion = if tipo == REG_BINARY {
        aprobacion_de_bytes(&datos)
    } else {
        Aprobacion::Desconocida
    };
    if aprobacion == Aprobacion::Desconocida {
        registrar!(
            "[inicio] StartupApproved con formato desconocido (tipo {}, {} bytes): no se bloquea",
            tipo.0,
            datos.len()
        );
    }
    Ok(aprobacion.apagada())
}

/// Escribe (o reemplaza) el valor `ResLaunch` de `Run` como `REG_SZ`.
fn escribir_entrada(comando: &str) -> Result<(), ErrorApp> {
    let Some(clave) = abrir(RUTA_RUN, KEY_SET_VALUE)? else {
        registrar!("[inicio] no existe la clave Run para escribir");
        return Err(ErrorApp::fallo_inicio());
    };
    let nombre = a_wide(NOMBRE_ENTRADA);
    let datos = texto_a_bytes(comando);
    let estado = unsafe {
        RegSetValueExW(
            clave.0,
            PCWSTR(nombre.as_ptr()),
            Some(0),
            REG_SZ,
            Some(&datos),
        )
    };
    if estado == ERROR_SUCCESS {
        registrar!("[inicio] entrada de Run escrita");
        Ok(())
    } else {
        registrar!(
            "[inicio] no se pudo escribir la entrada de Run (código {})",
            estado.0
        );
        Err(ErrorApp::fallo_inicio())
    }
}

/// Borra el valor `ResLaunch` de `Run`. Si no estaba, no es error.
fn borrar_entrada() -> Result<(), ErrorApp> {
    let Some(clave) = abrir(RUTA_RUN, KEY_SET_VALUE)? else {
        return Ok(()); // sin clave Run no hay nada que borrar
    };
    let nombre = a_wide(NOMBRE_ENTRADA);
    let estado = unsafe { RegDeleteValueW(clave.0, PCWSTR(nombre.as_ptr())) };
    if estado == ERROR_SUCCESS || estado == ERROR_FILE_NOT_FOUND {
        registrar!("[inicio] entrada de Run borrada (o no estaba)");
        Ok(())
    } else {
        registrar!(
            "[inicio] no se pudo borrar la entrada de Run (código {})",
            estado.0
        );
        Err(ErrorApp::fallo_inicio())
    }
}

/// Abre una subclave de `HKCU`. `Ok(None)` si no existe; `FALLO_INICIO` ante
/// cualquier otro fallo.
fn abrir(ruta: &str, permiso: REG_SAM_FLAGS) -> Result<Option<Clave>, ErrorApp> {
    let ruta_w = a_wide(ruta);
    let mut hkey = HKEY::default();
    let estado = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(ruta_w.as_ptr()),
            Some(0),
            permiso,
            &mut hkey,
        )
    };
    if estado == ERROR_SUCCESS {
        Ok(Some(Clave(hkey)))
    } else if estado == ERROR_FILE_NOT_FOUND {
        Ok(None)
    } else {
        registrar!("[inicio] no se pudo abrir «{ruta}» (código {})", estado.0);
        Err(ErrorApp::fallo_inicio())
    }
}

/// Lee un valor: `Ok(None)` si no existe; `Ok(Some((tipo, bytes)))` si sí.
/// `FALLO_INICIO` ante cualquier otro fallo.
fn leer_valor(clave: &Clave, nombre: &str) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, ErrorApp> {
    let nombre_w = a_wide(nombre);
    let mut tipo = REG_VALUE_TYPE::default();
    let mut tam: u32 = 0;

    // 1ª llamada: tipo y tamaño en bytes.
    let estado = unsafe {
        RegQueryValueExW(
            clave.0,
            PCWSTR(nombre_w.as_ptr()),
            None,
            Some(&mut tipo),
            None,
            Some(&mut tam),
        )
    };
    if estado == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if estado != ERROR_SUCCESS {
        registrar!("[inicio] no se pudo medir «{nombre}» (código {})", estado.0);
        return Err(ErrorApp::fallo_inicio());
    }

    // 2ª llamada: los bytes.
    let mut datos = vec![0u8; tam as usize];
    let estado = unsafe {
        RegQueryValueExW(
            clave.0,
            PCWSTR(nombre_w.as_ptr()),
            None,
            Some(&mut tipo),
            Some(datos.as_mut_ptr()),
            Some(&mut tam),
        )
    };
    if estado == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if estado != ERROR_SUCCESS {
        registrar!("[inicio] no se pudo leer «{nombre}» (código {})", estado.0);
        return Err(ErrorApp::fallo_inicio());
    }
    datos.truncate(tam as usize);
    Ok(Some((tipo, datos)))
}

/// Bytes `REG_SZ` (UTF-16LE, con `NUL` final) → texto hasta el primer `NUL`.
fn bytes_a_texto(datos: &[u8]) -> String {
    let (pares, _resto) = datos.as_chunks::<2>();
    let u16s: Vec<u16> = pares.iter().map(|&par| u16::from_le_bytes(par)).collect();
    desde_wide(&u16s)
}

/// Texto → bytes `REG_SZ` (UTF-16LE terminado en `NUL`).
fn texto_a_bytes(texto: &str) -> Vec<u8> {
    a_wide(texto).iter().flat_map(|c| c.to_le_bytes()).collect()
}

/// Cierra el `HKEY` al soltarse.
struct Clave(HKEY);

impl Drop for Clave {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
