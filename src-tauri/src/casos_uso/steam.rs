//! Consultas de solo lectura de Steam y de las ventanas abiertas. Ninguna
//! toma el turno.
//!
//! - `listar_juegos_steam`: la biblioteca tal cual la da el puerto.
//! - `leer_portada_steam`: valida el `appid` (`DATOS_INVALIDOS`), pide los
//!   bytes y los pasa a data URL con las mismas reglas que `leer_portada`
//!   (`None` si no hay, no es imagen válida o pasa de 2 MB).
//! - `listar_ventanas`: las ventanas abiertas, ya ordenadas por el puerto.

use std::sync::Arc;

use crate::dominio::{BibliotecaSteam, ErrorApp, Ventana, appid_valido, data_url, revisar_imagen};
use crate::puertos::{Steam, Ventanas};

pub struct ConsultasSteam {
    steam: Arc<dyn Steam + Send + Sync>,
    ventanas: Arc<dyn Ventanas + Send + Sync>,
}

impl ConsultasSteam {
    pub fn new(
        steam: Arc<dyn Steam + Send + Sync>,
        ventanas: Arc<dyn Ventanas + Send + Sync>,
    ) -> Self {
        Self { steam, ventanas }
    }

    /// Los juegos instalados de Steam. Error: `FALLO_STEAM`.
    pub fn listar_juegos_steam(&self) -> Result<BibliotecaSteam, ErrorApp> {
        self.steam.biblioteca()
    }

    /// La portada de Steam como data URL, o `None`. Error: `DATOS_INVALIDOS`
    /// si el `appid` no es solo dígitos.
    pub fn leer_portada_steam(&self, appid: &str) -> Result<Option<String>, ErrorApp> {
        if !appid_valido(appid) {
            registrar!("[steam] appid inválido al leer la portada");
            return Err(ErrorApp::campo_invalido(
                "El identificador de Steam no es válido.",
            ));
        }
        let Some(bytes) = self.steam.portada(appid) else {
            return Ok(None);
        };
        match revisar_imagen(&bytes) {
            Ok(tipo) => Ok(Some(data_url(tipo, &bytes))),
            Err(motivo) => {
                registrar!("[steam] la portada de {appid} no sirve: {motivo}");
                Ok(None)
            }
        }
    }

    /// Las ventanas abiertas (para el botón "Detectar").
    pub fn listar_ventanas(&self) -> Vec<Ventana> {
        self.ventanas.listar()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{
        APPID_BALDURS, APPID_PORTAL, ModoSteamSimulado, SteamSimulado, VentanasSimulado,
    };

    fn consultas(modo: ModoSteamSimulado) -> ConsultasSteam {
        ConsultasSteam::new(
            Arc::new(SteamSimulado::new(modo)),
            Arc::new(VentanasSimulado::new()),
        )
    }

    #[test]
    fn listar_juegos_da_los_tres() {
        let c = consultas(ModoSteamSimulado::Juegos);
        assert_eq!(c.listar_juegos_steam().unwrap().juegos.len(), 3);
    }

    #[test]
    fn fallo_da_fallo_steam() {
        let c = consultas(ModoSteamSimulado::Fallo);
        assert!(
            c.listar_juegos_steam()
                .unwrap_err()
                .es(ErrorApp::FALLO_STEAM)
        );
    }

    #[test]
    fn portada_valida_da_data_url() {
        let c = consultas(ModoSteamSimulado::Juegos);
        let url = c.leer_portada_steam(APPID_PORTAL).unwrap().unwrap();
        assert!(
            url.starts_with("data:image/png;base64,iVBORw0KGgo"),
            "{url}"
        );
    }

    #[test]
    fn sin_portada_es_null() {
        let c = consultas(ModoSteamSimulado::Juegos);
        assert_eq!(c.leer_portada_steam(APPID_BALDURS).unwrap(), None);
    }

    #[test]
    fn appid_invalido_da_datos_invalidos() {
        let c = consultas(ModoSteamSimulado::Juegos);
        for appid in ["", "40a", " 400"] {
            assert!(
                c.leer_portada_steam(appid)
                    .unwrap_err()
                    .es(ErrorApp::DATOS_INVALIDOS),
                "{appid}"
            );
        }
    }

    #[test]
    fn listar_ventanas_da_la_lista_simulada() {
        let c = consultas(ModoSteamSimulado::Juegos);
        assert_eq!(c.listar_ventanas().len(), 3);
    }
}
