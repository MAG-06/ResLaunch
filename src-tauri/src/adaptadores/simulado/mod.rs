//! Adaptadores en memoria para los tests y el feature `simulado`.
//! No tocan la pantalla real, ni el disco, ni abren o miran procesos.

mod atajo_simulado;
mod control_ventana_simulado;
mod inicio_simulado;
mod lanzador_simulado;
mod notificador_memoria;
mod pantalla_simulada;
mod repo_juegos_memoria;
mod repo_portadas_memoria;
mod repo_sesion_memoria;
mod selector_archivos_simulado;
mod steam_simulado;
mod ventanas_simulado;
mod vigilante_simulado;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub use atajo_simulado::AtajoSimulado;
pub use control_ventana_simulado::ControlVentanaSimulado;
pub use inicio_simulado::{InicioSimulado, RUTA_EXE_DEMO};
pub use lanzador_simulado::LanzadorSimulado;
pub use notificador_memoria::NotificadorMemoria;
pub use pantalla_simulada::{Llamadas, PantallaSimulada};
pub use repo_juegos_memoria::RepoJuegosMemoria;
pub use repo_portadas_memoria::RepoPortadasMemoria;
pub use repo_sesion_memoria::RepoSesionMemoria;
pub use selector_archivos_simulado::SelectorArchivosSimulado;
pub use steam_simulado::{
    APPID_BALDURS, APPID_HALF_LIFE, APPID_PORTAL, EXE_DEMO, Modo as ModoSteamSimulado,
    RUTA_STEAM_SIMULADO, SteamSimulado,
};
pub use ventanas_simulado::VentanasSimulado;
pub use vigilante_simulado::{Vida, VigilanteSimulado};

/// Bloquea el `Mutex` aunque otro hilo haya entrado en pánico con él.
fn bloquear<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
