//! `RepoSesion` sobre un archivo JSON (en la app, `sesion.json`).
//!
//! - Escritura atómica: se escribe `<ruta>.tmp`, se sincroniza a disco y se
//!   renombra encima del archivo final.
//! - Un JSON dañado nunca se sobrescribe: `leer` y `guardar` devuelven
//!   `DATOS_INVALIDOS` y el archivo queda como estaba.
//! - El detalle técnico (rutas, errores de E/S) va a stderr, nunca al mensaje.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::dominio::{ErrorApp, Sesion};
use crate::puertos::RepoSesion;

pub struct RepoSesionJson {
    ruta: PathBuf,
}

impl RepoSesionJson {
    /// `ruta` es el archivo completo (p. ej. `<app_data_dir>/sesion.json`).
    /// La carpeta se crea al guardar si no existe.
    pub fn new(ruta: PathBuf) -> Self {
        Self { ruta }
    }

    fn ruta_temporal(&self) -> PathBuf {
        let mut nombre = OsString::from(self.ruta.as_os_str());
        nombre.push(".tmp");
        PathBuf::from(nombre)
    }

    fn escribir_atomico(&self, contenido: &[u8]) -> io::Result<()> {
        if let Some(carpeta) = self.ruta.parent()
            && !carpeta.as_os_str().is_empty()
        {
            fs::create_dir_all(carpeta)?;
        }
        let temporal = self.ruta_temporal();
        let resultado = escribir_y_sincronizar(&temporal, contenido)
            .and_then(|()| fs::rename(&temporal, &self.ruta));
        if resultado.is_err() {
            let _ = fs::remove_file(&temporal);
        }
        resultado
    }
}

fn escribir_y_sincronizar(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    let mut archivo = File::create(ruta)?;
    archivo.write_all(contenido)?;
    archivo.sync_all()
}

impl RepoSesion for RepoSesionJson {
    fn leer(&self) -> Result<Option<Sesion>, ErrorApp> {
        let texto = match fs::read_to_string(&self.ruta) {
            Ok(texto) => texto,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                registrar!(
                    "[repo_sesion] no se pudo leer {}: {error}",
                    self.ruta.display()
                );
                return Err(ErrorApp::datos_invalidos());
            }
        };
        serde_json::from_str(&texto).map(Some).map_err(|error| {
            registrar!(
                "[repo_sesion] JSON inválido en {}: {error}",
                self.ruta.display()
            );
            ErrorApp::datos_invalidos()
        })
    }

    fn guardar(&self, sesion: &Sesion) -> Result<(), ErrorApp> {
        // Si lo que hay está dañado, no se pisa (lo decide el usuario).
        self.leer()?;

        let json = serde_json::to_string_pretty(sesion).map_err(|error| {
            registrar!("[repo_sesion] no se pudo serializar la sesión: {error}");
            ErrorApp::fallo_guardar()
        })?;
        self.escribir_atomico(json.as_bytes()).map_err(|error| {
            registrar!(
                "[repo_sesion] no se pudo escribir {}: {error}",
                self.ruta.display()
            );
            ErrorApp::fallo_guardar()
        })
    }

    fn borrar(&self) -> Result<(), ErrorApp> {
        match fs::remove_file(&self.ruta) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => {
                registrar!(
                    "[repo_sesion] no se pudo borrar {}: {error}",
                    self.ruta.display()
                );
                Err(ErrorApp::fallo_guardar())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::dominio::Modo;

    /// Carpeta temporal propia de cada test (dentro de `std::env::temp_dir()`,
    /// nunca `%APPDATA%`). Se borra al terminar.
    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta =
                std::env::temp_dir().join(format!("reslaunch-test-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&ruta);
            fs::create_dir_all(&ruta).unwrap();
            Self(ruta)
        }
    }

    impl Drop for CarpetaTemporal {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sesion() -> Sesion {
        Sesion::nueva(
            r"\\.\DISPLAY1",
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-28T14:05:00Z".to_string(),
        )
    }

    #[test]
    fn escribe_lee_y_borra() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let repo = RepoSesionJson::new(ruta.clone());

        assert_eq!(repo.leer().unwrap(), None);

        repo.guardar(&sesion()).unwrap();
        assert!(ruta.exists());
        assert!(!repo.ruta_temporal().exists(), "no queda el temporal");
        assert_eq!(repo.leer().unwrap(), Some(sesion()));

        // Sobrescribir una sesión válida funciona.
        repo.guardar(&Sesion::inactiva()).unwrap();
        assert_eq!(repo.leer().unwrap(), Some(Sesion::inactiva()));

        repo.borrar().unwrap();
        assert!(!ruta.exists());
        assert_eq!(repo.leer().unwrap(), None);
    }

    #[test]
    fn borrar_sin_archivo_no_falla() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoSesionJson::new(dir.0.join("sesion.json"));
        assert!(repo.borrar().is_ok());
    }

    #[test]
    fn crea_la_carpeta_si_falta() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("com.reslaunch.app").join("sesion.json");
        let repo = RepoSesionJson::new(ruta.clone());

        repo.guardar(&sesion()).unwrap();
        assert!(ruta.exists());
    }

    #[test]
    fn el_archivo_es_json_del_contrato() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        RepoSesionJson::new(ruta.clone())
            .guardar(&sesion())
            .unwrap();

        let valor: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&ruta).unwrap()).unwrap();
        assert_eq!(valor["activa"], true);
        assert!(valor["juego_id"].is_null());
        assert_eq!(valor["modo_original"]["ancho"], 1920);
        assert_eq!(valor["modo_aplicado"]["ancho"], 1440);
    }

    #[test]
    fn json_danado_da_datos_invalidos_sin_sobrescribir() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let danado = "{ \"activa\": true, esto no es json";
        fs::write(&ruta, danado).unwrap();
        let repo = RepoSesionJson::new(ruta.clone());

        assert!(repo.leer().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
        assert!(
            repo.guardar(&sesion())
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );

        assert_eq!(fs::read_to_string(&ruta).unwrap(), danado);
        assert!(!repo.ruta_temporal().exists());
    }

    #[test]
    fn json_con_otra_forma_da_datos_invalidos() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        fs::write(&ruta, r#"{ "activa": "si" }"#).unwrap();
        let repo = RepoSesionJson::new(ruta);

        assert!(repo.leer().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
    }

    #[test]
    fn si_no_se_puede_escribir_da_fallo_guardar() {
        let dir = CarpetaTemporal::nueva();
        // La "carpeta" es en realidad un archivo: no se puede crear nada dentro.
        let archivo = dir.0.join("no_es_carpeta");
        fs::write(&archivo, "x").unwrap();
        let repo = RepoSesionJson::new(archivo.join("sesion.json"));

        let error = repo.guardar(&sesion()).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_GUARDAR));
        assert!(
            !error.mensaje.contains("no_es_carpeta"),
            "sin rutas en el mensaje"
        );
    }
}
