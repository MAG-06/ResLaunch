//! `Vigilante` con una foto de procesos (`CreateToolhelp32Snapshot`).
//!
//! - No abre ningún proceso (ni `OpenProcess`): funciona aunque el juego
//!   corra como admin o con anticheat, y no lo toca.
//! - `sigue_vivo` compara pid **y** nombre, para no confundir un pid
//!   reciclado por otro proceso.
//! - Nombres sin importar mayúsculas (`dominio::mismo_proceso`).
//! - Si la foto falla (al crearla, en `Process32FirstW`, a mitad de camino o si
//!   viene vacía) se avisa en stderr (`[vigilante] la foto de procesos falló:
//!   …`) y se marca como fallo: `buscar` y `sigue_vivo` devuelven `None` y
//!   `foto` devuelve `None`, para que la vigilancia nunca tome un fallo de
//!   lectura como "no está" ni como "el juego se cerró".

use std::mem::size_of;

use ::windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES};
use ::windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use super::desde_wide;
use crate::dominio::mismo_proceso;
use crate::puertos::Vigilante;

/// Tope de seguridad para el bucle de la foto.
const MAX_PROCESOS: usize = 100_000;
/// Cuántos "parecidos" se listan en el diagnóstico.
const MAX_PARECIDOS: usize = 10;

#[derive(Default)]
pub struct VigilanteWindows;

impl VigilanteWindows {
    pub fn new() -> Self {
        Self
    }
}

impl Vigilante for VigilanteWindows {
    fn buscar(&self, nombre: &str) -> Option<Option<u32>> {
        buscar_en(&tomar_foto(), nombre)
    }

    fn sigue_vivo(&self, pid: u32, nombre: &str) -> Option<bool> {
        vivo_en(&tomar_foto(), pid, nombre)
    }

    fn diagnostico(&self, nombre: &str) -> String {
        // Una foto parcial sirve para listar "parecidos" en el registro.
        describir(&tomar_foto().procesos, nombre)
    }

    fn foto(&self) -> Option<Vec<(u32, String)>> {
        let recoleccion = tomar_foto();
        // Nunca una lista vacía por un fallo: ante cualquier problema, `None`.
        if recoleccion.fallo {
            None
        } else {
            Some(recoleccion.procesos)
        }
    }
}

/// Un paso al recorrer la foto.
enum Paso {
    Proceso(u32, String),
    /// `ERROR_NO_MORE_FILES`: se terminó bien.
    Fin,
    Fallo(String),
}

/// Lo que dejó recorrer la foto: los procesos y si hubo algún fallo.
struct Recoleccion {
    procesos: Vec<(u32, String)>,
    fallo: bool,
}

/// `(pid, nombre del exe)` de cada proceso, con la marca de fallo. Si la foto
/// falla, lista vacía (o parcial) y aviso en stderr.
fn tomar_foto() -> Recoleccion {
    // SAFETY: sin punteros; devuelve un handle que se cierra abajo.
    let foto = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
        Ok(foto) => foto,
        Err(error) => {
            registrar!("[vigilante] la foto de procesos falló: CreateToolhelp32Snapshot: {error}");
            return Recoleccion {
                procesos: Vec::new(),
                fallo: true,
            };
        }
    };

    let mut entrada = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let recoleccion = recolectar(|primera| {
        // SAFETY: `foto` es un handle válido y `entrada` tiene `dwSize` puesto.
        let resultado = unsafe {
            if primera {
                Process32FirstW(foto, &mut entrada)
            } else {
                Process32NextW(foto, &mut entrada)
            }
        };
        match resultado {
            Ok(()) => Paso::Proceso(entrada.th32ProcessID, desde_wide(&entrada.szExeFile)),
            Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => Paso::Fin,
            Err(error) => {
                let llamada = if primera {
                    "Process32FirstW"
                } else {
                    "Process32NextW"
                };
                Paso::Fallo(format!("{llamada}: {error}"))
            }
        }
    });

    // SAFETY: `foto` es nuestro y no se usa después.
    if let Err(error) = unsafe { CloseHandle(foto) } {
        registrar!("[vigilante] no se pudo cerrar la foto: {error}");
    }
    recoleccion
}

// ---------- Funciones puras (se prueban sin WinAPI) ----------

/// Busca `nombre` en una recolección, respetando la convención del puerto
/// [`crate::puertos::Vigilante::buscar`]: `None` si la foto falló (aunque traiga
/// procesos: una lista cortada a mitad cuenta como fallo), `Some(None)` si se
/// leyó bien y no está, `Some(Some(pid))` si está.
fn buscar_en(recoleccion: &Recoleccion, nombre: &str) -> Option<Option<u32>> {
    if recoleccion.fallo {
        None
    } else {
        Some(elegir(&recoleccion.procesos, nombre))
    }
}

