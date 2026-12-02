use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{ErrorApp, Modo, Monitor, numerar_monitores};
use crate::puertos::Pantalla;

/// Pantalla falsa: un monitor principal `\\.\DISPLAY1` a 1920x1080@60
/// (también es su modo del registro), con el modelo [`Self::MODELO_PRINCIPAL`].
/// Los monitores que se agregan con `agregar_monitor` no tienen modelo.
///
/// Su lista de modos viene a propósito desordenada y con un repetido, como
/// la daría Windows. Para los tests se le pueden forzar fallos, quitar o
/// agregar monitores, cambiar el `DeviceName` (DISPLAY1 → DISPLAY7) y
/// contar cuántas veces se llamó a cada operación.
pub struct PantallaSimulada {
    estado: Mutex<Estado>,
}

struct Estado {
    monitores: Vec<MonitorSimulado>,
    fallo_aplicar: Option<ErrorApp>,
    fallo_restaurar: bool,
    fallo_registro: bool,
    cambios: usize,
    llamadas: Llamadas,
}

/// Cuántas veces se llamó a cada operación que cambia el modo (con éxito o no).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Llamadas {
    pub aplicar: usize,
    pub restaurar: usize,
    pub registro: usize,
}

struct MonitorSimulado {
    id: String,
    principal: bool,
    modo_actual: Modo,
    modo_registro: Modo,
    modos: Vec<Modo>,
    modelo: Option<String>,
}

impl PantallaSimulada {
    pub const ID_PRINCIPAL: &'static str = r"\\.\DISPLAY1";
    pub const MODELO_PRINCIPAL: &'static str = "Monitor Simulado 24";

    pub fn new() -> Self {
        let modos = vec![
            Modo::new(1280, 720, 60),
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            Modo::new(1024, 768, 60),
            Modo::new(1920, 1080, 144),
            Modo::new(1920, 1080, 60), // repetido (otro bpp en Windows)
        ];
        let principal = MonitorSimulado {
            id: Self::ID_PRINCIPAL.to_string(),
            principal: true,
            modo_actual: Modo::new(1920, 1080, 60),
            modo_registro: Modo::new(1920, 1080, 60),
            modos,
            modelo: Some(Self::MODELO_PRINCIPAL.to_string()),
        };
        Self {
            estado: Mutex::new(Estado {
                monitores: vec![principal],
                fallo_aplicar: None,
                fallo_restaurar: false,
                fallo_registro: false,
                cambios: 0,
                llamadas: Llamadas::default(),
            }),
        }
    }

    /// Con `Some(error)`, `aplicar` devuelve ese error y no cambia nada.
    pub fn forzar_fallo_aplicar(&self, error: Option<ErrorApp>) {
        bloquear(&self.estado).fallo_aplicar = error;
    }

    /// Con `true`, `restaurar` devuelve `FALLO_RESTAURAR` y no cambia nada.
    pub fn forzar_fallo_restaurar(&self, fallar: bool) {
        bloquear(&self.estado).fallo_restaurar = fallar;
    }

    /// Con `true`, `volver_al_registro` devuelve `FALLO_RESTAURAR`.
    pub fn forzar_fallo_registro(&self, fallar: bool) {
        bloquear(&self.estado).fallo_registro = fallar;
    }

    /// Cuántas veces se cambió el modo con éxito (aplicar + restaurar + registro).
    pub fn cambios(&self) -> usize {
        bloquear(&self.estado).cambios
    }

    /// Cuántas veces se llamó a cada operación.
    pub fn llamadas(&self) -> Llamadas {
        bloquear(&self.estado).llamadas
    }

    /// Agrega un monitor secundario (su modo del registro es `modo_actual`).
    pub fn agregar_monitor(&self, id: &str, modo_actual: Modo, modos: Vec<Modo>) {
        bloquear(&self.estado).monitores.push(MonitorSimulado {
            id: id.to_string(),
            principal: false,
            modo_actual,
            modo_registro: modo_actual,
            modos,
            modelo: None,
        });
    }

