//! `Lanzador` con `std::process::Command` (por debajo, `CreateProcessW`).
//!
//! - `argumentos` va **tal cual** con `raw_arg` (sin re-escapar).
//! - Carpeta de trabajo = la carpeta del exe (muchos juegos la necesitan).
//! - No espera: se suelta el `Child` enseguida. En Windows eso solo cierra
//!   el handle; el proceso sigue vivo y ResLaunch nunca lo cierra.
//! - Genérico: nada especial para Steam ni para otro launcher.
//! - Un exe que pide admin da el error 740 (`ERROR_ELEVATION_REQUIRED`) →
//!   `FALLO_ABRIR_JUEGO` (pendiente: `ShellExecuteW` + UAC).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::dominio::ErrorApp;
use crate::puertos::Lanzador;

/// `ERROR_ELEVATION_REQUIRED`.
const REQUIERE_ADMIN: i32 = 740;

#[derive(Default)]
pub struct LanzadorWindows;

impl LanzadorWindows {
    pub fn new() -> Self {
        Self
    }
}

impl Lanzador for LanzadorWindows {
    fn existe(&self, ruta_exe: &str) -> bool {
        Path::new(ruta_exe.trim()).is_file()
    }

    fn lanzar(&self, ruta_exe: &str, argumentos: &str) -> Result<(), ErrorApp> {
        let ruta = Path::new(ruta_exe.trim());
        let mut comando = Command::new(ruta);
        if !argumentos.trim().is_empty() {
            comando.raw_arg(argumentos);
        }
        if let Some(carpeta) = carpeta_de_trabajo(ruta) {
            comando.current_dir(carpeta);
        }
        comando
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        match comando.spawn() {
            Ok(hijo) => {
                registrar!("[lanzador] abierto {} (pid {})", ruta.display(), hijo.id());
                drop(hijo); // no se espera ni se cierra
                Ok(())
            }
            Err(error) => {
                let detalle = if error.raw_os_error() == Some(REQUIERE_ADMIN) {
                    " (el exe pide permisos de administrador)"
                } else {
                    ""
                };
                registrar!(
                    "[lanzador] no se pudo abrir {}: {error}{detalle}",
                    ruta.display()
                );
                Err(ErrorApp::fallo_abrir_juego())
            }
        }
    }
}

/// La carpeta del exe, si la ruta tiene una.
fn carpeta_de_trabajo(ruta: &Path) -> Option<PathBuf> {
    ruta.parent()
        .filter(|carpeta| !carpeta.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    //! Solo funciones puras: ningún test lanza procesos.
    use super::*;

    #[test]
    fn la_carpeta_de_trabajo_es_la_del_exe() {
        assert_eq!(
            carpeta_de_trabajo(Path::new(r"E:\steam\steam.exe")),
            Some(PathBuf::from(r"E:\steam"))
        );
        assert_eq!(
            carpeta_de_trabajo(Path::new(r"C:\Windows\System32\charmap.exe")),
            Some(PathBuf::from(r"C:\Windows\System32"))
        );
        assert_eq!(carpeta_de_trabajo(Path::new("demo.exe")), None);
    }
}
