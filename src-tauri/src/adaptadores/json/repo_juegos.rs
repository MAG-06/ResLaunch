//! `RepoJuegos` sobre `games.json`, de **solo lectura**.
//!
//! - Formato: `{ "version_esquema": 1, "juegos": [ ... ] }`.
//! - Si no existe, se crea vacío (`create_new`: nunca pisa nada).
//! - Si no se puede leer (JSON roto, otra forma o `version_esquema` ≠ 1) →
//!   `DATOS_INVALIDOS` y una copia `games.json.dañado`, solo si no existe o
//!   es distinta. `games.json` **nunca** se sobrescribe.
//! - Si se lee pero un juego no es válido → `DATOS_INVALIDOS` con el nombre
//!   del juego y **sin** copia.
//! - Se lee en cada llamada, así se puede editar a mano con la app abierta.
//! - Se acepta un BOM UTF-8 al principio (lo agregan algunos editores).
//! - El detalle técnico va a stderr, nunca al mensaje.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::dominio::{ErrorApp, Juego, validar_juegos};
use crate::puertos::RepoJuegos;

const VERSION_ESQUEMA: u64 = 1;

#[derive(Serialize, Deserialize)]
struct Archivo {
    version_esquema: u64,
    juegos: Vec<Juego>,
}

pub struct RepoJuegosJson {
    ruta: PathBuf,
}

impl RepoJuegosJson {
    /// `ruta` es el archivo completo (p. ej. `<app_data_dir>/games.json`).
    pub fn new(ruta: PathBuf) -> Self {
        Self { ruta }
    }

    fn ruta_danada(&self) -> PathBuf {
        let mut nombre = OsString::from(self.ruta.as_os_str());
        nombre.push(".dañado");
        PathBuf::from(nombre)
    }

    /// Crea `games.json` vacío. Si falla, solo se avisa: la lista sigue vacía.
    fn crear_vacio(&self) {
        let vacio = Archivo {
            version_esquema: VERSION_ESQUEMA,
            juegos: Vec::new(),
        };
        let resultado = serde_json::to_string_pretty(&vacio)
            .map_err(std::io::Error::other)
            .and_then(|json| {
                if let Some(carpeta) = self.ruta.parent()
                    && !carpeta.as_os_str().is_empty()
                {
                    fs::create_dir_all(carpeta)?;
                }
                let mut archivo = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&self.ruta)?;
                archivo.write_all(json.as_bytes())?;
                archivo.sync_all()
            });
        match resultado {
            Ok(()) => registrar!("[repo_juegos] se creó {} vacío", self.ruta.display()),
            Err(error) => registrar!(
                "[repo_juegos] no se pudo crear {}: {error}",
                self.ruta.display()
            ),
        }
    }

    /// Copia `texto` a `games.json.dañado` si no existe o es distinta.
    fn guardar_copia_danada(&self, texto: &[u8]) {
        let copia = self.ruta_danada();
        if fs::read(&copia).is_ok_and(|actual| actual == texto) {
            return;
        }
        match fs::write(&copia, texto) {
            Ok(()) => registrar!("[repo_juegos] copia en {}", copia.display()),
            Err(error) => registrar!(
                "[repo_juegos] no se pudo copiar a {}: {error}",
                copia.display()
            ),
        }
    }

    /// No se pudo leer el JSON: copia + `DATOS_INVALIDOS`.
    fn danado(&self, bytes: &[u8], motivo: &str) -> ErrorApp {
        registrar!(
            "[repo_juegos] {} no se puede leer: {motivo}",
            self.ruta.display()
        );
        self.guardar_copia_danada(bytes);
        ErrorApp::juegos_danados()
    }
}

