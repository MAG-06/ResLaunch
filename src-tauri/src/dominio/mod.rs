//! Tipos del dominio. No saben nada de Windows, del disco ni de Tauri.
//! Derivan `Serialize`/`Deserialize` y coinciden con el contrato con el front.

mod atajo;
mod bandeja;
mod error;
mod evento;
mod inicio;
mod juego;
mod modo;
mod monitor;
mod portada;
mod sesion;
mod steam;
mod ventana;
mod vigilancia;

pub use atajo::{COMBINACION_ATAJO, EstadoAtajo};
pub use bandeja::{AccionSalir, ItemBandeja, TipoSesion};
pub use error::ErrorApp;
pub use evento::{
    Evento, JuegoCerrado, JuegoDetectado, ModoRestaurado, Motivo, SalirSolicitado, SesionIniciada,
};
pub use inicio::{
    ARG_MINIMIZADO, Aprobacion, EstadoInicio, EstadoTarea, NOMBRE_ENTRADA, aprobacion_de_bytes,
    comando_run, comando_run_cabe, derivar_estado, es_nuestra_entrada, estado_inicio_de_tarea,
};
pub use juego::{
    Juego, JuegoEntrada, MONITOR_PRINCIPAL, Perfil, mismo_proceso, poner_juego, quitar_juego,
    validar_juegos,
};
pub use modo::Modo;
pub use monitor::{Monitor, numerar_monitores};
#[cfg(test)]
pub use portada::imagen_de_prueba;
pub use portada::{
    CARPETA_PORTADAS, MAX_PORTADA, MotivoImagen, TipoImagen, data_url, id_sirve_para_archivo,
    revisar_imagen, ruta_portada, ruta_relativa_segura, tipo_de_ruta_propia,
};
pub use sesion::{LecturaSesion, Sesion, iso8601_utc};
pub use steam::{
    BibliotecaSteam, EstadoBiblioteca, JuegoSteam, ManifiestoAcf, appid_valido, candidatos_portada,
    es_juego, installdir_seguro, leer_manifiesto, rutas_de_bibliotecas,
};
pub use ventana::{Ventana, ordenar_sin_repetidas};
pub use vigilancia::{
    ConjuntoJuego, appid_de_lanzamiento, exes_sin_ayudantes, genericos_en, procesos_del_juego,
};
