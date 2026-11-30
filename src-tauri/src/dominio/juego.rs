//! Juego y su perfil de pantalla.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{ErrorApp, Modo, Monitor};

/// Valor de `perfil.monitor_id` que significa "el monitor principal".
pub const MONITOR_PRINCIPAL: &str = "principal";

/// Un juego de `games.json`.
///
/// `ruta_exe` puede ser el juego o un launcher (p. ej. `steam.exe`) y
/// `proceso_vigilar` es el proceso real del juego; vacío = el nombre de
/// archivo de `ruta_exe`. `argumentos` es la línea de comandos tal cual.
///
/// Al leer, `argumentos`, `proceso_vigilar`, `portada`, `creado` y
/// `actualizado` pueden faltar (se toman vacíos/`null`), para que editar
/// `games.json` a mano sea más fácil. Al escribir siempre van todos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Juego {
    pub id: String,
    pub nombre: String,
    pub ruta_exe: String,
    #[serde(default)]
    pub argumentos: String,
    #[serde(default)]
    pub proceso_vigilar: String,
    #[serde(default)]
    pub portada: Option<String>,
    pub perfil: Perfil,
    #[serde(default)]
    pub creado: String,
    #[serde(default)]
    pub actualizado: String,
}

/// Monitor y modo con que se juega. `monitor_id` es un `DeviceName` o
/// [`MONITOR_PRINCIPAL`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Perfil {
    pub monitor_id: String,
    pub ancho: u32,
    pub alto: u32,
    pub hz: u32,
}

impl Perfil {
    pub fn modo(&self) -> Modo {
        Modo::new(self.ancho, self.alto, self.hz)
    }

    /// Id real del monitor: `"principal"` → el principal de la lista; otro
    /// valor → ese id si está en la lista. `None` si no hay.
    pub fn resolver_monitor(&self, monitores: &[Monitor]) -> Option<String> {
        let encontrado = if self.monitor_id == MONITOR_PRINCIPAL {
            monitores.iter().find(|m| m.principal)
        } else {
            monitores.iter().find(|m| m.id == self.monitor_id)
        };
        encontrado.map(|m| m.id.clone())
    }
}

impl Juego {
    /// Nombre del proceso a vigilar: `proceso_vigilar` o, si está vacío, el
    /// nombre de archivo de `ruta_exe`.
    pub fn proceso_a_vigilar(&self) -> String {
        let propio = self.proceso_vigilar.trim();
        if propio.is_empty() {
            nombre_de_archivo(&self.ruta_exe).to_string()
        } else {
            propio.to_string()
        }
    }

    /// Validación mínima. Error: `DATOS_INVALIDOS` con el nombre del juego.
    pub fn validar(&self) -> Result<(), ErrorApp> {
        let p = &self.perfil;
        let valido = !self.id.trim().is_empty()
            && !self.ruta_exe.trim().is_empty()
            && !p.monitor_id.trim().is_empty()
            && p.ancho > 0
            && p.alto > 0
            && p.hz > 0;
        if valido {
            Ok(())
        } else {
            Err(ErrorApp::juego_invalido(self.nombre_visible()))
        }
    }

    fn nombre_visible(&self) -> &str {
        if self.nombre.trim().is_empty() {
            &self.id
        } else {
            &self.nombre
        }
    }
}

/// Valida cada juego y que no haya `id` repetidos.
pub fn validar_juegos(juegos: &[Juego]) -> Result<(), ErrorApp> {
    let mut ids = HashSet::new();
    for juego in juegos {
        juego.validar()?;
        if !ids.insert(juego.id.as_str()) {
            return Err(ErrorApp::juego_invalido(juego.nombre_visible()));
        }
    }
    Ok(())
}

