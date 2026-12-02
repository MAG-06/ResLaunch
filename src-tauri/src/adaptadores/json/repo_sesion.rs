//! `RepoSesion` sobre un archivo JSON (en la app, `sesion.json`).
//!
//! - Escritura atómica: se escribe `<ruta>.tmp`, se sincroniza a disco y se
//!   renombra encima del archivo final.
//! - Dañado = JSON roto, otra forma, o `activa: true` sin `monitor_id` o sin
//!   `modo_original`. `leer` y `guardar` devuelven `DATOS_INVALIDOS` y el
//!   archivo queda como estaba; solo `apartar_danado` lo copia a
//!   `sesion.json.dañado` y lo borra.
//! - Si no se puede ni abrir (bloqueado, permisos) no es "dañado": siempre
//!   `DATOS_INVALIDOS`, sin copia.
//! - Se acepta un BOM UTF-8 al principio; un `pid` que falta es `null`.
//! - El detalle técnico (rutas, errores de E/S) va al registro, nunca al
//!   mensaje.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

#[cfg(test)]
use super::ruta_temporal;
use super::{copiar_danado, escribir_atomico, ruta_danada, sin_bom};
use crate::dominio::{ErrorApp, LecturaSesion, Sesion};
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

    #[cfg(test)]
    fn ruta_temporal(&self) -> PathBuf {
        ruta_temporal(&self.ruta)
    }

    /// `Ok(None)` si no existe. Error: `DATOS_INVALIDOS` si no se puede abrir.
    fn bytes(&self) -> Result<Option<Vec<u8>>, ErrorApp> {
        match fs::read(&self.ruta) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => {
                registrar!(
                    "[repo_sesion] no se pudo abrir {}: {error}",
                    self.ruta.display()
                );
                Err(ErrorApp::datos_invalidos())
            }
        }
    }
}

/// Bytes de `sesion.json` → sesión completa, o por qué está dañado.
fn interpretar(bytes: &[u8]) -> Result<Sesion, String> {
    let texto = std::str::from_utf8(bytes).map_err(|_| "no es UTF-8".to_string())?;
    let sesion: Sesion = serde_json::from_str(sin_bom(texto)).map_err(|e| e.to_string())?;
    if !sesion.esta_completa() {
        return Err("sesión activa sin monitor_id o sin modo_original".to_string());
    }
    Ok(sesion)
}

impl RepoSesion for RepoSesionJson {
    fn revisar(&self) -> Result<LecturaSesion, ErrorApp> {
        let Some(bytes) = self.bytes()? else {
            return Ok(LecturaSesion::Nada);
        };
        match interpretar(&bytes) {
            Ok(sesion) => Ok(LecturaSesion::Sesion(sesion)),
            Err(motivo) => {
                registrar!(
                    "[repo_sesion] {} está dañado: {motivo}",
                    self.ruta.display()
                );
                Ok(LecturaSesion::Danada)
            }
        }
    }

    fn guardar(&self, sesion: &Sesion) -> Result<(), ErrorApp> {
        // Si lo que hay está dañado, no se pisa (solo lo aparta la salida de
        // emergencia, después de restaurar la pantalla).
        self.leer()?;

        let json = serde_json::to_string_pretty(sesion).map_err(|error| {
            registrar!("[repo_sesion] no se pudo serializar la sesión: {error}");
            ErrorApp::fallo_guardar()
        })?;
        escribir_atomico(&self.ruta, json.as_bytes()).map_err(|error| {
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

    fn apartar_danado(&self) -> Result<(), ErrorApp> {
        let bytes = match self.bytes() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(()),
            Err(_) => return Err(ErrorApp::fallo_guardar()),
        };
        let copia = ruta_danada(&self.ruta);
        match copiar_danado(&self.ruta, &bytes) {
            Ok(true) => registrar!("[repo_sesion] copia en {}", copia.display()),
            Ok(false) => registrar!("[repo_sesion] la copia {} ya era igual", copia.display()),
            Err(error) => registrar!(
                "[repo_sesion] NO se pudo guardar la copia {} ({error}); se borra {} igual",
                copia.display(),
                self.ruta.display()
            ),
        }
        self.borrar()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::dominio::Modo;
    use crate::registro::pruebas;

    /// Carpeta temporal propia de cada test (dentro de `std::env::temp_dir()`,
    /// nunca `%APPDATA%`). Se borra al terminar.
    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta = std::env::temp_dir()
                .join(format!("reslaunch-test-sesion-{}-{n}", std::process::id()));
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

    /// Las formas de `sesion.json` dañado.
    const DANADOS: [&str; 4] = [
        "{ \"activa\": true, esto no es json",
        r#"{ "activa": "si" }"#,
        r#"{ "activa": true, "juego_id": null, "monitor_id": null,
             "modo_original": { "ancho": 1920, "alto": 1080, "hz": 60 },
             "modo_aplicado": { "ancho": 1440, "alto": 1080, "hz": 60 },
             "iniciada": "2026-11-28T14:05:00Z" }"#,
        r#"{ "activa": true, "juego_id": null, "monitor_id": "\\\\.\\DISPLAY1",
             "modo_original": null,
             "modo_aplicado": { "ancho": 1440, "alto": 1080, "hz": 60 },
             "iniciada": "2026-11-28T14:05:00Z" }"#,
    ];

    #[test]
    fn escribe_lee_y_borra() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let repo = RepoSesionJson::new(ruta.clone());

        assert_eq!(repo.leer().unwrap(), None);
        assert_eq!(repo.revisar().unwrap(), LecturaSesion::Nada);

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
        assert!(repo.apartar_danado().is_ok());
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
        assert!(valor["pid"].is_null());
        assert_eq!(valor["modo_original"]["ancho"], 1920);
        assert_eq!(valor["modo_aplicado"]["ancho"], 1440);
    }

