//! `RepoPortadas` en disco: `<datos>/portadas/<id>.<png|jpg|webp>`.
//!
//! - Está en este módulo para usar la misma escritura atómica que
//!   `games.json` (temporal en la misma carpeta + renombrar); sirve igual
//!   para bytes de una imagen. La carpeta `portadas/` se crea si falta.
//! - Las lecturas usan `take(MAX_PORTADA + 1)`: un archivo enorme no se
//!   carga entero.
//! - Por las dudas, aunque el caso de uso ya lo revisa: un `id` que no sirve
//!   como nombre de archivo no se escribe ni se borra, y una ruta relativa
//!   no segura no se lee.
//! - El detalle técnico va al registro, nunca al mensaje.

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use super::escribir_atomico;
use crate::dominio::{
    CARPETA_PORTADAS, ErrorApp, MAX_PORTADA, TipoImagen, id_sirve_para_archivo,
    ruta_relativa_segura,
};
use crate::puertos::RepoPortadas;

pub struct RepoPortadasDisco {
    /// Carpeta de datos de la app (la de `games.json`).
    datos: PathBuf,
}

impl RepoPortadasDisco {
    /// `datos` es la carpeta de datos (p. ej. `app_data_dir()`); las
    /// portadas van en `datos/portadas/`.
    pub fn new(datos: PathBuf) -> Self {
        Self { datos }
    }

    fn archivo(&self, id: &str, tipo: TipoImagen) -> PathBuf {
        self.datos
            .join(CARPETA_PORTADAS)
            .join(format!("{id}.{}", tipo.extension()))
    }
}

