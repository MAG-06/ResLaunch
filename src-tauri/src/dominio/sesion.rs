use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Modo;

/// Sesión de cambio de pantalla. Es lo que se guarda en `sesion.json`.
///
/// En una sesión inactiva todos los campos menos `activa` van en `null`.
/// `juego_id` es `null` si la sesión salió de `aplicar_modo` y no de `jugar`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sesion {
    pub activa: bool,
    pub juego_id: Option<String>,
    pub monitor_id: Option<String>,
    pub modo_original: Option<Modo>,
    pub modo_aplicado: Option<Modo>,
    /// Fecha y hora de inicio en ISO 8601 (UTC), p. ej. `2026-11-28T14:05:00Z`.
    pub iniciada: Option<String>,
}

impl Sesion {
    pub fn inactiva() -> Self {
        Self {
            activa: false,
            juego_id: None,
            monitor_id: None,
            modo_original: None,
            modo_aplicado: None,
            iniciada: None,
        }
    }

    pub fn nueva(
        monitor_id: impl Into<String>,
        modo_original: Modo,
        modo_aplicado: Modo,
        iniciada: String,
    ) -> Self {
        Self {
            activa: true,
            juego_id: None,
            monitor_id: Some(monitor_id.into()),
            modo_original: Some(modo_original),
            modo_aplicado: Some(modo_aplicado),
            iniciada: Some(iniciada),
        }
    }

    /// La misma sesión, iniciada por un juego.
    pub fn con_juego(mut self, juego_id: Option<String>) -> Self {
        self.juego_id = juego_id;
        self
    }
}

/// Formatea un instante como ISO 8601 en UTC (`AAAA-MM-DDTHH:MM:SSZ`).
/// Se hace a mano para no agregar una dependencia de fechas.
pub fn iso8601_utc(instante: SystemTime) -> String {
    let segundos = instante
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dias = (segundos / 86_400) as i64;
    let resto = segundos % 86_400;
    let (hora, minuto, segundo) = (resto / 3_600, (resto % 3_600) / 60, resto % 60);
    let (anio, mes, dia) = fecha_desde_dias(dias);
    format!("{anio:04}-{mes:02}-{dia:02}T{hora:02}:{minuto:02}:{segundo:02}Z")
}

/// Días desde 1970-01-01 → (año, mes, día). Algoritmo `civil_from_days`
/// de Howard Hinnant (calendario gregoriano proléptico).
fn fecha_desde_dias(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let dia_de_era = z.rem_euclid(146_097);
    let anio_de_era =
        (dia_de_era - dia_de_era / 1_460 + dia_de_era / 36_524 - dia_de_era / 146_096) / 365;
    let dia_del_anio = dia_de_era - (365 * anio_de_era + anio_de_era / 4 - anio_de_era / 100);
    let mp = (5 * dia_del_anio + 2) / 153;
    let dia = (dia_del_anio - (153 * mp + 2) / 5 + 1) as u32;
    let mes = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let anio = anio_de_era + era * 400 + i64::from(mes <= 2);
    (anio, mes, dia)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn en(segundos: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(segundos)
    }

    #[test]
    fn iso8601_fechas_conocidas() {
        assert_eq!(iso8601_utc(en(0)), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601_utc(en(951_782_400)), "2000-02-29T00:00:00Z");
        assert_eq!(iso8601_utc(en(1_700_000_000)), "2023-11-14T22:13:20Z");
        assert_eq!(iso8601_utc(en(1_798_761_599)), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn inactiva_serializa_con_nulls() {
        let json = serde_json::to_value(Sesion::inactiva()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "activa": false,
                "juego_id": null,
                "monitor_id": null,
                "modo_original": null,
                "modo_aplicado": null,
                "iniciada": null
            })
        );
    }

    #[test]
    fn activa_serializa_en_snake_case_y_vuelve_igual() {
        let sesion = Sesion::nueva(
            r"\\.\DISPLAY1",
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-28T14:05:00Z".to_string(),
        );
        let json = serde_json::to_value(&sesion).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "activa": true,
                "juego_id": null,
                "monitor_id": r"\\.\DISPLAY1",
                "modo_original": { "ancho": 1920, "alto": 1080, "hz": 60 },
                "modo_aplicado": { "ancho": 1440, "alto": 1080, "hz": 60 },
                "iniciada": "2026-11-28T14:05:00Z"
            })
        );
        let de_vuelta: Sesion = serde_json::from_value(json).unwrap();
        assert_eq!(de_vuelta, sesion);
    }
}
