use serde::{Deserialize, Serialize};

/// Modo de pantalla: resolución y frecuencia.
///
/// `Ord` compara por `ancho`, luego `alto` y luego `hz`, así que ordenar
/// y dar la vuelta deja la lista "de mayor a menor".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Modo {
    pub ancho: u32,
    pub alto: u32,
    pub hz: u32,
}

impl Modo {
    pub const fn new(ancho: u32, alto: u32, hz: u32) -> Self {
        Self { ancho, alto, hz }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordena_por_ancho_alto_y_hz() {
        let mut modos = vec![
            Modo::new(1440, 1080, 60),
            Modo::new(1920, 1080, 60),
            Modo::new(1920, 1080, 144),
            Modo::new(1920, 1200, 60),
        ];
        modos.sort();
        assert_eq!(
            modos,
            vec![
                Modo::new(1440, 1080, 60),
                Modo::new(1920, 1080, 60),
                Modo::new(1920, 1080, 144),
                Modo::new(1920, 1200, 60),
            ]
        );
    }

    #[test]
    fn serializa_con_los_nombres_del_contrato() {
        let json = serde_json::to_value(Modo::new(1440, 1080, 60)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "ancho": 1440, "alto": 1080, "hz": 60 })
        );
    }
}
