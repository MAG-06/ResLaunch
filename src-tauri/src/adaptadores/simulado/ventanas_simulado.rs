//! `Ventanas` simulado: una lista fija de ejemplo, ya ordenada por título.

use crate::dominio::{Ventana, ordenar_sin_repetidas};
use crate::puertos::Ventanas;

#[derive(Default)]
pub struct VentanasSimulado;

impl VentanasSimulado {
    pub fn new() -> Self {
        Self
    }
}

impl Ventanas for VentanasSimulado {
    fn listar(&self) -> Vec<Ventana> {
        ordenar_sin_repetidas(vec![
            Ventana::new("Bloc de notas", "notepad.exe"),
            Ventana::new("Calculadora", "ApplicationFrameHost.exe"),
            Ventana::new("Juego de prueba", "demo.exe"),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn da_una_lista_ordenada_por_titulo() {
        let v = VentanasSimulado::new().listar();
        let titulos: Vec<&str> = v.iter().map(|x| x.titulo.as_str()).collect();
        assert_eq!(titulos, ["Bloc de notas", "Calculadora", "Juego de prueba"]);
    }
}
