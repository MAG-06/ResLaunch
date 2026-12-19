//! Adaptadores reales de Windows. Ningún test llama a la WinAPI: solo se
//! prueban las funciones puras.

mod activacion;
mod atajo;
pub mod copia_inicial;
mod inicio;
mod inicio_startup;
mod instancia;
mod lanzador;
mod pantalla;
mod paquete;
mod selector_archivos;
mod steam;
mod ventanas;
mod vigilante;

pub use activacion::activacion_oculta;
pub use atajo::AtajoWindows;
pub use inicio::InicioWindows;
pub use inicio_startup::InicioStartup;
pub use instancia::{Instancia, reservar};
pub use lanzador::LanzadorWindows;
pub use pantalla::PantallaWindows;
pub use paquete::{carpeta_datos, hay_paquete};
pub use selector_archivos::SelectorArchivosWindows;
pub use steam::SteamWindows;
pub use ventanas::VentanasWindows;
pub use vigilante::VigilanteWindows;

/// Texto → UTF-16 terminado en 0.
fn a_wide(texto: &str) -> Vec<u16> {
    texto.encode_utf16().chain(Some(0)).collect()
}

/// Buffer UTF-16 de la WinAPI (terminado en 0 o lleno) → texto.
fn desde_wide(buffer: &[u16]) -> String {
    let fin = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..fin])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_ida_y_vuelta() {
        let wide = a_wide(r"\\.\DISPLAY1");
        assert_eq!(wide.last(), Some(&0));
        let mut buffer = [0u16; 32];
        buffer[..wide.len()].copy_from_slice(&wide);
        assert_eq!(desde_wide(&buffer), r"\\.\DISPLAY1");
        assert_eq!(desde_wide(&wide[..3]), r"\\.");
    }
}
