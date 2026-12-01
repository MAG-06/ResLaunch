use std::sync::Mutex;

use super::{RepoJuegosMemoria, bloquear};
use crate::puertos::SelectorArchivos;

/// `SelectorArchivos` falso: no abre ninguna ventana. Devuelve siempre
/// [`RepoJuegosMemoria::RUTA_DEMO`] (que el lanzador simulado da por
/// existente) o, si se fuerza, `None` como si el usuario cancelara.
#[derive(Default)]
pub struct SelectorArchivosSimulado {
    estado: Mutex<Estado>,
}

#[derive(Default)]
struct Estado {
    cancelar: bool,
    llamadas: usize,
}

impl SelectorArchivosSimulado {
    pub fn new() -> Self {
        Self::default()
    }

    /// Con `true`, `elegir_exe` devuelve `None`.
    pub fn forzar_cancelar(&self, cancelar: bool) {
        bloquear(&self.estado).cancelar = cancelar;
    }

    /// Cuántas veces se "abrió" el diálogo.
    pub fn llamadas(&self) -> usize {
        bloquear(&self.estado).llamadas
    }
}

impl SelectorArchivos for SelectorArchivosSimulado {
    fn elegir_exe(&self) -> Option<String> {
        let mut estado = bloquear(&self.estado);
        estado.llamadas += 1;
        (!estado.cancelar).then(|| RepoJuegosMemoria::RUTA_DEMO.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::adaptadores::simulado::{LanzadorSimulado, RepoSesionMemoria};
    use crate::casos_uso::{ControlSesion, GestionarJuegos};
    use crate::dominio::{JuegoEntrada, MONITOR_PRINCIPAL, Perfil};
    use crate::puertos::{Lanzador, RepoJuegos};

    #[test]
    fn devuelve_la_ruta_demo_o_none_si_se_cancela() {
        let selector = SelectorArchivosSimulado::new();
        assert_eq!(
            selector.elegir_exe().as_deref(),
            Some(RepoJuegosMemoria::RUTA_DEMO)
        );
        selector.forzar_cancelar(true);
        assert_eq!(selector.elegir_exe(), None);
        assert_eq!(selector.llamadas(), 2);
    }

    /// El flujo del modo simulado: elegir el exe y guardar un juego nuevo con
    /// esa ruta (el lanzador simulado la acepta).
    #[test]
    fn la_ruta_elegida_sirve_para_guardar_un_juego() {
        let lanzador = Arc::new(LanzadorSimulado::new(&[RepoJuegosMemoria::RUTA_DEMO]));
        let juegos = Arc::new(RepoJuegosMemoria::con_ejemplos());
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            Arc::new(RepoSesionMemoria::default()),
            lanzador.clone(),
            Arc::new(ControlSesion::new()),
        );

        let ruta = SelectorArchivosSimulado::new().elegir_exe().unwrap();
        assert!(lanzador.existe(&ruta));
        let juego = gestionar
            .guardar(&JuegoEntrada {
                id: None,
                nombre: "Elegido".into(),
                ruta_exe: ruta.clone(),
                argumentos: String::new(),
                proceso_vigilar: String::new(),
                perfil: Perfil {
                    monitor_id: MONITOR_PRINCIPAL.into(),
                    ancho: 1440,
                    alto: 1080,
                    hz: 60,
                },
            })
            .unwrap();

        assert_eq!(juego.ruta_exe, ruta);
        assert_eq!(juegos.listar().unwrap().len(), 3);
    }
}