    #[test]
    fn json_danado_da_datos_invalidos_sin_sobrescribir() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let danado = DANADOS[0];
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
        assert!(!ruta_danada(&ruta).exists(), "leer no copia");
    }

    #[test]
    fn json_con_otra_forma_da_datos_invalidos() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        fs::write(&ruta, DANADOS[1]).unwrap();
        let repo = RepoSesionJson::new(ruta);

        assert!(repo.leer().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
    }

    #[test]
    fn cada_forma_de_danado_se_revisa_como_danada() {
        for danado in DANADOS {
            let dir = CarpetaTemporal::nueva();
            let ruta = dir.0.join("sesion.json");
            fs::write(&ruta, danado).unwrap();
            let repo = RepoSesionJson::new(ruta.clone());

            assert_eq!(repo.revisar().unwrap(), LecturaSesion::Danada, "{danado}");
            assert!(repo.leer().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
            assert!(
                repo.guardar(&sesion())
                    .unwrap_err()
                    .es(ErrorApp::DATOS_INVALIDOS),
                "no se pisa: {danado}"
            );
            assert_eq!(fs::read_to_string(&ruta).unwrap(), danado);
        }
    }

    #[test]
    fn sin_pid_y_con_bom_se_lee_normal() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let texto = r#"{ "activa": true, "juego_id": "brawl", "monitor_id": "\\\\.\\DISPLAY1",
             "modo_original": { "ancho": 1920, "alto": 1080, "hz": 60 },
             "modo_aplicado": { "ancho": 1440, "alto": 1080, "hz": 60 },
             "iniciada": "2026-11-28T14:05:00Z" }"#;
        fs::write(&ruta, format!("\u{feff}{texto}")).unwrap();
        let repo = RepoSesionJson::new(ruta);

        let leida = repo.leer().unwrap().unwrap();
        assert_eq!(leida.pid, None);
        assert_eq!(leida.juego_id.as_deref(), Some("brawl"));
    }

    #[test]
    fn apartar_crea_la_copia_y_borra() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        fs::write(&ruta, DANADOS[0]).unwrap();
        let repo = RepoSesionJson::new(ruta.clone());

        repo.apartar_danado().unwrap();

        assert!(!ruta.exists());
        assert_eq!(fs::read_to_string(ruta_danada(&ruta)).unwrap(), DANADOS[0]);
        assert_eq!(repo.revisar().unwrap(), LecturaSesion::Nada);
    }

    #[test]
    fn la_copia_no_se_repite_si_es_igual_y_se_reemplaza_si_es_distinta() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        let copia = ruta_danada(&ruta);
        let repo = RepoSesionJson::new(ruta.clone());

        fs::write(&ruta, "roto 1").unwrap();
        repo.apartar_danado().unwrap();
        let primera = fs::metadata(&copia).unwrap().modified().unwrap();

        fs::write(&ruta, "roto 1").unwrap();
        repo.apartar_danado().unwrap();
        assert_eq!(fs::read_to_string(&copia).unwrap(), "roto 1");
        assert_eq!(
            fs::metadata(&copia).unwrap().modified().unwrap(),
            primera,
            "igual: no se reescribe"
        );
        assert!(!ruta.exists());

        fs::write(&ruta, "roto 2").unwrap();
        repo.apartar_danado().unwrap();
        assert_eq!(fs::read_to_string(&copia).unwrap(), "roto 2");
        assert!(!ruta.exists());
    }

    #[test]
    fn si_la_copia_falla_se_borra_igual_con_aviso() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("sesion.json");
        fs::write(&ruta, DANADOS[0]).unwrap();
        // La "copia" es una carpeta: no se puede escribir encima.
        fs::create_dir_all(ruta_danada(&ruta)).unwrap();
        let repo = RepoSesionJson::new(ruta.clone());

        repo.apartar_danado().unwrap();

        assert!(!ruta.exists(), "se borra igual");
        assert!(!pruebas::que_contienen("NO se pudo guardar la copia").is_empty());
    }

    #[test]
    fn si_no_se_puede_abrir_no_es_danado() {
        let dir = CarpetaTemporal::nueva();
        // `sesion.json` es una carpeta: no se puede leer como archivo.
        let ruta = dir.0.join("sesion.json");
        fs::create_dir_all(&ruta).unwrap();
        let repo = RepoSesionJson::new(ruta.clone());

        assert!(repo.revisar().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
        assert!(repo.leer().unwrap_err().es(ErrorApp::DATOS_INVALIDOS));
        assert!(
            repo.apartar_danado()
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert!(ruta.is_dir(), "no se toca");
        assert!(!ruta_danada(&ruta).exists(), "sin copia");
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
