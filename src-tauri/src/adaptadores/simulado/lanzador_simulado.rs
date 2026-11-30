use std::sync::{Arc, Mutex};

use super::{VigilanteSimulado, bloquear};
use crate::dominio::ErrorApp;
use crate::puertos::Lanzador;

/// `Lanzador` falso: no abre nada. "Existe" lo que está en su lista (sin
/// importar mayúsculas, como en Windows), anota cada lanzamiento y se le
/// puede forzar `FALLO_ABRIR_JUEGO`.
pub struct LanzadorSimulado {
    estado: Mutex<Estado>,
}

struct Estado {
    existentes: Vec<String>,
    fallo: bool,
    lanzados: Vec<(String, String)>,
    vigilante: Option<Arc<VigilanteSimulado>>,
}

impl LanzadorSimulado {
    pub fn new(existentes: &[&str]) -> Self {
        Self {
            estado: Mutex::new(Estado {
                existentes: existentes.iter().map(|r| r.to_string()).collect(),
                fallo: false,
                lanzados: Vec::new(),
                vigilante: None,
            }),
        }
    }

    pub fn forzar_fallo(&self, fallar: bool) {
        bloquear(&self.estado).fallo = fallar;
    }

    /// `(ruta_exe, argumentos)` de cada lanzamiento con éxito, en orden.
    pub fn lanzados(&self) -> Vec<(String, String)> {
        bloquear(&self.estado).lanzados.clone()
    }

    /// Para el modo simulado: cada lanzamiento reinicia el programa del
    /// vigilante, así el juego falso vuelve a aparecer si se juega otra vez.
    pub fn reiniciar_al_lanzar(&self, vigilante: Arc<VigilanteSimulado>) {
        bloquear(&self.estado).vigilante = Some(vigilante);
    }
}

impl Lanzador for LanzadorSimulado {
    fn existe(&self, ruta_exe: &str) -> bool {
        bloquear(&self.estado)
            .existentes
            .iter()
            .any(|r| r.eq_ignore_ascii_case(ruta_exe))
    }

    fn lanzar(&self, ruta_exe: &str, argumentos: &str) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.fallo {
            return Err(ErrorApp::fallo_abrir_juego());
        }
        estado
            .lanzados
            .push((ruta_exe.to_string(), argumentos.to_string()));
        if let Some(vigilante) = &estado.vigilante {
            vigilante.reiniciar();
        }
        Ok(())
    }
}
