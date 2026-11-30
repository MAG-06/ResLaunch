use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{ErrorApp, Sesion};
use crate::puertos::RepoSesion;

/// `RepoSesion` en memoria. Imita al de JSON: con datos dañados, `leer` y
/// `guardar` devuelven `DATOS_INVALIDOS`; se le puede forzar `FALLO_GUARDAR`.
#[derive(Default)]
pub struct RepoSesionMemoria {
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    sesion: Option<Sesion>,
    fallo_guardar: bool,
    datos_invalidos: bool,
}

impl RepoSesionMemoria {
    /// Con `true`, `guardar` y `borrar` devuelven `FALLO_GUARDAR`.
    pub fn forzar_fallo_guardar(&self, fallar: bool) {
        bloquear(&self.estado).fallo_guardar = fallar;
    }

    /// Con `true`, se comporta como un `sesion.json` dañado.
    pub fn forzar_datos_invalidos(&self, invalidos: bool) {
        bloquear(&self.estado).datos_invalidos = invalidos;
    }
}

impl RepoSesion for RepoSesionMemoria {
    fn leer(&self) -> Result<Option<Sesion>, ErrorApp> {
        let estado = bloquear(&self.estado);
        if estado.datos_invalidos {
            return Err(ErrorApp::datos_invalidos());
        }
        Ok(estado.sesion.clone())
    }

    fn guardar(&self, sesion: &Sesion) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.datos_invalidos {
            return Err(ErrorApp::datos_invalidos());
        }
        if estado.fallo_guardar {
            return Err(ErrorApp::fallo_guardar());
        }
        estado.sesion = Some(sesion.clone());
        Ok(())
    }

    fn borrar(&self) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.fallo_guardar {
            return Err(ErrorApp::fallo_guardar());
        }
        estado.sesion = None;
        Ok(())
    }
}
