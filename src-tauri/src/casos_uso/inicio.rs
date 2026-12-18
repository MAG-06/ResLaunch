//! "Iniciar con Windows": leer el estado y encender/apagar el interruptor.
//!
//! Caso de uso delgado sobre el puerto [`InicioWindows`]. Al cambiar, relee el
//! estado real: así, si el usuario tenía la entrada apagada en el Administrador
//! de tareas, `poner(true)` escribe la entrada pero devuelve `bloqueado` (la
//! app nunca toca `StartupApproved`). No toma el turno de la sesión: leer o
//! escribir el registro no pisa la pantalla ni `sesion.json`.

use std::sync::Arc;

use crate::dominio::{ErrorApp, EstadoInicio};
use crate::puertos::Inicio;

pub struct GestionarInicio {
    inicio: Arc<dyn Inicio + Send + Sync>,
}

impl GestionarInicio {
    pub fn new(inicio: Arc<dyn Inicio + Send + Sync>) -> Self {
        Self { inicio }
    }

    /// Estado actual. Error: `FALLO_INICIO`.
    pub fn estado(&self) -> Result<EstadoInicio, ErrorApp> {
        self.inicio.estado()
    }

    /// Enciende o apaga el inicio y devuelve el estado tal como queda al
    /// releerlo. Error: `FALLO_INICIO`.
    pub fn poner(&self, activo: bool) -> Result<EstadoInicio, ErrorApp> {
        self.inicio.poner(activo)?;
        self.inicio.estado()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{InicioSimulado, RUTA_EXE_DEMO};
    use crate::dominio::comando_run;

    fn caso(inicio: InicioSimulado) -> (GestionarInicio, Arc<InicioSimulado>) {
        let simulado = Arc::new(inicio);
        (GestionarInicio::new(simulado.clone()), simulado)
    }

    #[test]
    fn sin_entrada_esta_desactivado() {
        let (inicio, _) = caso(InicioSimulado::new());
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::desactivado());
    }

    #[test]
    fn entrada_a_otro_exe_esta_desactivado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(r#""C:\Otra\cosa.exe" --minimized"#);
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::desactivado());
    }

    #[test]
    fn mismo_exe_sin_minimized_esta_desactivado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&format!("\"{RUTA_EXE_DEMO}\""));
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::desactivado());
    }

    #[test]
    fn entrada_que_no_es_texto_esta_desactivado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_no_texto();
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::desactivado());
    }

    #[test]
    fn nuestra_entrada_sin_apagar_esta_activado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&comando_run(RUTA_EXE_DEMO));
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::activado());
        // Mayúsculas distintas en la ruta: sigue siendo nuestra.
        sim.poner_run_texto(r#""c:\program files\reslaunch\RESLAUNCH.EXE" --minimized"#);
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::activado());
    }

    #[test]
    fn nuestra_entrada_apagada_en_windows_esta_bloqueado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&comando_run(RUTA_EXE_DEMO));
        sim.poner_aprobacion(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::bloqueado());
    }

    #[test]
    fn aprobacion_0x03_con_menos_de_12_bytes_tambien_bloquea() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&comando_run(RUTA_EXE_DEMO));
        sim.poner_aprobacion(&[0x03]);
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::bloqueado());
    }

    #[test]
    fn aprobacion_desconocida_no_bloquea() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&comando_run(RUTA_EXE_DEMO));
        // Vacía y no binaria: ambas se tratan como no apagada.
        sim.poner_aprobacion(&[]);
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::activado());
        sim.poner_aprobacion_no_binaria();
        assert_eq!(inicio.estado().unwrap(), EstadoInicio::activado());
    }

    #[test]
    fn poner_true_crea_la_entrada_y_queda_activado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        assert_eq!(inicio.poner(true).unwrap(), EstadoInicio::activado());
        assert_eq!(sim.run_texto(), Some(comando_run(RUTA_EXE_DEMO)));
    }

    #[test]
    fn poner_false_borra_la_entrada_y_queda_desactivado() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.poner_run_texto(&comando_run(RUTA_EXE_DEMO));
        assert_eq!(inicio.poner(false).unwrap(), EstadoInicio::desactivado());
        assert_eq!(sim.run_texto(), None);
    }

    #[test]
    fn borrar_sin_entrada_no_es_error() {
        let (inicio, _) = caso(InicioSimulado::new());
        assert_eq!(inicio.poner(false).unwrap(), EstadoInicio::desactivado());
    }

    #[test]
    fn activar_o_desactivar_dos_veces_es_idempotente() {
        let (inicio, sim) = caso(InicioSimulado::new());
        assert_eq!(inicio.poner(true).unwrap(), EstadoInicio::activado());
        assert_eq!(inicio.poner(true).unwrap(), EstadoInicio::activado());
        assert_eq!(sim.run_texto(), Some(comando_run(RUTA_EXE_DEMO)));

        assert_eq!(inicio.poner(false).unwrap(), EstadoInicio::desactivado());
        assert_eq!(inicio.poner(false).unwrap(), EstadoInicio::desactivado());
        assert_eq!(sim.run_texto(), None);
    }

    #[test]
    fn poner_true_con_la_entrada_apagada_queda_bloqueado_sin_tocar_startupapproved() {
        let (inicio, sim) = caso(InicioSimulado::new());
        let apagada = vec![0x03, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        sim.poner_aprobacion(&apagada);

        // Escribe la entrada de Run, pero al releer sigue apagada en Windows.
        assert_eq!(inicio.poner(true).unwrap(), EstadoInicio::bloqueado());
        assert_eq!(sim.run_texto(), Some(comando_run(RUTA_EXE_DEMO)));
        // StartupApproved quedó intacto.
        assert_eq!(sim.aprobacion_bytes(), Some(apagada));
    }

    #[test]
    fn comando_de_261_caracteres_no_escribe_y_da_fallo_inicio() {
        // Ruta de 247 → comando de 261 (> 260). Ruta de 246 → 260 (cabe).
        let (cabe, sim_cabe) = caso(InicioSimulado::new().con_exe(&"c".repeat(246)));
        assert_eq!(cabe.poner(true).unwrap(), EstadoInicio::activado());
        assert!(sim_cabe.run_texto().is_some());

        let (no_cabe, sim_no) = caso(InicioSimulado::new().con_exe(&"c".repeat(247)));
        assert!(no_cabe.poner(true).unwrap_err().es(ErrorApp::FALLO_INICIO));
        assert_eq!(sim_no.run_texto(), None, "no se escribió nada");
    }

    #[test]
    fn fallo_de_lectura_da_fallo_inicio() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.forzar_fallo_lectura(true);
        assert!(inicio.estado().unwrap_err().es(ErrorApp::FALLO_INICIO));
    }

    #[test]
    fn fallo_de_escritura_da_fallo_inicio() {
        let (inicio, sim) = caso(InicioSimulado::new());
        sim.forzar_fallo_escritura(true);
        assert!(inicio.poner(true).unwrap_err().es(ErrorApp::FALLO_INICIO));
        assert!(inicio.poner(false).unwrap_err().es(ErrorApp::FALLO_INICIO));
    }
}