/// Lee como mucho `MAX_PORTADA + 1` bytes.
fn leer_limitado(ruta: &Path) -> std::io::Result<Vec<u8>> {
    let archivo = File::open(ruta)?;
    let mut bytes = Vec::new();
    archivo
        .take(MAX_PORTADA as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl RepoPortadas for RepoPortadasDisco {
    fn leer_origen(&self, ruta: &str) -> Result<Vec<u8>, ErrorApp> {
        if ruta.trim().is_empty() {
            registrar!("[portadas] no llegó la ruta de la imagen");
            return Err(ErrorApp::imagen_invalida());
        }
        leer_limitado(Path::new(ruta)).map_err(|error| {
            registrar!("[portadas] no se pudo leer la imagen {ruta}: {error}");
            ErrorApp::imagen_invalida()
        })
    }

    fn guardar(&self, id: &str, tipo: TipoImagen, bytes: &[u8]) -> Result<(), ErrorApp> {
        if !id_sirve_para_archivo(id) {
            registrar!("[portadas] el id «{id}» no sirve como nombre de archivo");
            return Err(ErrorApp::fallo_guardar_juegos());
        }
        let ruta = self.archivo(id, tipo);
        escribir_atomico(&ruta, bytes).map_err(|error| {
            registrar!("[portadas] no se pudo escribir {}: {error}", ruta.display());
            ErrorApp::fallo_guardar_juegos()
        })
    }

    fn leer(&self, ruta_relativa: &str) -> Option<Vec<u8>> {
        if !ruta_relativa_segura(ruta_relativa) {
            registrar!("[portadas] ruta no segura: {ruta_relativa}");
            return None;
        }
        let ruta = self.datos.join(ruta_relativa);
        match leer_limitado(&ruta) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                registrar!("[portadas] no se pudo leer {}: {error}", ruta.display());
                None
            }
        }
    }

    fn borrar(&self, id: &str, conservar: Option<TipoImagen>) {
        if !id_sirve_para_archivo(id) {
            registrar!("[portadas] el id «{id}» no sirve como nombre de archivo: no se borra nada");
            return;
        }
        for tipo in TipoImagen::TODOS {
            if Some(tipo) == conservar {
                continue;
            }
            let ruta = self.archivo(id, tipo);
            match fs::remove_file(&ruta) {
                Ok(()) => registrar!("[portadas] se borró {}", ruta.display()),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    registrar!("[portadas] no se pudo borrar {}: {error}", ruta.display())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::adaptadores::json::RepoJuegosJson;
    use crate::adaptadores::simulado::PantallaSimulada;
    use crate::adaptadores::simulado::{
        LanzadorSimulado, RepoJuegosMemoria, RepoSesionMemoria, SteamSimulado,
    };
    use crate::casos_uso::{Consultas, ControlSesion, GestionarJuegos};
    use crate::dominio::imagen_de_prueba;
    use crate::puertos::RepoJuegos;

    /// Carpeta temporal propia de cada test (dentro de `std::env::temp_dir()`,
    /// nunca `%APPDATA%`). Se borra al terminar.
    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta = std::env::temp_dir().join(format!(
                "reslaunch-test-portadas-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&ruta);
            fs::create_dir_all(&ruta).unwrap();
            Self(ruta)
        }

        /// Escribe un archivo "elegido por el usuario" fuera de `datos/`.
        fn origen(&self, nombre: &str, bytes: &[u8]) -> String {
            let ruta = self.0.join(nombre);
            fs::write(&ruta, bytes).unwrap();
            ruta.to_string_lossy().into_owned()
        }

        fn datos(&self) -> PathBuf {
            self.0.join("datos")
        }

        fn portadas(&self) -> Vec<String> {
            let mut nombres: Vec<String> = fs::read_dir(self.datos().join(CARPETA_PORTADAS))
                .map(|lista| {
                    lista
                        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            nombres.sort();
            nombres
        }
    }

    impl Drop for CarpetaTemporal {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn guarda_crea_la_carpeta_y_se_lee_por_la_ruta_relativa() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoPortadasDisco::new(dir.datos());
        let png = imagen_de_prueba(TipoImagen::Png, 300);

        repo.guardar("abc", TipoImagen::Png, &png).unwrap();

        assert_eq!(dir.portadas(), ["abc.png"], "sin .tmp de sobra");
        assert_eq!(repo.leer("portadas/abc.png"), Some(png.clone()));
        assert_eq!(repo.leer(r"portadas\abc.png"), Some(png));
        assert_eq!(repo.leer("portadas/no-esta.png"), None);
    }

    #[test]
    fn rutas_no_seguras_no_se_leen() {
        let dir = CarpetaTemporal::nueva();
        let afuera = dir.origen("afuera.png", &imagen_de_prueba(TipoImagen::Png, 50));
        let repo = RepoPortadasDisco::new(dir.datos());
        assert_eq!(repo.leer(&afuera), None, "absoluta");
        assert_eq!(repo.leer("../afuera.png"), None, "con ..");
    }

    #[test]
    fn leer_origen_trae_como_mucho_un_byte_de_mas() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoPortadasDisco::new(dir.datos());
        let grande = dir.origen(
            "grande.png",
            &imagen_de_prueba(TipoImagen::Png, MAX_PORTADA + 500),
        );
        let justa = dir.origen("justa.jpg", &imagen_de_prueba(TipoImagen::Jpg, MAX_PORTADA));

        assert_eq!(repo.leer_origen(&grande).unwrap().len(), MAX_PORTADA + 1);
        assert_eq!(repo.leer_origen(&justa).unwrap().len(), MAX_PORTADA);
    }

    #[test]
    fn origen_que_no_existe_o_es_carpeta_da_imagen_invalida() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoPortadasDisco::new(dir.datos());
        let falta = dir.0.join("falta.png").to_string_lossy().into_owned();
        let carpeta = dir.0.to_string_lossy().into_owned();
        for ruta in [falta.as_str(), carpeta.as_str(), "", "  "] {
            assert!(
                repo.leer_origen(ruta)
                    .unwrap_err()
                    .es(ErrorApp::IMAGEN_INVALIDA),
                "{ruta}"
            );
        }
    }

    #[test]
    fn borrar_deja_solo_la_que_se_conserva_y_sin_archivos_no_falla() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoPortadasDisco::new(dir.datos());
        repo.borrar("abc", None); // todavía no hay carpeta

        for tipo in TipoImagen::TODOS {
            repo.guardar("abc", tipo, &imagen_de_prueba(tipo, 20))
                .unwrap();
        }
        repo.guardar(
            "otro",
            TipoImagen::Png,
            &imagen_de_prueba(TipoImagen::Png, 20),
        )
        .unwrap();

        repo.borrar("abc", Some(TipoImagen::Jpg));
        assert_eq!(dir.portadas(), ["abc.jpg", "otro.png"]);
        repo.borrar("abc", None);
        assert_eq!(dir.portadas(), ["otro.png"]);
    }

    #[test]
    fn un_id_que_no_sirve_no_escribe_ni_borra() {
        let dir = CarpetaTemporal::nueva();
        let repo = RepoPortadasDisco::new(dir.datos());
        let error = repo
            .guardar(
                r"..\fuera",
                TipoImagen::Png,
                &imagen_de_prueba(TipoImagen::Png, 20),
            )
            .unwrap_err();
        assert!(error.es(ErrorApp::FALLO_GUARDAR));
        assert!(!dir.0.join("fuera.png").exists());

        // Un archivo que se llamaría igual que "../datos" no se toca.
        let ajeno = dir.origen("ajeno.png", b"no tocar");
        repo.borrar(r"..\ajeno", None);
        assert_eq!(fs::read(&ajeno).unwrap(), b"no tocar");
    }

    /// De punta a punta con los dos archivos de verdad (en la carpeta
    /// temporal): poner PNG, cambiar a JPG, quitar y borrar el juego.
    #[test]
    fn de_punta_a_punta_con_games_json_y_portadas_en_disco() {
        let dir = CarpetaTemporal::nueva();
        let juegos = Arc::new(RepoJuegosJson::new(dir.datos().join("games.json")));
        juegos
            .guardar(&RepoJuegosMemoria::juego("charmap", "Charmap", r"C:\x.exe"))
            .unwrap();
        juegos
            .guardar(&RepoJuegosMemoria::juego("otro", "Otro", r"C:\y.exe"))
            .unwrap();
        let portadas = Arc::new(RepoPortadasDisco::new(dir.datos()));
        let sesion = Arc::new(RepoSesionMemoria::default());
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            sesion.clone(),
            Arc::new(LanzadorSimulado::new(&[])),
            portadas.clone(),
            Arc::new(SteamSimulado::con_juegos()),
            Arc::new(ControlSesion::new()),
        );
        let consultas = Consultas::new(
            Arc::new(PantallaSimulada::new()),
            sesion,
            juegos.clone(),
            portadas,
        );
        let png = dir.origen("tapa.png", &imagen_de_prueba(TipoImagen::Png, 40));
        let jpg = dir.origen("tapa.jpg", &imagen_de_prueba(TipoImagen::Jpg, 40));

        let juego = gestionar.poner_portada("charmap", &png).unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/charmap.png"));
        assert_eq!(dir.portadas(), ["charmap.png"]);
        let url = consultas.leer_portada("charmap").unwrap().unwrap();
        assert!(url.starts_with("data:image/png;base64,iVBORw0KGg"), "{url}");

        gestionar.poner_portada("otro", &jpg).unwrap();
        let juego = gestionar.poner_portada("charmap", &jpg).unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/charmap.jpg"));
        assert_eq!(dir.portadas(), ["charmap.jpg", "otro.jpg"]);
        assert_eq!(juegos.buscar("charmap").unwrap(), Some(juego));

        let juego = gestionar.quitar_portada("charmap").unwrap();
        assert_eq!(juego.portada, None);
        assert_eq!(dir.portadas(), ["otro.jpg"]);
        assert_eq!(consultas.leer_portada("charmap").unwrap(), None);

        gestionar.borrar("otro").unwrap();
        assert!(dir.portadas().is_empty());
        // El origen del usuario nunca se toca.
        assert!(Path::new(&png).exists() && Path::new(&jpg).exists());
    }
}
