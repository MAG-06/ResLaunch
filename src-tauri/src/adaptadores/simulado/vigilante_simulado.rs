use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::bloquear;
use crate::dominio::mismo_proceso;
use crate::puertos::Vigilante;

/// Un tramo en que el proceso "existe": desde el intento `desde` (incluido)
/// hasta `hasta` (excluido; `None` = no muere nunca).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vida {
    pub pid: u32,
    pub desde: usize,
    pub hasta: Option<usize>,
}

impl Vida {
    pub const fn new(pid: u32, desde: usize, hasta: Option<usize>) -> Self {
        Self { pid, desde, hasta }
    }

    fn viva_en(&self, intento: usize) -> bool {
        self.desde <= intento && self.hasta.is_none_or(|h| intento < h)
    }
}

/// `Vigilante` falso que se programa por **intentos**, no por tiempo: cada
/// llamada a `buscar` o `sigue_vivo` es un intento (el primero es el 1).
/// Así los tests son deterministas aunque el intervalo sea de 1 ms.
///
/// Varias vidas con el mismo nombre sirven para simular un juego que se
/// relanza con otro pid. Con `pausar()` las llamadas se quedan esperando
/// hasta `reanudar()` (para probar carreras entre hilos).
#[derive(Default)]
pub struct VigilanteSimulado {
    estado: Mutex<Estado>,
    cambio: Condvar,
}

#[derive(Default)]
struct Estado {
    programas: Vec<(String, Vec<Vida>)>,
    intento: usize,
    pausado: bool,
    bloqueados: usize,
    llamadas_buscar: usize,
    llamadas_sigue_vivo: usize,
    pids_consultados: Vec<u32>,
}

impl VigilanteSimulado {
    /// Nombre del proceso del juego de prueba del modo simulado.
    pub const PROCESO_DEMO: &'static str = "demo.exe";

    /// Sin procesos: nada aparece nunca.
    pub fn new() -> Self {
        Self::default()
    }

    /// Para `--features simulado`: con el intervalo real de 2 s, `demo.exe`
    /// aparece en el intento 3 (~4 s) y muere en el 11 (~20 s).
    pub fn demo() -> Self {
        let vigilante = Self::new();
        vigilante.programar(Self::PROCESO_DEMO, vec![Vida::new(4242, 3, Some(11))]);
        vigilante
    }

    /// Reemplaza lo que hubiera para ese nombre.
    pub fn programar(&self, nombre: &str, vidas: Vec<Vida>) {
        let mut estado = bloquear(&self.estado);
        estado
            .programas
            .retain(|(otro, _)| !mismo_proceso(otro, nombre));
        estado.programas.push((nombre.to_string(), vidas));
    }

    /// Vuelve el contador de intentos a 0 (para repetir el programa).
    pub fn reiniciar(&self) {
        bloquear(&self.estado).intento = 0;
    }

    pub fn pausar(&self) {
        bloquear(&self.estado).pausado = true;
    }

    pub fn reanudar(&self) {
        bloquear(&self.estado).pausado = false;
        self.cambio.notify_all();
    }

    /// Espera a que haya `n` llamadas detenidas por `pausar()`.
    pub fn esperar_bloqueados(&self, n: usize, tope: Duration) -> bool {
        let estado = bloquear(&self.estado);
        let (_estado, espera) = self
            .cambio
            .wait_timeout_while(estado, tope, |e| e.bloqueados < n)
            .unwrap_or_else(PoisonError::into_inner);
        !espera.timed_out()
    }

    /// `(buscar, sigue_vivo)`.
    pub fn llamadas(&self) -> (usize, usize) {
        let estado = bloquear(&self.estado);
        (estado.llamadas_buscar, estado.llamadas_sigue_vivo)
    }

    /// Pids por los que se preguntó en `sigue_vivo`, sin repetir seguidos.
    pub fn pids_consultados(&self) -> Vec<u32> {
        let mut pids = bloquear(&self.estado).pids_consultados.clone();
        pids.dedup();
        pids
    }

    /// Toma el estado, esperando si está en pausa, y cuenta un intento.
    fn entrar(&self) -> MutexGuard<'_, Estado> {
        let mut estado = bloquear(&self.estado);
        if estado.pausado {
            estado.bloqueados += 1;
            self.cambio.notify_all();
            while estado.pausado {
                estado = self
                    .cambio
                    .wait(estado)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            estado.bloqueados -= 1;
        }
        estado.intento += 1;
        estado
    }
}

impl Estado {
    fn vidas(&self, nombre: &str) -> &[Vida] {
        self.programas
            .iter()
            .find(|(programado, _)| mismo_proceso(programado, nombre))
            .map(|(_, vidas)| vidas.as_slice())
            .unwrap_or_default()
    }
}

impl Vigilante for VigilanteSimulado {
    fn buscar(&self, nombre: &str) -> Option<u32> {
        let mut estado = self.entrar();
        estado.llamadas_buscar += 1;
        let intento = estado.intento;
        estado
            .vidas(nombre)
            .iter()
            .find(|v| v.viva_en(intento))
            .map(|v| v.pid)
    }

    fn sigue_vivo(&self, pid: u32, nombre: &str) -> bool {
        let mut estado = self.entrar();
        estado.llamadas_sigue_vivo += 1;
        estado.pids_consultados.push(pid);
        let intento = estado.intento;
        estado
            .vidas(nombre)
            .iter()
            .any(|v| v.pid == pid && v.viva_en(intento))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aparece_y_muere_por_intentos_sin_importar_mayusculas() {
        let v = VigilanteSimulado::new();
        v.programar("Demo.exe", vec![Vida::new(7, 2, Some(4))]);
        assert_eq!(v.buscar("DEMO.EXE"), None); // intento 1
        assert_eq!(v.buscar("demo.exe"), Some(7)); // 2
        assert!(v.sigue_vivo(7, "demo.exe")); // 3
        assert!(!v.sigue_vivo(7, "demo.exe")); // 4
        assert!(!v.sigue_vivo(8, "demo.exe"));
        assert_eq!(v.llamadas(), (2, 3));

        v.reiniciar();
        assert_eq!(v.buscar("demo.exe"), None);
        assert_eq!(v.buscar("demo.exe"), Some(7));
    }

    #[test]
    fn sin_programa_nunca_aparece() {
        let v = VigilanteSimulado::new();
        assert_eq!(v.buscar("demo.exe"), None);
        assert!(!v.sigue_vivo(1, "demo.exe"));
    }
}
