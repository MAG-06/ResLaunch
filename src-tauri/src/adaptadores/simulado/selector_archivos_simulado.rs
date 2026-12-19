use std::sync::Mutex;

use super::{RepoJuegosMemoria, RepoPortadasMemoria, bloquear};
use crate::puertos::SelectorArchivos;

/// `SelectorArchivos` falso: no abre ninguna ventana. `elegir_exe` devuelve
/// siempre [`RepoJuegosMemoria::RUTA_DEMO`] (que el lanzador simulado da por
/// existente) y `elegir_imagen`, [`RepoPortadasMemoria::RUTA_DEMO`] (que el
/// repo de portadas simulado tiene como PNG). Si se fuerza, `None` como si
/// el usuario cancelara.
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

    /// Con `true`, `elegir_exe` y `elegir_imagen` devuelven `None`.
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
        self.elegir(RepoJuegosMemoria::RUTA_DEMO)
    }

    fn elegir_imagen(&self) -> Option<String> {
        self.elegir(RepoPortadasMemoria::RUTA_DEMO)
    }
}

impl SelectorArchivosSimulado {
    fn elegir(&self, ruta: &str) -> Option<String> {
        let mut estado = bloquear(&self.estado);
        estado.llamadas += 1;
        (!estado.cancelar).then(|| ruta.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::adaptadores::simulado::{LanzadorSimulado, RepoSesionMemoria, SteamSimulado};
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

    #[test]
    fn elegir_imagen_devuelve_la_portada_demo_o_none() {
        let selector = SelectorArchivosSimulado::new();
        assert_eq!(
            selector.elegir_imagen().as_deref(),
            Some(RepoPortadasMemoria::RUTA_DEMO)
        );
        selector.forzar_cancelar(true);
        assert_eq!(selector.elegir_imagen(), None);
        assert_eq!(selector.llamadas(), 2);
    }

    /// El flujo del modo simulado: elegir la imagen y ponerla de portada.
    #[test]
    fn la_imagen_elegida_sirve_de_portada() {
        let gestionar = GestionarJuegos::new(
            Arc::new(RepoJuegosMemoria::con_ejemplos()),
            Arc::new(RepoSesionMemoria::default()),
            Arc::new(LanzadorSimulado::new(&[])),
            Arc::new(RepoPortadasMemoria::con_demo()),
            Arc::new(SteamSimulado::con_juegos()),
            Arc::new(ControlSesion::new()),
        );
        let ruta = SelectorArchivosSimulado::new().elegir_imagen().unwrap();
        let juego = gestionar
            .poner_portada(RepoJuegosMemoria::ID_DEMO, &ruta)
            .unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/juego-demo.png"));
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
            Arc::new(RepoPortadasMemoria::new()),
            Arc::new(SteamSimulado::con_juegos()),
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
