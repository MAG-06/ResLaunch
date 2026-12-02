use std::collections::BTreeMap;
use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{
    ErrorApp, MAX_PORTADA, TipoImagen, id_sirve_para_archivo, ruta_portada, ruta_relativa_segura,
};
use crate::puertos::RepoPortadas;

/// `RepoPortadas` en memoria. "Archivos de origen" (lo que el usuario
/// elegiría) y portadas guardadas viven en mapas; nada toca el disco. Se le
/// puede forzar `FALLO_GUARDAR`. Lo guardado se pierde al cerrar.
pub struct RepoPortadasMemoria {
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    /// Ruta completa → bytes.
    origenes: BTreeMap<String, Vec<u8>>,
    /// Ruta relativa (`portadas/<id>.<ext>`) → bytes.
    guardadas: BTreeMap<String, Vec<u8>>,
    fallo_guardar: bool,
}

impl RepoPortadasMemoria {
    /// La imagen que "elige" el selector simulado.
    pub const RUTA_DEMO: &'static str = r"C:\Imagenes\portada-demo.png";

    /// PNG válido de 1×1 (un píxel rojo).
    pub const PNG_DEMO: [u8; 69] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xB8,
        0xA0, 0xA0, 0x00, 0x00, 0x02, 0xD4, 0x01, 0x11, 0xF2, 0xA2, 0x0C, 0xFA, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    /// Vacío: sin orígenes ni portadas.
    pub fn new() -> Self {
        Self {
            estado: Mutex::new(Estado::default()),
        }
    }

    /// Con [`Self::RUTA_DEMO`] → [`Self::PNG_DEMO`] como origen.
    pub fn con_demo() -> Self {
        let repo = Self::new();
        repo.poner_origen(Self::RUTA_DEMO, &Self::PNG_DEMO);
        repo
    }

    /// Agrega un "archivo" que el usuario podría elegir.
    pub fn poner_origen(&self, ruta: &str, bytes: &[u8]) {
        bloquear(&self.estado)
            .origenes
            .insert(ruta.to_string(), bytes.to_vec());
    }

    /// Deja una portada "en disco" sin pasar por `guardar` (p. ej. una
    /// escrita a mano).
    pub fn poner_guardada(&self, ruta_relativa: &str, bytes: &[u8]) {
        bloquear(&self.estado)
            .guardadas
            .insert(ruta_relativa.replace('\\', "/"), bytes.to_vec());
    }

    /// Rutas relativas guardadas, en orden.
    pub fn guardadas(&self) -> Vec<String> {
        bloquear(&self.estado).guardadas.keys().cloned().collect()
    }

    /// Bytes de una portada guardada.
    pub fn guardada(&self, ruta_relativa: &str) -> Option<Vec<u8>> {
        bloquear(&self.estado).guardadas.get(ruta_relativa).cloned()
    }

    /// Con `true`, `guardar` devuelve `FALLO_GUARDAR` sin cambiar nada.
    pub fn forzar_fallo_guardar(&self, fallar: bool) {
        bloquear(&self.estado).fallo_guardar = fallar;
    }
}

impl Default for RepoPortadasMemoria {
    fn default() -> Self {
        Self::new()
    }
}

/// Como en disco: como mucho `MAX_PORTADA + 1` bytes.
fn limitado(bytes: &[u8]) -> Vec<u8> {
    bytes[..bytes.len().min(MAX_PORTADA + 1)].to_vec()
}

impl RepoPortadas for RepoPortadasMemoria {
    fn leer_origen(&self, ruta: &str) -> Result<Vec<u8>, ErrorApp> {
        bloquear(&self.estado)
            .origenes
            .get(ruta)
            .map(|bytes| limitado(bytes))
            .ok_or_else(ErrorApp::imagen_invalida)
    }

    fn guardar(&self, id: &str, tipo: TipoImagen, bytes: &[u8]) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.fallo_guardar || !id_sirve_para_archivo(id) {
            return Err(ErrorApp::fallo_guardar_juegos());
        }
        estado
            .guardadas
            .insert(ruta_portada(id, tipo), bytes.to_vec());
        Ok(())
    }

    fn leer(&self, ruta_relativa: &str) -> Option<Vec<u8>> {
        if !ruta_relativa_segura(ruta_relativa) {
            return None;
        }
        let clave = ruta_relativa.replace('\\', "/");
        bloquear(&self.estado)
            .guardadas
            .get(&clave)
            .map(|bytes| limitado(bytes))
    }

    fn borrar(&self, id: &str, conservar: Option<TipoImagen>) {
        if !id_sirve_para_archivo(id) {
            return;
        }
        let mut estado = bloquear(&self.estado);
        for tipo in TipoImagen::TODOS {
            if Some(tipo) != conservar {
                estado.guardadas.remove(&ruta_portada(id, tipo));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dominio::revisar_imagen;

    #[test]
    fn la_demo_es_un_png_valido() {
        let repo = RepoPortadasMemoria::con_demo();
        let bytes = repo.leer_origen(RepoPortadasMemoria::RUTA_DEMO).unwrap();
        assert_eq!(revisar_imagen(&bytes), Ok(TipoImagen::Png));
        assert!(
            repo.leer_origen(r"C:\otra.png")
                .unwrap_err()
                .es(ErrorApp::IMAGEN_INVALIDA)
        );
    }

    #[test]
    fn guarda_lee_y_borra_como_en_disco() {
        let repo = RepoPortadasMemoria::new();
        repo.guardar("abc", TipoImagen::Png, b"png").unwrap();
        repo.guardar("abc", TipoImagen::Webp, b"webp").unwrap();
        assert_eq!(repo.leer(r"portadas\abc.png"), Some(b"png".to_vec()));
        assert_eq!(repo.leer("../portadas/abc.png"), None);

        repo.borrar("abc", Some(TipoImagen::Webp));
        assert_eq!(repo.guardadas(), ["portadas/abc.webp"]);

        repo.forzar_fallo_guardar(true);
        assert!(
            repo.guardar("abc", TipoImagen::Jpg, b"jpg")
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert_eq!(repo.guardadas(), ["portadas/abc.webp"]);
    }
}
