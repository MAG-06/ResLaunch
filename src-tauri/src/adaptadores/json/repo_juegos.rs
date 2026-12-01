//! `RepoJuegos` sobre `games.json`.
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
//! - `guardar` y `borrar` leen primero con `listar`: si no se puede (dañado o
//!   un juego inválido) → `DATOS_INVALIDOS` y no se escribe nada. Si se
//!   puede, cambian la lista y la escriben de forma atómica (temporal en la
//!   misma carpeta + renombrar) con todos los campos de cada juego.
//! - El detalle técnico va a stderr, nunca al mensaje.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::escribir_atomico;
use crate::dominio::{ErrorApp, Juego, poner_juego, quitar_juego, validar_juegos};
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

    /// Escribe la lista completa de forma atómica. Error: `FALLO_GUARDAR`.
    fn escribir(&self, juegos: Vec<Juego>) -> Result<(), ErrorApp> {
        let archivo = Archivo {
            version_esquema: VERSION_ESQUEMA,
            juegos,
        };
        let json = serde_json::to_string_pretty(&archivo).map_err(|error| {
            registrar!("[repo_juegos] no se pudo serializar la lista: {error}");
            ErrorApp::fallo_guardar_juegos()
        })?;
        escribir_atomico(&self.ruta, json.as_bytes()).map_err(|error| {
            registrar!(
                "[repo_juegos] no se pudo escribir {}: {error}",
                self.ruta.display()
            );
            ErrorApp::fallo_guardar_juegos()
        })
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

    fn guardar(&self, juego: &Juego) -> Result<(), ErrorApp> {
        let mut juegos = self.listar()?;
        poner_juego(&mut juegos, juego);
        validar_juegos(&juegos)?;
        self.escribir(juegos)
    }

    fn borrar(&self, id: &str) -> Result<(), ErrorApp> {
        let mut juegos = self.listar()?;
        if !quitar_juego(&mut juegos, id) {
            return Err(ErrorApp::juego_no_existe());
        }
        self.escribir(juegos)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::ruta_temporal;
    use super::*;
    use crate::dominio::Perfil;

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

    fn juego_nuevo(id: &str) -> Juego {
        Juego {
            id: id.into(),
            nombre: format!("Juego {id}"),
            ruta_exe: format!(r"C:\Juegos\{id}.exe"),
            argumentos: String::new(),
            proceso_vigilar: String::new(),
            portada: None,
            perfil: Perfil {
                monitor_id: "principal".into(),
                ancho: 1280,
                alto: 720,
                hz: 60,
            },
            creado: "2026-11-30T10:00:00Z".into(),
            actualizado: "2026-11-30T10:00:00Z".into(),
        }
    }

    fn ids(repo: &RepoJuegosJson) -> Vec<String> {
        repo.listar().unwrap().into_iter().map(|j| j.id).collect()
    }

    #[test]
    fn guardar_nuevo_va_al_final_y_se_relee_igual() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(Some(EJEMPLO));
        let nuevo = juego_nuevo("nuevo");

        repo.guardar(&nuevo).unwrap();

        assert_eq!(ids(&repo), ["brawlhalla", "charmap", "nuevo"]);
        assert_eq!(repo.buscar("nuevo").unwrap(), Some(nuevo));
        assert!(!ruta_temporal(&ruta).exists(), "no queda el temporal");
    }

    #[test]
    fn el_archivo_escrito_tiene_version_y_todos_los_campos() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(None);
        repo.guardar(&juego_nuevo("uno")).unwrap();

        let valor: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&ruta).unwrap()).unwrap();
        assert_eq!(valor["version_esquema"], 1);
        let juego = valor["juegos"][0].as_object().unwrap();
        let mut campos: Vec<&str> = juego.keys().map(String::as_str).collect();
        campos.sort_unstable();
        assert_eq!(
            campos,
            [
                "actualizado",
                "argumentos",
                "creado",
                "id",
                "nombre",
                "perfil",
                "portada",
                "proceso_vigilar",
                "ruta_exe"
            ]
        );
        assert!(juego["portada"].is_null());
    }

    #[test]
    fn guardar_uno_que_existe_lo_reemplaza_en_su_lugar() {
        let dir = CarpetaTemporal::nueva();
        let (repo, _) = dir.repo(Some(EJEMPLO));
        let mut brawl = repo.buscar("brawlhalla").unwrap().unwrap();
        brawl.nombre = "Brawl editado".into();

        repo.guardar(&brawl).unwrap();

        assert_eq!(ids(&repo), ["brawlhalla", "charmap"]);
        assert_eq!(repo.listar().unwrap()[0].nombre, "Brawl editado");
    }

    #[test]
    fn borrar_quita_y_si_no_esta_da_juego_no_existe_sin_escribir() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(Some(EJEMPLO));

        repo.borrar("brawlhalla").unwrap();
        assert_eq!(ids(&repo), ["charmap"]);

        let antes = fs::read(&ruta).unwrap();
        assert!(
            repo.borrar("no-esta")
                .unwrap_err()
                .es(ErrorApp::JUEGO_NO_EXISTE)
        );
        assert_eq!(fs::read(&ruta).unwrap(), antes);
    }

    #[test]
    fn danado_guardar_y_borrar_dan_datos_invalidos_y_no_cambia_ni_un_byte() {
        let dir = CarpetaTemporal::nueva();
        let roto = r#"{ "version_esquema": 1, "juegos": [ roto"#;
        let (repo, ruta) = dir.repo(Some(roto));

        let guardar = repo.guardar(&juego_nuevo("x")).unwrap_err();
        let borrar = repo.borrar("brawlhalla").unwrap_err();

        assert!(guardar.es(ErrorApp::DATOS_INVALIDOS));
        assert!(borrar.es(ErrorApp::DATOS_INVALIDOS));
        assert_eq!(fs::read(&ruta).unwrap(), roto.as_bytes());
        assert!(!ruta_temporal(&ruta).exists());
        // La copia la sigue haciendo la lectura.
        assert_eq!(fs::read_to_string(repo.ruta_danada()).unwrap(), roto);
    }

    #[test]
    fn un_juego_invalido_en_el_archivo_bloquea_la_escritura() {
        let dir = CarpetaTemporal::nueva();
        let contenido = EJEMPLO.replace(r#""id": "charmap""#, r#""id": """#);
        let (repo, ruta) = dir.repo(Some(&contenido));

        assert!(
            repo.guardar(&juego_nuevo("x"))
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        assert!(
            repo.borrar("brawlhalla")
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        assert_eq!(fs::read_to_string(&ruta).unwrap(), contenido);
    }

    #[test]
    fn si_no_se_puede_escribir_da_fallo_guardar_y_el_archivo_queda_igual() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(Some(EJEMPLO));
        // El temporal no se puede crear: en su lugar hay una carpeta.
        fs::create_dir(ruta_temporal(&ruta)).unwrap();

        let guardar = repo.guardar(&juego_nuevo("x")).unwrap_err();
        let borrar = repo.borrar("charmap").unwrap_err();

        for error in [guardar, borrar] {
            assert!(error.es(ErrorApp::FALLO_GUARDAR), "{error}");
            assert_eq!(error.mensaje, "No se pudo guardar la lista de juegos.");
        }
        assert_eq!(fs::read_to_string(&ruta).unwrap(), EJEMPLO);
    }

    #[test]
    fn escribir_normaliza_un_archivo_a_mano_con_bom_sin_cambiar_los_valores() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(Some(&format!("\u{feff}{EJEMPLO}")));
        let antes = repo.listar().unwrap();

        repo.guardar(&juego_nuevo("nuevo")).unwrap();

        let bytes = fs::read(&ruta).unwrap();
        assert!(!bytes.starts_with("\u{feff}".as_bytes()), "sin BOM");
        let valor: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        // charmap estaba escrito sin los campos opcionales: ahora los tiene.
        let charmap = &valor["juegos"][1];
        assert_eq!(charmap["id"], "charmap");
        assert_eq!(charmap["argumentos"], "");
        assert_eq!(charmap["proceso_vigilar"], "");
        assert!(charmap["portada"].is_null());
        assert_eq!(charmap["creado"], "");
        assert_eq!(charmap["actualizado"], "");
        // Mismos valores y orden de los que ya estaban; el nuevo al final.
        let despues = repo.listar().unwrap();
        assert_eq!(despues[..2], antes[..]);
        assert_eq!(despues[2].id, "nuevo");
    }

    #[test]
    fn guardar_sin_archivo_lo_crea_con_el_juego() {
        let dir = CarpetaTemporal::nueva();
        let (repo, ruta) = dir.repo(None);
        repo.guardar(&juego_nuevo("solo")).unwrap();
        assert!(ruta.exists());
        assert_eq!(ids(&repo), ["solo"]);
    }
}
