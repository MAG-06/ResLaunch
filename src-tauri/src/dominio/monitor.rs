use serde::{Deserialize, Serialize};

use super::Modo;

/// Monitor conectado al escritorio.
///
/// `id` es el `DeviceName` de Windows (p. ej. `\\.\DISPLAY1`) y `nombre`
/// es "Pantalla N" según la posición en la lista (ver [`numerar_monitores`]).
/// `modelo` es el nombre amigable del monitor según el EDID (p. ej.
/// "AOC 24G2"), o `None` si Windows no lo da; se serializa como `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    pub id: String,
    pub nombre: String,
    pub principal: bool,
    pub modo_actual: Modo,
    pub modelo: Option<String>,
}

/// Ordena y nombra los monitores según el contrato con el front: el principal va
/// primero, los demás siguen en el orden de entrada (el de Windows), y cada
/// uno se llama "Pantalla N" por su posición, empezando en 1. El número de
/// `DISPLAYn` no importa.
pub fn numerar_monitores(monitores: Vec<Monitor>) -> Vec<Monitor> {
    let (mut lista, otros): (Vec<Monitor>, Vec<Monitor>) =
        monitores.into_iter().partition(|m| m.principal);
    lista.extend(otros);
    for (posicion, monitor) in lista.iter_mut().enumerate() {
        monitor.nombre = format!("Pantalla {}", posicion + 1);
    }
    lista
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, principal: bool) -> Monitor {
        Monitor {
            id: id.to_string(),
            nombre: String::new(),
            principal,
            modo_actual: Modo::new(1920, 1080, 60),
            modelo: None,
        }
    }

    #[test]
    fn serializa_con_los_nombres_del_contrato() {
        let monitor = Monitor {
            id: r"\\.\DISPLAY1".to_string(),
            nombre: "Pantalla 1".to_string(),
            principal: true,
            modo_actual: Modo::new(1920, 1080, 60),
            modelo: Some("AOC 24G2".to_string()),
        };
        let json = serde_json::to_value(&monitor).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": r"\\.\DISPLAY1",
                "nombre": "Pantalla 1",
                "principal": true,
                "modo_actual": { "ancho": 1920, "alto": 1080, "hz": 60 },
                "modelo": "AOC 24G2"
            })
        );
    }

    #[test]
    fn sin_modelo_serializa_null_y_no_lo_omite() {
        let json = serde_json::to_value(monitor(r"\\.\DISPLAY2", false)).unwrap();
        let objeto = json.as_object().unwrap();
        assert!(objeto.contains_key("modelo"));
        assert_eq!(objeto["modelo"], serde_json::Value::Null);
    }

    #[test]
    fn numerar_conserva_el_modelo() {
        let mut con_modelo = monitor(r"\\.\DISPLAY3", false);
        con_modelo.modelo = Some("LG TV".to_string());
        let lista = numerar_monitores(vec![con_modelo, monitor(r"\\.\DISPLAY1", true)]);
        assert_eq!(lista[0].modelo, None);
        assert_eq!(lista[1].id, r"\\.\DISPLAY3");
        assert_eq!(lista[1].modelo.as_deref(), Some("LG TV"));
    }

    #[test]
    fn el_principal_es_pantalla_1_aunque_sea_display7() {
        let lista = numerar_monitores(vec![monitor(r"\\.\DISPLAY7", true)]);
        assert_eq!(lista[0].id, r"\\.\DISPLAY7");
        assert_eq!(lista[0].nombre, "Pantalla 1");
    }

    #[test]
    fn el_principal_va_primero_y_los_demas_en_su_orden() {
        let lista = numerar_monitores(vec![
            monitor(r"\\.\DISPLAY3", false),
            monitor(r"\\.\DISPLAY9", true),
            monitor(r"\\.\DISPLAY1", false),
        ]);
        let ids_y_nombres: Vec<(&str, &str)> = lista
            .iter()
            .map(|m| (m.id.as_str(), m.nombre.as_str()))
            .collect();
        assert_eq!(
            ids_y_nombres,
            vec![
                (r"\\.\DISPLAY9", "Pantalla 1"),
                (r"\\.\DISPLAY3", "Pantalla 2"),
                (r"\\.\DISPLAY1", "Pantalla 3"),
            ]
        );
    }

    #[test]
    fn sin_principal_o_vacia() {
        assert!(numerar_monitores(Vec::new()).is_empty());
        let lista = numerar_monitores(vec![
            monitor(r"\\.\DISPLAY2", false),
            monitor(r"\\.\DISPLAY1", false),
        ]);
        assert_eq!(lista[0].id, r"\\.\DISPLAY2");
        assert_eq!(lista[0].nombre, "Pantalla 1");
        assert_eq!(lista[1].nombre, "Pantalla 2");
    }
}
