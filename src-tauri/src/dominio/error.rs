use std::fmt;

use serde::{Deserialize, Serialize};

/// Error que ve el frontend. Se serializa justo como `{ "codigo", "mensaje" }`.
///
/// `mensaje` va en español, para el usuario, sin rutas ni errores crudos de
/// Windows. El detalle técnico lo escribe cada adaptador en stderr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorApp {
    pub codigo: String,
    pub mensaje: String,
}

impl ErrorApp {
    pub const MONITOR_NO_EXISTE: &'static str = "MONITOR_NO_EXISTE";
    pub const MODO_NO_SOPORTADO: &'static str = "MODO_NO_SOPORTADO";
    pub const FALLO_APLICAR_MODO: &'static str = "FALLO_APLICAR_MODO";
    pub const SESION_ACTIVA: &'static str = "SESION_ACTIVA";
    pub const FALLO_RESTAURAR: &'static str = "FALLO_RESTAURAR";
    pub const DATOS_INVALIDOS: &'static str = "DATOS_INVALIDOS";
    pub const FALLO_GUARDAR: &'static str = "FALLO_GUARDAR";
    pub const JUEGO_NO_EXISTE: &'static str = "JUEGO_NO_EXISTE";
    pub const EXE_NO_EXISTE: &'static str = "EXE_NO_EXISTE";
    pub const FALLO_ABRIR_JUEGO: &'static str = "FALLO_ABRIR_JUEGO";
    pub const PROCESO_NO_DETECTADO: &'static str = "PROCESO_NO_DETECTADO";
    pub const JUEGO_EN_USO: &'static str = "JUEGO_EN_USO";
    pub const IMAGEN_INVALIDA: &'static str = "IMAGEN_INVALIDA";
    pub const FALLO_INICIO: &'static str = "FALLO_INICIO";
    pub const FALLO_STEAM: &'static str = "FALLO_STEAM";

    fn nuevo(codigo: &str, mensaje: &str) -> Self {
        Self {
            codigo: codigo.to_string(),
            mensaje: mensaje.to_string(),
        }
    }

    pub fn monitor_no_existe() -> Self {
        Self::nuevo(
            Self::MONITOR_NO_EXISTE,
            "No se encontró la pantalla elegida. Puede que se haya desconectado.",
        )
    }

    pub fn modo_no_soportado() -> Self {
        Self::nuevo(
            Self::MODO_NO_SOPORTADO,
            "La pantalla no admite esa resolución con esa frecuencia.",
        )
    }

    pub fn fallo_aplicar_modo() -> Self {
        Self::nuevo(
            Self::FALLO_APLICAR_MODO,
            "No se pudo cambiar la resolución de la pantalla.",
        )
    }

    pub fn sesion_activa() -> Self {
        Self::nuevo(
            Self::SESION_ACTIVA,
            "Ya hay una resolución aplicada. Restaura la pantalla antes de aplicar otra.",
        )
    }

    pub fn fallo_restaurar() -> Self {
        Self::nuevo(
            Self::FALLO_RESTAURAR,
            "No se pudo volver a la resolución original. Inténtalo de nuevo.",
        )
    }

    pub fn datos_invalidos() -> Self {
        Self::nuevo(
            Self::DATOS_INVALIDOS,
            "Los datos guardados de la sesión están dañados.",
        )
    }

    pub fn fallo_guardar() -> Self {
        Self::nuevo(
            Self::FALLO_GUARDAR,
            "No se pudieron guardar los datos de la sesión.",
        )
    }

    pub fn juego_no_existe() -> Self {
        Self::nuevo(Self::JUEGO_NO_EXISTE, "Ese juego ya no está en la lista.")
    }

    pub fn exe_no_existe() -> Self {
        Self::nuevo(
            Self::EXE_NO_EXISTE,
            "No se encontró el ejecutable del juego. Revisa la ruta.",
        )
    }

    pub fn fallo_abrir_juego() -> Self {
        Self::nuevo(Self::FALLO_ABRIR_JUEGO, "No se pudo abrir el juego.")
    }

    pub fn proceso_no_detectado() -> Self {
        Self::nuevo(
            Self::PROCESO_NO_DETECTADO,
            "El juego no se abrió a tiempo. Se restauró la pantalla.",
        )
    }

    pub fn juego_en_uso() -> Self {
        Self::nuevo(
            Self::JUEGO_EN_USO,
            "Ese juego se está usando ahora. Detenlo antes de editarlo o borrarlo.",
        )
    }

    /// La portada no existe, no es PNG, JPG ni WebP, o pasa de 2 MB.
    pub fn imagen_invalida() -> Self {
        Self::nuevo(
            Self::IMAGEN_INVALIDA,
            "No se puede usar esa imagen. Tiene que ser PNG, JPG o WebP de hasta 2 MB.",
        )
    }

