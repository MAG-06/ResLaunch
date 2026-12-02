use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{ErrorApp, LecturaSesion, Sesion};
use crate::puertos::RepoSesion;

/// `RepoSesion` en memoria. Imita al de JSON:
/// - una sesión activa sin `monitor_id` o sin `modo_original` cuenta como
///   dañada, igual que un JSON roto (`forzar_danado`);
/// - con algo dañado, `leer` y `guardar` devuelven `DATOS_INVALIDOS` y solo
///   `apartar_danado` lo quita;
/// - `forzar_datos_invalidos` es "no se puede abrir": `DATOS_INVALIDOS`
///   siempre, sin salida;
/// - se le puede forzar `FALLO_GUARDAR`.
#[derive(Default)]
pub struct RepoSesionMemoria {
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    sesion: Option<Sesion>,
    fallo_guardar: bool,
    no_se_abre: bool,
    danado: bool,
    apartados: usize,
}

impl Estado {
    fn lectura(&self) -> Result<LecturaSesion, ErrorApp> {
        if self.no_se_abre {
            return Err(ErrorApp::datos_invalidos());
        }
        if self.danado {
            return Ok(LecturaSesion::Danada);
        }
        Ok(match &self.sesion {
            None => LecturaSesion::Nada,
            Some(sesion) if !sesion.esta_completa() => LecturaSesion::Danada,
            Some(sesion) => LecturaSesion::Sesion(sesion.clone()),
        })
    }
}

impl RepoSesionMemoria {
    /// Con `true`, `guardar`, `borrar` y `apartar_danado` devuelven
    /// `FALLO_GUARDAR`.
    pub fn forzar_fallo_guardar(&self, fallar: bool) {
        bloquear(&self.estado).fallo_guardar = fallar;
    }

    /// Con `true`, se comporta como un `sesion.json` que no se puede abrir.
    pub fn forzar_datos_invalidos(&self, invalidos: bool) {
        bloquear(&self.estado).no_se_abre = invalidos;
    }

    /// Con `true`, se comporta como un `sesion.json` con JSON roto u otra
    /// forma (hasta que se aparte).
    pub fn forzar_danado(&self, danado: bool) {
        bloquear(&self.estado).danado = danado;
    }

    /// Cuántas veces se apartó algo dañado.
    pub fn apartados(&self) -> usize {
        bloquear(&self.estado).apartados
    }
}

impl RepoSesion for RepoSesionMemoria {
    fn revisar(&self) -> Result<LecturaSesion, ErrorApp> {
        bloquear(&self.estado).lectura()
    }

    fn guardar(&self, sesion: &Sesion) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if !matches!(
            estado.lectura()?,
            LecturaSesion::Nada | LecturaSesion::Sesion(_)
        ) {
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
        estado.danado = false;
        Ok(())
    }

    fn apartar_danado(&self) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.no_se_abre || estado.fallo_guardar {
            return Err(ErrorApp::fallo_guardar());
        }
        estado.sesion = None;
        estado.danado = false;
        estado.apartados += 1;
        Ok(())
    }
}