    /// Cambia el modelo (el nombre del EDID) de un monitor.
    pub fn poner_modelo(&self, id: &str, modelo: Option<&str>) {
        let mut estado = bloquear(&self.estado);
        if let Some(monitor) = estado.buscar(id) {
            monitor.modelo = modelo.map(str::to_string);
        }
    }

    /// Como desconectar el monitor.
    pub fn quitar_monitor(&self, id: &str) {
        bloquear(&self.estado).monitores.retain(|m| m.id != id);
    }

    /// Como reinstalar el driver: el mismo monitor con otro `DeviceName`.
    pub fn cambiar_device_name(&self, viejo: &str, nuevo: &str) {
        let mut estado = bloquear(&self.estado);
        if let Some(monitor) = estado.buscar(viejo) {
            monitor.id = nuevo.to_string();
        }
    }

    /// Cambia el modo actual "por fuera" (p. ej. Windows lo devolvió solo
    /// porque la app se cerró con `CDS_FULLSCREEN`). No cuenta como llamada.
    pub fn fijar_modo_actual(&self, id: &str, modo: Modo) {
        let mut estado = bloquear(&self.estado);
        if let Some(monitor) = estado.buscar(id) {
            monitor.modo_actual = modo;
        }
    }
}

impl Default for PantallaSimulada {
    fn default() -> Self {
        Self::new()
    }
}

impl Estado {
    fn buscar(&mut self, monitor_id: &str) -> Option<&mut MonitorSimulado> {
        self.monitores.iter_mut().find(|m| m.id == monitor_id)
    }
}

impl Pantalla for PantallaSimulada {
    fn monitores(&self) -> Vec<Monitor> {
        let lista = bloquear(&self.estado)
            .monitores
            .iter()
            .map(|m| Monitor {
                id: m.id.clone(),
                nombre: String::new(),
                principal: m.principal,
                modo_actual: m.modo_actual,
                modelo: m.modelo.clone(),
            })
            .collect();
        numerar_monitores(lista)
    }

    fn modos(&self, monitor_id: &str) -> Result<Vec<Modo>, ErrorApp> {
        let mut estado = bloquear(&self.estado);
        let monitor = estado
            .buscar(monitor_id)
            .ok_or_else(ErrorApp::monitor_no_existe)?;
        Ok(monitor.modos.clone())
    }

    fn modo_actual(&self, monitor_id: &str) -> Result<Modo, ErrorApp> {
        let mut estado = bloquear(&self.estado);
        let monitor = estado
            .buscar(monitor_id)
            .ok_or_else(ErrorApp::monitor_no_existe)?;
        Ok(monitor.modo_actual)
    }

