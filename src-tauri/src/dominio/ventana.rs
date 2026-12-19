//! Una ventana abierta del sistema, para el botón "Detectar".
//!
//! `proceso` es el nombre del `.exe` (sin ruta); `titulo`, el texto de la
//! barra de la ventana. Se manda al frontend en snake_case, como el resto del
//! contrato.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ventana {
    pub titulo: String,
    pub proceso: String,
}

impl Ventana {
    pub fn new(titulo: &str, proceso: &str) -> Self {
        Self {
            titulo: titulo.to_string(),
            proceso: proceso.to_string(),
        }
    }
}

/// Deja la lista ordenada por título (sin importar mayúsculas) y sin
/// repetidos exactos (mismo título y proceso). Es pura: el adaptador real le
/// pasa lo que juntó de la WinAPI.
pub fn ordenar_sin_repetidas(mut ventanas: Vec<Ventana>) -> Vec<Ventana> {
    ventanas.sort_by(|a, b| {
        a.titulo
            .to_lowercase()
            .cmp(&b.titulo.to_lowercase())
            .then_with(|| a.proceso.to_lowercase().cmp(&b.proceso.to_lowercase()))
            .then_with(|| a.titulo.cmp(&b.titulo))
    });
    ventanas.dedup();
    ventanas
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializa_titulo_y_proceso() {
        assert_eq!(
            serde_json::to_value(Ventana::new("Bloc de notas", "notepad.exe")).unwrap(),
            json!({ "titulo": "Bloc de notas", "proceso": "notepad.exe" })
        );
    }

    #[test]
    fn ordena_por_titulo_sin_mayusculas_y_quita_repetidas() {
        let v = ordenar_sin_repetidas(vec![
            Ventana::new("zeta", "z.exe"),
            Ventana::new("Alfa", "a.exe"),
            Ventana::new("alfa", "a.exe"), // repetida de "Alfa" salvo mayúsculas
            Ventana::new("Alfa", "a.exe"), // repetida exacta
            Ventana::new("beta", "b.exe"),
        ]);
        assert_eq!(
            v,
            vec![
                Ventana::new("Alfa", "a.exe"),
                Ventana::new("alfa", "a.exe"),
                Ventana::new("beta", "b.exe"),
                Ventana::new("zeta", "z.exe"),
            ]
        );
    }

    #[test]
    fn dos_procesos_distintos_con_el_mismo_titulo_no_son_repetidos() {
        let v = ordenar_sin_repetidas(vec![
            Ventana::new("Sin título", "b.exe"),
            Ventana::new("Sin título", "a.exe"),
        ]);
        assert_eq!(
            v,
            vec![
                Ventana::new("Sin título", "a.exe"),
                Ventana::new("Sin título", "b.exe"),
            ]
        );
    }
}
