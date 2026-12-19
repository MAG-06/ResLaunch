//! Decisiones de la bandeja, la X y "Salir" según la sesión. Son funciones
//! puras: el adaptador de Tauri solo las aplica.

use super::{ErrorApp, Sesion};

/// Qué sesión hay, vista desde la ventana y la bandeja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoSesion {
    Ninguna,
    /// Sesión activa con `juego_id` (de `jugar`).
    Juego,
    /// Sesión activa sin `juego_id` (de "Aplicar" / "Probar perfil").
    Aplicar,
    /// `estado_sesion` dio error (datos dañados o no se pueden abrir).
    Danada,
}

impl TipoSesion {
    /// A partir de lo que respondió `estado_sesion`.
    pub fn de(estado: &Result<Sesion, ErrorApp>) -> Self {
        match estado {
            Err(_) => TipoSesion::Danada,
            Ok(sesion) if !sesion.activa => TipoSesion::Ninguna,
            Ok(sesion) if sesion.juego_id.is_some() => TipoSesion::Juego,
            Ok(_) => TipoSesion::Aplicar,
        }
    }

    /// La X de la ventana: durante una sesión de juego la ventana se
    /// destruye y la app sigue en la bandeja; si no, cierra la app.
    pub fn ocultar_al_cerrar(self) -> bool {
        self == TipoSesion::Juego
    }

    /// "Salir" desde la bandeja.
    pub fn al_salir(self) -> AccionSalir {
        match self {
            TipoSesion::Juego | TipoSesion::Aplicar => AccionSalir::Preguntar,
            // Al cerrar, la limpieza de siempre arregla también un dañado.
            TipoSesion::Ninguna | TipoSesion::Danada => AccionSalir::SalirYa,
        }
    }

    /// El ítem del medio del menú de la bandeja.
    pub fn item_bandeja(self) -> ItemBandeja {
        match self {
            TipoSesion::Juego => ItemBandeja {
                texto: "Detener",
                habilitado: true,
            },
            // Con datos dañados, restaurar hace la salida de emergencia.
            TipoSesion::Aplicar | TipoSesion::Danada => ItemBandeja {
                texto: "Restaurar pantalla",
                habilitado: true,
            },
            TipoSesion::Ninguna => ItemBandeja {
                texto: "Restaurar",
                habilitado: false,
            },
        }
    }
}

/// Qué hacer con "Salir".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccionSalir {
    /// Cerrar la app ya (la limpieza va en la salida de siempre).
    SalirYa,
    /// Mostrar la ventana y pedirle a React que confirme (`salir-solicitado`).
    Preguntar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBandeja {
    pub texto: &'static str,
    pub habilitado: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dominio::Modo;

    fn activa(juego: Option<&str>) -> Sesion {
        Sesion::nueva(
            r"\\.\DISPLAY1",
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-30T12:00:00Z".into(),
        )
        .con_juego(juego.map(String::from))
    }

    #[test]
    fn tipo_segun_estado_sesion() {
        assert_eq!(TipoSesion::de(&Ok(Sesion::inactiva())), TipoSesion::Ninguna);
        assert_eq!(
            TipoSesion::de(&Ok(activa(Some("brawl")))),
            TipoSesion::Juego
        );
        assert_eq!(TipoSesion::de(&Ok(activa(None))), TipoSesion::Aplicar);
        assert_eq!(
            TipoSesion::de(&Err(ErrorApp::datos_invalidos())),
            TipoSesion::Danada
        );
    }

    #[test]
    fn item_del_menu_segun_la_sesion() {
        let casos = [
            (TipoSesion::Juego, "Detener", true),
            (TipoSesion::Aplicar, "Restaurar pantalla", true),
            (TipoSesion::Danada, "Restaurar pantalla", true),
            (TipoSesion::Ninguna, "Restaurar", false),
        ];
        for (tipo, texto, habilitado) in casos {
            assert_eq!(
                tipo.item_bandeja(),
                ItemBandeja { texto, habilitado },
                "{tipo:?}"
            );
        }
    }

    #[test]
    fn la_x_oculta_solo_con_sesion_de_juego() {
        assert!(TipoSesion::Juego.ocultar_al_cerrar());
        for tipo in [TipoSesion::Aplicar, TipoSesion::Ninguna, TipoSesion::Danada] {
            assert!(!tipo.ocultar_al_cerrar(), "{tipo:?}");
        }
    }

    #[test]
    fn salir_pregunta_solo_con_sesion() {
        assert_eq!(TipoSesion::Juego.al_salir(), AccionSalir::Preguntar);
        assert_eq!(TipoSesion::Aplicar.al_salir(), AccionSalir::Preguntar);
        assert_eq!(TipoSesion::Ninguna.al_salir(), AccionSalir::SalirYa);
        assert_eq!(TipoSesion::Danada.al_salir(), AccionSalir::SalirYa);
    }
}