/// Como [`buscar_en`] para `sigue_vivo`: `None` si la foto falló, `Some(false)`
/// si se leyó bien y el proceso no está con ese pid, `Some(true)` si sí.
fn vivo_en(recoleccion: &Recoleccion, pid: u32, nombre: &str) -> Option<bool> {
    if recoleccion.fallo {
        None
    } else {
        Some(esta_vivo(&recoleccion.procesos, pid, nombre))
    }
}

/// Recorre la foto con `siguiente(primera)` hasta `Fin`, un `Fallo` o el tope.
/// Un fallo se avisa en stderr y se devuelve lo leído hasta ahí, con
/// `fallo = true` (una foto vacía también cuenta como fallo).
fn recolectar(mut siguiente: impl FnMut(bool) -> Paso) -> Recoleccion {
    let mut procesos = Vec::new();
    loop {
        if procesos.len() >= MAX_PROCESOS {
            registrar!("[vigilante] la foto de procesos falló: más de {MAX_PROCESOS} procesos");
            return Recoleccion {
                procesos,
                fallo: true,
            };
        }
        match siguiente(procesos.is_empty()) {
            Paso::Proceso(pid, nombre) => procesos.push((pid, nombre)),
            Paso::Fin => {
                let vacia = procesos.is_empty();
                if vacia {
                    registrar!("[vigilante] la foto de procesos falló: vino vacía");
                }
                return Recoleccion {
                    procesos,
                    fallo: vacia,
                };
            }
            Paso::Fallo(detalle) => {
                registrar!(
                    "[vigilante] la foto de procesos falló: {detalle} (se leyeron {} procesos)",
                    procesos.len()
                );
                return Recoleccion {
                    procesos,
                    fallo: true,
                };
            }
        }
    }
}

fn elegir(procesos: &[(u32, String)], nombre: &str) -> Option<u32> {
    procesos
        .iter()
        .find(|(_, exe)| mismo_proceso(exe, nombre))
        .map(|(pid, _)| *pid)
}

fn esta_vivo(procesos: &[(u32, String)], pid: u32, nombre: &str) -> bool {
    procesos
        .iter()
        .any(|(otro, exe)| *otro == pid && mismo_proceso(exe, nombre))
}

/// "foto con N procesos; parecidos: a.exe (pid), …". Parecido = contiene el
/// nombre sin `.exe` (sin importar mayúsculas), p. ej. `BrawlhallaGame.exe`.
fn describir(procesos: &[(u32, String)], nombre: &str) -> String {
    let nombre = nombre.trim().to_lowercase();
    let raiz = nombre.strip_suffix(".exe").unwrap_or(&nombre);
    let parecidos: Vec<String> = procesos
        .iter()
        .filter(|(_, exe)| !raiz.is_empty() && exe.to_lowercase().contains(raiz))
        .take(MAX_PARECIDOS)
        .map(|(pid, exe)| format!("{exe} ({pid})"))
        .collect();
    let parecidos = if parecidos.is_empty() {
        "ninguno".to_string()
    } else {
        parecidos.join(", ")
    };
    format!(
        "foto con {} procesos; parecidos: {parecidos}",
        procesos.len()
    )
}

#[cfg(test)]
mod tests {
    //! Solo funciones puras: ningún test enumera procesos reales.
    use super::*;
    use crate::registro::pruebas;

    fn foto() -> Vec<(u32, String)> {
        vec![
            (4, "System".into()),
            (1200, "steam.exe".into()),
            (3400, "Brawlhalla.exe".into()),
            (3500, "brawlhalla.exe".into()),
        ]
    }

    /// Simula la WinAPI con una lista de pasos.
    fn pasos(lista: Vec<Paso>) -> impl FnMut(bool) -> Paso {
        let mut pasos = lista.into_iter();
        move |_| pasos.next().unwrap_or(Paso::Fin)
    }

    /// `szExeFile` real: buffer fijo de 260 terminado en 0 y con basura después.
    fn sz_exe_file(nombre: &str) -> [u16; 260] {
        let mut buffer = [b'X' as u16; 260];
        let wide: Vec<u16> = nombre.encode_utf16().collect();
        buffer[..wide.len()].copy_from_slice(&wide);
        buffer[wide.len()] = 0;
        buffer
    }

    #[test]
    fn busca_por_nombre_sin_importar_mayusculas() {
        assert_eq!(elegir(&foto(), "BRAWLHALLA.EXE"), Some(3400));
        assert_eq!(elegir(&foto(), "charmap.exe"), None);
        assert_eq!(elegir(&[], "steam.exe"), None);
    }