/// `true` si dos nombres de proceso son el mismo, sin importar mayúsculas.
pub fn mismo_proceso(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Último tramo de una ruta (acepta `\` y `/`, sin depender del sistema).
fn nombre_de_archivo(ruta: &str) -> &str {
    ruta.trim().rsplit(['\\', '/']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn juego() -> Juego {
        Juego {
            id: "brawl".into(),
            nombre: "Brawlhalla".into(),
            ruta_exe: r"E:\steam\steam.exe".into(),
            argumentos: "-applaunch 291550".into(),
            proceso_vigilar: "Brawlhalla.exe".into(),
            portada: None,
            perfil: Perfil {
                monitor_id: MONITOR_PRINCIPAL.into(),
                ancho: 1440,
                alto: 1080,
                hz: 60,
            },
            creado: "2026-11-28T14:05:00Z".into(),
            actualizado: "2026-11-28T14:05:00Z".into(),
        }
    }

    fn monitor(id: &str, principal: bool) -> Monitor {
        Monitor {
            id: id.into(),
            nombre: String::new(),
            principal,
            modo_actual: Modo::new(1920, 1080, 60),
        }
    }

    #[test]
    fn serializa_con_los_campos_del_contrato() {
        assert_eq!(
            serde_json::to_value(juego()).unwrap(),
            json!({
                "id": "brawl",
                "nombre": "Brawlhalla",
                "ruta_exe": r"E:\steam\steam.exe",
                "argumentos": "-applaunch 291550",
                "proceso_vigilar": "Brawlhalla.exe",
                "portada": null,
                "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 60 },
                "creado": "2026-11-28T14:05:00Z",
                "actualizado": "2026-11-28T14:05:00Z"
            })
        );
    }

    #[test]
    fn lee_un_juego_escrito_a_mano_con_lo_minimo() {
        let leido: Juego = serde_json::from_value(json!({
            "id": "charmap",
            "nombre": "Mapa de caracteres",
            "ruta_exe": r"C:\Windows\System32\charmap.exe",
            "perfil": { "monitor_id": "principal", "ancho": 1280, "alto": 720, "hz": 60 }
        }))
        .unwrap();
        assert_eq!(leido.argumentos, "");
        assert_eq!(leido.portada, None);
        assert_eq!(leido.proceso_a_vigilar(), "charmap.exe");
    }

    #[test]
    fn proceso_vigilar_vacio_usa_el_nombre_del_exe() {
        let mut j = juego();
        j.ruta_exe = r"C:\Windows\System32\charmap.exe".into();
        j.proceso_vigilar = "  ".into();
        assert_eq!(j.proceso_a_vigilar(), "charmap.exe");
        j.ruta_exe = "C:/Juegos/demo.exe".into();
        assert_eq!(j.proceso_a_vigilar(), "demo.exe");
        j.proceso_vigilar = "Brawlhalla.exe".into();
        assert_eq!(j.proceso_a_vigilar(), "Brawlhalla.exe");
    }

    #[test]
    fn compara_procesos_sin_importar_mayusculas() {
        assert!(mismo_proceso("Brawlhalla.exe", "BRAWLHALLA.EXE"));
        assert!(mismo_proceso("brawlhalla.exe", " Brawlhalla.exe "));
        assert!(mismo_proceso("Ñandú.exe", "ñANDÚ.EXE"));
        assert!(!mismo_proceso("steam.exe", "Brawlhalla.exe"));
    }

    #[test]
    fn resuelve_principal_y_id_concreto() {
        let monitores = [
            monitor(r"\\.\DISPLAY7", true),
            monitor(r"\\.\DISPLAY2", false),
        ];
        let mut p = juego().perfil;
        assert_eq!(
            p.resolver_monitor(&monitores).as_deref(),
            Some(r"\\.\DISPLAY7")
        );
        p.monitor_id = r"\\.\DISPLAY2".into();
        assert_eq!(
            p.resolver_monitor(&monitores).as_deref(),
            Some(r"\\.\DISPLAY2")
        );
        p.monitor_id = r"\\.\DISPLAY1".into();
        assert_eq!(p.resolver_monitor(&monitores), None);
        p.monitor_id = MONITOR_PRINCIPAL.into();
        assert_eq!(p.resolver_monitor(&[]), None);
    }

    #[test]
    fn validacion_minima_con_el_nombre_del_juego() {
        assert!(validar_juegos(&[juego()]).is_ok());

        let mut sin_exe = juego();
        sin_exe.ruta_exe = " ".into();
        let error = sin_exe.validar().unwrap_err();
        assert!(error.es(ErrorApp::DATOS_INVALIDOS));
        assert!(error.mensaje.contains("«Brawlhalla»"), "{error}");

        let mut sin_hz = juego();
        sin_hz.perfil.hz = 0;
        assert!(sin_hz.validar().is_err());

        let mut sin_id = juego();
        sin_id.id = String::new();
        assert!(sin_id.validar().is_err());

        let repetido = validar_juegos(&[juego(), juego()]).unwrap_err();
        assert!(repetido.es(ErrorApp::DATOS_INVALIDOS));
    }
}
