use serde::{Deserialize, Serialize};

/// La combinación fija del atajo de emergencia, como se muestra al usuario.
pub const COMBINACION_ATAJO: &str = "Ctrl+Alt+Shift+R";

/// Respuesta de `estado_atajo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoAtajo {
    /// `false` si Windows no dejó registrar la combinación (otra app la usa).
    pub registrado: bool,
    pub combinacion: String,
}

impl EstadoAtajo {
    pub fn new(registrado: bool) -> Self {
        Self {
            registrado,
            combinacion: COMBINACION_ATAJO.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializa_como_el_contrato() {
        assert_eq!(
            serde_json::to_value(EstadoAtajo::new(false)).unwrap(),
            serde_json::json!({ "registrado": false, "combinacion": "Ctrl+Alt+Shift+R" })
        );
    }
}
