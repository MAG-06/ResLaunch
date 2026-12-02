//! Tipos del dominio. No saben nada de Windows, del disco ni de Tauri.
//! Derivan `Serialize`/`Deserialize` y coinciden con el contrato con el front.

mod atajo;
mod bandeja;
mod error;
mod evento;
mod juego;
mod modo;
mod monitor;
mod sesion;

pub use atajo::{COMBINACION_ATAJO, EstadoAtajo};
pub use bandeja::{AccionSalir, ItemBandeja, TipoSesion};
pub use error::ErrorApp;
pub use evento::{
    Evento, JuegoCerrado, JuegoDetectado, ModoRestaurado, Motivo, SalirSolicitado, SesionIniciada,
};
pub use juego::{
    Juego, JuegoEntrada, MONITOR_PRINCIPAL, Perfil, mismo_proceso, poner_juego, quitar_juego,
    validar_juegos,
};
pub use modo::Modo;
pub use monitor::{Monitor, numerar_monitores};
pub use sesion::{LecturaSesion, Sesion, iso8601_utc};
