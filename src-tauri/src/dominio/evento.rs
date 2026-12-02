//! Eventos que el backend manda al frontend.
//!
//! El nombre va en kebab-case ([`Evento::nombre`]) y el payload en
//! snake_case. `Evento` se serializa *sin* etiqueta: lo que sale es justo el
//! payload, así el adaptador de Tauri solo hace `emit(nombre, &evento)`.

use serde::{Deserialize, Serialize};

use super::{ErrorApp, Modo};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Evento {
    SesionIniciada(SesionIniciada),
    JuegoDetectado(JuegoDetectado),
    JuegoCerrado(JuegoCerrado),
    ModoRestaurado(ModoRestaurado),
    Error(ErrorApp),
    SalirSolicitado(SalirSolicitado),
}

impl Evento {
    /// Nombre del evento en el contrato.
    pub fn nombre(&self) -> &'static str {
        match self {
            Evento::SesionIniciada(_) => "sesion-iniciada",
            Evento::JuegoDetectado(_) => "juego-detectado",
            Evento::JuegoCerrado(_) => "juego-cerrado",
            Evento::ModoRestaurado(_) => "modo-restaurado",
            Evento::Error(_) => "error",
            Evento::SalirSolicitado(_) => "salir-solicitado",
        }
    }

    pub fn modo_restaurado(motivo: Motivo, modo: Modo) -> Self {
        Evento::ModoRestaurado(ModoRestaurado { motivo, modo })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SesionIniciada {
    pub juego_id: String,
    pub monitor_id: String,
    pub modo_aplicado: Modo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JuegoDetectado {
    pub juego_id: String,
    pub pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JuegoCerrado {
    pub juego_id: String,
}

/// "Salir" desde la bandeja con una sesión activa: React tiene que
/// confirmar y llamar a `salir`. Payload vacío (`{}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalirSolicitado {}

/// `modo` es el modo que quedó en el monitor después de restaurar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModoRestaurado {
    pub motivo: Motivo,
    pub modo: Modo,
}

/// Por qué se restauró la pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    Arranque,
    Detener,
    JuegoCerrado,
    Error,
    /// `sesion.json` estaba dañado: se volvió al modo del registro.
    SesionDanada,
    /// Atajo de emergencia (`Ctrl+Alt+Shift+R`).
    Atajo,
    /// "Restaurar pantalla" desde la bandeja (sesión de "Aplicar").
    Restaurar,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn nombres_en_kebab_case() {
        let modo = Modo::new(1920, 1080, 60);
        let casos = [
            (
                Evento::SesionIniciada(SesionIniciada {
                    juego_id: "a".into(),
                    monitor_id: "m".into(),
                    modo_aplicado: modo,
                }),
                "sesion-iniciada",
            ),
            (
                Evento::JuegoDetectado(JuegoDetectado {
                    juego_id: "a".into(),
                    pid: 1,
                }),
                "juego-detectado",
            ),
            (
                Evento::JuegoCerrado(JuegoCerrado {
                    juego_id: "a".into(),
                }),
                "juego-cerrado",
            ),
            (
                Evento::modo_restaurado(Motivo::Arranque, modo),
                "modo-restaurado",
            ),
            (Evento::Error(ErrorApp::fallo_restaurar()), "error"),
            (
                Evento::SalirSolicitado(SalirSolicitado {}),
                "salir-solicitado",
            ),
        ];
        for (evento, nombre) in casos {
            assert_eq!(evento.nombre(), nombre);
        }
    }

    #[test]
    fn el_payload_va_sin_etiqueta_y_en_snake_case() {
        let evento = Evento::modo_restaurado(Motivo::JuegoCerrado, Modo::new(1920, 1080, 60));
        assert_eq!(
            serde_json::to_value(&evento).unwrap(),
            json!({ "motivo": "juego_cerrado", "modo": { "ancho": 1920, "alto": 1080, "hz": 60 } })
        );

        let evento = Evento::SesionIniciada(SesionIniciada {
            juego_id: "brawl".into(),
            monitor_id: r"\\.\DISPLAY1".into(),
            modo_aplicado: Modo::new(1440, 1080, 60),
        });
        assert_eq!(
            serde_json::to_value(&evento).unwrap(),
            json!({
                "juego_id": "brawl",
                "monitor_id": r"\\.\DISPLAY1",
                "modo_aplicado": { "ancho": 1440, "alto": 1080, "hz": 60 }
            })
        );

        assert_eq!(
            serde_json::to_value(Evento::SalirSolicitado(SalirSolicitado {})).unwrap(),
            json!({})
        );

        let evento = Evento::Error(ErrorApp::fallo_restaurar());
        let valor = serde_json::to_value(&evento).unwrap();
        assert_eq!(valor["codigo"], "FALLO_RESTAURAR");
        assert_eq!(valor.as_object().unwrap().len(), 2);
    }

    #[test]
    fn motivos_del_contrato() {
        let motivos: Vec<serde_json::Value> = [
            Motivo::Arranque,
            Motivo::Detener,
            Motivo::JuegoCerrado,
            Motivo::Error,
            Motivo::SesionDanada,
            Motivo::Atajo,
            Motivo::Restaurar,
        ]
        .iter()
        .map(|m| serde_json::to_value(m).unwrap())
        .collect();
        assert_eq!(
            motivos,
            vec![
                json!("arranque"),
                json!("detener"),
                json!("juego_cerrado"),
                json!("error"),
                json!("sesion_danada"),
                json!("atajo"),
                json!("restaurar")
            ]
        );
    }
}