impl RepoJuegos for RepoJuegosJson {
    fn listar(&self) -> Result<Vec<Juego>, ErrorApp> {
        let bytes = match fs::read(&self.ruta) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                self.crear_vacio();
                return Ok(Vec::new());
            }
            Err(error) => {
                // No es un JSON roto (p. ej. está bloqueado): sin copia.
                registrar!(
                    "[repo_juegos] no se pudo abrir {}: {error}",
                    self.ruta.display()
                );
                return Err(ErrorApp::juegos_danados());
            }
        };

        let Ok(texto) = std::str::from_utf8(&bytes) else {
            return Err(self.danado(&bytes, "no es UTF-8"));
        };
        let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
        let valor: serde_json::Value = match serde_json::from_str(texto) {
            Ok(valor) => valor,
            Err(error) => return Err(self.danado(&bytes, &error.to_string())),
        };
        let version = valor.get("version_esquema").and_then(|v| v.as_u64());
        if version != Some(VERSION_ESQUEMA) {
            return Err(self.danado(&bytes, &format!("version_esquema = {version:?}")));
        }
        let archivo: Archivo = match serde_json::from_value(valor) {
            Ok(archivo) => archivo,
            Err(error) => return Err(self.danado(&bytes, &error.to_string())),
        };

        if let Err(error) = validar_juegos(&archivo.juegos) {
            registrar!("[repo_juegos] {}", error.mensaje);
            return Err(error);
        }
        Ok(archivo.juegos)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Carpeta temporal propia de cada test (dentro de `std::env::temp_dir()`,
    /// nunca `%APPDATA%`). Se borra al terminar.
    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta = std::env::temp_dir()
                .join(format!("reslaunch-test-juegos-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&ruta);
            fs::create_dir_all(&ruta).unwrap();
            Self(ruta)
        }

        fn repo(&self, contenido: Option<&str>) -> (RepoJuegosJson, PathBuf) {
            let ruta = self.0.join("games.json");
            if let Some(contenido) = contenido {
                fs::write(&ruta, contenido).unwrap();
            }
            (RepoJuegosJson::new(ruta.clone()), ruta)
        }
    }

    impl Drop for CarpetaTemporal {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const EJEMPLO: &str = r#"{
  "version_esquema": 1,
  "juegos": [
    {
      "id": "brawlhalla",
      "nombre": "Brawlhalla",
      "ruta_exe": "E:\\steam\\steam.exe",
      "argumentos": "-applaunch 291550",
      "proceso_vigilar": "Brawlhalla.exe",
      "portada": null,
      "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 144 },
      "creado": "2026-11-28T14:05:00Z",
      "actualizado": "2026-11-28T14:05:00Z"
    },
    {
      "id": "charmap",
      "nombre": "Mapa de caracteres",
      "ruta_exe": "C:\\Windows\\System32\\charmap.exe",
      "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 144 }
    }
  ]
}"#;

    #[test]
    fn si_no_existe_se_crea_vacio() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(None);

        assert_eq!(repo.listar().unwrap(), Vec::new());

        let valor: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&ruta).unwrap()).unwrap();
        assert_eq!(
            valor,
            serde_json::json!({ "version_esquema": 1, "juegos": [] })
        );
        assert_eq!(repo.listar().unwrap(), Vec::new());
    }

    #[test]
    fn crea_la_carpeta_si_falta() {
        let dir = CarpetaTemporal::nueva();
        let ruta = dir.0.join("com.reslaunch.app").join("games.json");
        assert!(
            RepoJuegosJson::new(ruta.clone())
                .listar()
                .unwrap()
                .is_empty()
        );
        assert!(ruta.exists());
    }

    #[test]
    fn lee_steam_y_exe_directo() {
        let dir = CarpetaTemporal::nueva();
        let (repo, _) = dir.repo(Some(EJEMPLO));

        let juegos = repo.listar().unwrap();

        assert_eq!(juegos.len(), 2);
        assert_eq!(juegos[0].ruta_exe, r"E:\steam\steam.exe");
        assert_eq!(juegos[0].argumentos, "-applaunch 291550");
        assert_eq!(juegos[0].proceso_a_vigilar(), "Brawlhalla.exe");
        assert_eq!(juegos[1].argumentos, "");
        assert_eq!(juegos[1].proceso_a_vigilar(), "charmap.exe");
        assert_eq!(
            repo.buscar("charmap").unwrap().unwrap().nombre,
            "Mapa de caracteres"
        );
        assert_eq!(repo.buscar("no-esta").unwrap(), None);
    }

    #[test]
    fn acepta_bom_utf8() {
        let dir = CarpetaTemporal::nueva();
        let (repo, _) = dir.repo(Some(&format!("\u{feff}{EJEMPLO}")));
        assert_eq!(repo.listar().unwrap().len(), 2);
    }

    #[test]
    fn json_roto_da_datos_invalidos_con_copia_y_sin_tocar_el_original() {
        let dir = CarpetaTemporal::nueva();
        let roto = r#"{ "version_esquema": 1, "juegos": [ esto no es json"#;
        let (repo, ruta) = dir.repo(Some(roto));

        let error = repo.listar().unwrap_err();

        assert!(error.es(ErrorApp::DATOS_INVALIDOS));
        assert!(!error.mensaje.contains("games"), "sin rutas en el mensaje");
        assert_eq!(fs::read_to_string(&ruta).unwrap(), roto);
        assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), roto);
    }

    #[test]
    fn otra_version_o_otra_forma_tambien_copia() {
        for contenido in [
            r#"{ "version_esquema": 2, "juegos": [] }"#,
            r#"{ "juegos": [] }"#,
            r#"{ "version_esquema": 1, "juegos": "no es lista" }"#,
            r#"{ "version_esquema": 1, "juegos": [ { "id": "x" } ] }"#,
        ] {
            let dir = CarpetaTemporal::nueva();
            let (repo, ruta) = dir.repo(Some(contenido));
            assert!(
                repo.listar().unwrap_err().es(ErrorApp::DATOS_INVALIDOS),
                "{contenido}"
            );
            assert_eq!(fs::read_to_string(&ruta).unwrap(), contenido);
            assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), contenido);
        }
    }

    #[test]
    fn la_copia_se_actualiza_solo_si_es_distinta() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(Some("roto 1"));
        repo.listar().unwrap_err();
        assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), "roto 1");

        // Mismo contenido: la copia queda como está.
        repo.listar().unwrap_err();
        assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), "roto 1");

        // Distinta: se actualiza.
        fs::write(&ruta, "roto 2").unwrap();
        repo.listar().unwrap_err();
        assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), "roto 2");
    }

    #[test]
    fn juego_invalido_da_datos_invalidos_con_su_nombre_y_sin_copia() {
        let dir = CarpetaTemporal::nueva();
        let contenido = EJEMPLO.replace(
            r#""hz": 144 },
      "creado""#,
            r#""hz": 0 },
      "creado""#,
        );
        assert_ne!(contenido, EJEMPLO);
        let (repo, ruta) = dir.repo(Some(&contenido));

        let error = repo.listar().unwrap_err();

        assert!(error.es(ErrorApp::DATOS_INVALIDOS));
        assert_eq!(
            error.mensaje,
            "El juego «Brawlhalla» tiene datos inválidos."
        );
        assert!(!repo.ruta_danada().exists(), "sin copia");
        assert_eq!(fs::read_to_string(&ruta).unwrap(), contenido);
    }

    #[test]
    fn id_repetido_da_datos_invalidos_sin_copia() {
        let dir = CarpetaTemporal::nueva();
        let contenido = EJEMPLO.replace(r#""id": "charmap""#, r#""id": "brawlhalla""#);
        let (repo, _) = dir.repo(Some(&contenido));

        let error = repo.listar().unwrap_err();

        assert!(error.mensaje.contains("«Mapa de caracteres»"), "{error}");
        assert!(!repo.ruta_danada().exists());
    }
}