    fn aplicar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        estado.llamadas.aplicar += 1;
        if let Some(error) = estado.fallo_aplicar.clone() {
            return Err(error);
        }
        let monitor = estado
            .buscar(monitor_id)
            .ok_or_else(ErrorApp::fallo_aplicar_modo)?;
        if !monitor.modos.contains(modo) {
            return Err(ErrorApp::modo_no_soportado());
        }
        monitor.modo_actual = *modo;
        estado.cambios += 1;
        Ok(())
    }

    fn restaurar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        estado.llamadas.restaurar += 1;
        if estado.fallo_restaurar {
            return Err(ErrorApp::fallo_restaurar());
        }
        let monitor = estado
            .buscar(monitor_id)
            .ok_or_else(ErrorApp::fallo_restaurar)?;
        monitor.modo_actual = *modo;
        estado.cambios += 1;
        Ok(())
    }

    fn volver_al_registro(&self, monitor_id: &str) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        estado.llamadas.registro += 1;
        if estado.fallo_registro {
            return Err(ErrorApp::fallo_restaurar());
        }
        let monitor = estado
            .buscar(monitor_id)
            .ok_or_else(ErrorApp::fallo_restaurar)?;
        monitor.modo_actual = monitor.modo_registro;
        estado.cambios += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;

    #[test]
    fn incluye_1440x1080_y_un_principal() {
        let p = PantallaSimulada::new();
        let monitores = p.monitores();
        assert_eq!(monitores.len(), 1);
        assert!(monitores[0].principal);
        let modos = p.modos(ID).unwrap();
        assert!(modos.contains(&Modo::new(1440, 1080, 60)));
    }

    #[test]
    fn el_principal_trae_modelo_y_el_agregado_null() {
        let p = PantallaSimulada::new();
        p.agregar_monitor(
            r"\\.\DISPLAY2",
            Modo::new(1280, 1024, 60),
            vec![Modo::new(1280, 1024, 60)],
        );
        let monitores = p.monitores();
        assert_eq!(
            monitores[0].modelo.as_deref(),
            Some(PantallaSimulada::MODELO_PRINCIPAL)
        );
        assert_eq!(monitores[1].modelo, None);

        p.poner_modelo(r"\\.\DISPLAY2", Some("LG TV"));
        p.poner_modelo(ID, None);
        let monitores = p.monitores();
        assert_eq!(monitores[0].modelo, None);
        assert_eq!(monitores[1].modelo.as_deref(), Some("LG TV"));
    }

    #[test]
    fn aplicar_y_restaurar_cambian_el_modo_actual() {
        let p = PantallaSimulada::new();
        p.aplicar(ID, &Modo::new(1440, 1080, 60)).unwrap();
        assert_eq!(p.modo_actual(ID).unwrap(), Modo::new(1440, 1080, 60));
        assert_eq!(p.monitores()[0].modo_actual, Modo::new(1440, 1080, 60));
        p.restaurar(ID, &Modo::new(1920, 1080, 60)).unwrap();
        assert_eq!(p.modo_actual(ID).unwrap(), Modo::new(1920, 1080, 60));
        assert_eq!(p.cambios(), 2);
        assert_eq!(
            p.llamadas(),
            Llamadas {
                aplicar: 1,
                restaurar: 1,
                registro: 0
            }
        );
    }

    #[test]
    fn el_principal_se_llama_pantalla_1_aunque_sea_display7() {
        let p = PantallaSimulada::new();
        p.agregar_monitor(
            r"\\.\DISPLAY2",
            Modo::new(1280, 1024, 60),
            vec![Modo::new(1280, 1024, 60)],
        );
        p.cambiar_device_name(ID, r"\\.\DISPLAY7");

        let monitores = p.monitores();

        assert_eq!(monitores[0].id, r"\\.\DISPLAY7");
        assert_eq!(monitores[0].nombre, "Pantalla 1");
        assert!(monitores[0].principal);
        assert_eq!(monitores[1].id, r"\\.\DISPLAY2");
        assert_eq!(monitores[1].nombre, "Pantalla 2");
        assert!(
            p.modo_actual(ID)
                .unwrap_err()
                .es(ErrorApp::MONITOR_NO_EXISTE)
        );
    }

    #[test]
    fn quitar_monitor_y_volver_al_registro() {
        let p = PantallaSimulada::new();
        p.agregar_monitor(
            r"\\.\DISPLAY2",
            Modo::new(1280, 1024, 60),
            vec![Modo::new(1280, 1024, 60)],
        );
        p.quitar_monitor(r"\\.\DISPLAY2");
        assert_eq!(p.monitores().len(), 1);

        p.aplicar(ID, &Modo::new(1440, 1080, 60)).unwrap();
        p.volver_al_registro(ID).unwrap();
        assert_eq!(p.modo_actual(ID).unwrap(), Modo::new(1920, 1080, 60));
        assert_eq!(p.llamadas().registro, 1);
    }
}