    #[test]
    fn vivo_exige_el_mismo_pid_y_nombre() {
        assert!(esta_vivo(&foto(), 3400, "brawlhalla.exe"));
        assert!(!esta_vivo(&foto(), 1200, "brawlhalla.exe"), "pid reciclado");
        assert!(!esta_vivo(&foto(), 9999, "brawlhalla.exe"));
    }

    #[test]
    fn buscar_en_y_vivo_en_mapean_el_fallo_a_none() {
        // Lectura buena: respeta la convención del puerto.
        let buena = Recoleccion {
            procesos: foto(),
            fallo: false,
        };
        assert_eq!(buscar_en(&buena, "BRAWLHALLA.EXE"), Some(Some(3400)));
        assert_eq!(buscar_en(&buena, "charmap.exe"), Some(None));
        assert_eq!(vivo_en(&buena, 3400, "brawlhalla.exe"), Some(true));
        assert_eq!(vivo_en(&buena, 1200, "brawlhalla.exe"), Some(false));

        // Lista cortada a mitad (con procesos pero `fallo`): `None`, nunca
        // "no está" ni "murió".
        let cortada = Recoleccion {
            procesos: foto(),
            fallo: true,
        };
        assert_eq!(buscar_en(&cortada, "BRAWLHALLA.EXE"), None);
        assert_eq!(vivo_en(&cortada, 3400, "brawlhalla.exe"), None);
    }

    #[test]
    fn sz_exe_file_con_basura_despues_del_cero_se_compara_bien() {
        let nombre = desde_wide(&sz_exe_file("Brawlhalla.exe"));
        assert_eq!(nombre, "Brawlhalla.exe");
        assert_eq!(elegir(&[(77, nombre)], "brawlhalla.exe"), Some(77));
        // Nombre largo que llena casi todo el buffer.
        let largo = format!("{}.exe", "a".repeat(250));
        assert_eq!(desde_wide(&sz_exe_file(&largo)), largo);
    }

    #[test]
    fn recolectar_lee_todo_hasta_no_more_files() {
        let r = recolectar(pasos(vec![
            Paso::Proceso(1, "a.exe".into()),
            Paso::Proceso(2, "b.exe".into()),
            Paso::Proceso(3, "zz-recolectar-fin.exe".into()),
            Paso::Fin,
        ]));
        assert!(!r.fallo);
        assert_eq!(r.procesos.len(), 3);
        assert_eq!(
            elegir(&r.procesos, "ZZ-RECOLECTAR-FIN.EXE"),
            Some(3),
            "el último también"
        );
    }

    #[test]
    fn recolectar_avisa_si_falla_al_principio() {
        let r = recolectar(pasos(vec![Paso::Fallo(
            "Process32FirstW: zz-falla-1".into(),
        )]));
        assert!(r.procesos.is_empty());
        assert!(r.fallo);
        let lineas = pruebas::que_contienen("zz-falla-1");
        assert_eq!(lineas.len(), 1);
        assert!(lineas[0].starts_with("[vigilante] la foto de procesos falló: "));
    }

    #[test]
    fn recolectar_vacia_al_terminar_es_fallo() {
        let r = recolectar(pasos(vec![Paso::Fin]));
        assert!(r.procesos.is_empty());
        assert!(r.fallo, "una foto vacía cuenta como fallo");
    }

    #[test]
    fn recolectar_avisa_si_falla_a_mitad_y_devuelve_lo_leido() {
        let r = recolectar(pasos(vec![
            Paso::Proceso(1, "a.exe".into()),
            Paso::Fallo("Process32NextW: zz-falla-2".into()),
            Paso::Proceso(2, "nunca.exe".into()),
        ]));
        assert_eq!(r.procesos, vec![(1, "a.exe".to_string())]);
        assert!(r.fallo);
        let lineas = pruebas::que_contienen("zz-falla-2");
        assert!(lineas[0].contains("se leyeron 1 procesos"), "{lineas:?}");
    }

    #[test]
    fn recolectar_dice_en_que_llamada_fue_el_primer_paso() {
        let mut llamadas = Vec::new();
        recolectar(|primera| {
            llamadas.push(primera);
            if llamadas.len() < 3 {
                Paso::Proceso(llamadas.len() as u32, "x.exe".into())
            } else {
                Paso::Fin
            }
        });
        assert_eq!(llamadas, vec![true, false, false]);
    }

    #[test]
    fn describir_cuenta_y_lista_parecidos() {
        let mut procesos = foto();
        procesos.push((3600, "BrawlhallaGame.exe".into()));
        assert_eq!(
            describir(&procesos, "Brawlhalla.exe"),
            "foto con 5 procesos; parecidos: Brawlhalla.exe (3400), brawlhalla.exe (3500), BrawlhallaGame.exe (3600)"
        );
        assert_eq!(
            describir(&foto(), "charmap.exe"),
            "foto con 4 procesos; parecidos: ninguno"
        );
    }
}