    /// `FALLO_GUARDAR` al escribir `games.json`.
    pub fn fallo_guardar_juegos() -> Self {
        Self::nuevo(
            Self::FALLO_GUARDAR,
            "No se pudo guardar la lista de juegos.",
        )
    }

    /// `DATOS_INVALIDOS` de un campo que manda el usuario; `mensaje` dice cuál.
    pub fn campo_invalido(mensaje: &str) -> Self {
        Self::nuevo(Self::DATOS_INVALIDOS, mensaje)
    }

    /// `DATOS_INVALIDOS` de `games.json` que no se pudo leer.
    pub fn juegos_danados() -> Self {
        Self::nuevo(Self::DATOS_INVALIDOS, "La lista de juegos está dañada.")
    }

    /// No se pudo leer o cambiar el inicio con Windows (más allá de "la clave
    /// o el valor no existe", que no es error). El detalle va a stderr.
    pub fn fallo_inicio() -> Self {
        Self::nuevo(
            Self::FALLO_INICIO,
            "No se pudo leer o cambiar el inicio con Windows.",
        )
    }

    /// No se pudo leer Steam o el juego ya no está instalado.
    pub fn fallo_steam() -> Self {
        Self::nuevo(
            Self::FALLO_STEAM,
            "No se pudo leer Steam o el juego ya no está instalado.",
        )
    }

    /// `DATOS_INVALIDOS` de un juego concreto (`games.json` se leyó bien).
    pub fn juego_invalido(nombre: &str) -> Self {
        Self {
            codigo: Self::DATOS_INVALIDOS.to_string(),
            mensaje: format!("El juego «{nombre}» tiene datos inválidos."),
        }
    }

    /// `true` si el error tiene ese código.
    pub fn es(&self, codigo: &str) -> bool {
        self.codigo == codigo
    }
}

impl fmt::Display for ErrorApp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.codigo, self.mensaje)
    }
}

impl std::error::Error for ErrorApp {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializa_solo_codigo_y_mensaje() {
        let json = serde_json::to_value(ErrorApp::sesion_activa()).unwrap();
        let objeto = json.as_object().unwrap();
        assert_eq!(objeto.len(), 2);
        assert_eq!(objeto["codigo"], "SESION_ACTIVA");
        assert!(objeto["mensaje"].as_str().unwrap().len() > 10);
    }

    #[test]
    fn cada_constructor_usa_su_codigo() {
        let casos = [
            (ErrorApp::monitor_no_existe(), ErrorApp::MONITOR_NO_EXISTE),
            (ErrorApp::modo_no_soportado(), ErrorApp::MODO_NO_SOPORTADO),
            (ErrorApp::fallo_aplicar_modo(), ErrorApp::FALLO_APLICAR_MODO),
            (ErrorApp::sesion_activa(), ErrorApp::SESION_ACTIVA),
            (ErrorApp::fallo_restaurar(), ErrorApp::FALLO_RESTAURAR),
            (ErrorApp::datos_invalidos(), ErrorApp::DATOS_INVALIDOS),
            (ErrorApp::fallo_guardar(), ErrorApp::FALLO_GUARDAR),
            (ErrorApp::juego_no_existe(), ErrorApp::JUEGO_NO_EXISTE),
            (ErrorApp::exe_no_existe(), ErrorApp::EXE_NO_EXISTE),
            (ErrorApp::fallo_abrir_juego(), ErrorApp::FALLO_ABRIR_JUEGO),
            (
                ErrorApp::proceso_no_detectado(),
                ErrorApp::PROCESO_NO_DETECTADO,
            ),
            (ErrorApp::juegos_danados(), ErrorApp::DATOS_INVALIDOS),
            (ErrorApp::juego_en_uso(), ErrorApp::JUEGO_EN_USO),
            (ErrorApp::imagen_invalida(), ErrorApp::IMAGEN_INVALIDA),
            (ErrorApp::fallo_guardar_juegos(), ErrorApp::FALLO_GUARDAR),
            (
                ErrorApp::campo_invalido("Falta el nombre del juego."),
                ErrorApp::DATOS_INVALIDOS,
            ),
            (ErrorApp::juego_invalido("Brawl"), ErrorApp::DATOS_INVALIDOS),
            (ErrorApp::fallo_inicio(), ErrorApp::FALLO_INICIO),
            (ErrorApp::fallo_steam(), ErrorApp::FALLO_STEAM),
        ];
        for (error, codigo) in casos {
            assert!(error.es(codigo), "{error}");
            assert!(!error.mensaje.is_empty());
            assert!(!error.mensaje.contains('\\'), "sin rutas: {error}");
        }
    }
}
