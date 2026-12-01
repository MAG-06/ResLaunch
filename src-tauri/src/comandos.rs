//! Comandos Tauri. Son delgados: solo llaman a los casos de uso.
//!
//! Argumentos desde JS en camelCase (lo normal en Tauri), como dice el
//! contrato: `invoke("listar_modos", { monitorId })`,
//! `invoke("aplicar_modo", { monitorId, modo: { ancho, alto, hz } })` e
//! `invoke("jugar", { id })`. Las respuestas van en snake_case (serde).
//!
//! **Hilos:** en Tauri 2 un comando que no es `async` corre en el hilo
//! principal (el de la ventana). Los que cambian la pantalla o lanzan el
//! juego (`aplicar_modo`, `restaurar`, `jugar`, `detener`) son `async`: corren
//! en un hilo del runtime de Tauri y la ventana no se congela. No usar
//! `spawn_blocking`: sus hilos se cierran tras ~10 s sin trabajo y no está
//! documentado si Windows ata el modo temporal (`CDS_FULLSCREEN`) al hilo que
//! lo pidió; con un comando `async` el modo se mantiene toda la partida
//! (probado en real). Los de solo lectura son rápidos y quedan síncronos.
//! `guardar_juego` y `borrar_juego` no cambian la pantalla, pero esperan el
//! turno (que `aplicar_modo` o `jugar` pueden tener unos segundos): son
//! `async` para no congelar la ventana mientras esperan.
//!
//! `invoke("guardar_juego", { juego })`: los campos de `juego` van en
//! snake_case, igual que en la respuesta de `listar_juegos`.

use std::sync::Arc;
use std::time::Duration;

use tauri::State;

use crate::casos_uso::{
    AplicarModo, Consultas, ControlSesion, GestionarJuegos, IniciarJuego, PuertosJuego,
    RecuperarSesion, TerminarSesion, TiemposVigilancia,
};
use crate::dominio::{ErrorApp, Juego, JuegoEntrada, Modo, Monitor, Sesion};
use crate::puertos::SelectorArchivos;

/// Cuánto se espera el turno al cerrar la app antes de saltarse la limpieza.
const ESPERA_AL_SALIR: Duration = Duration::from_millis(300);

/// Lo que se guarda en `tauri::State`.
pub struct Estado {
    consultas: Consultas,
    aplicar: AplicarModo,
    terminar: TerminarSesion,
    recuperar: RecuperarSesion,
    jugar: IniciarJuego,
    gestionar: GestionarJuegos,
    /// Solo abre un diálogo: no toca `games.json` ni la sesión, así que no
    /// necesita caso de uso ni turno.
    selector: Arc<dyn SelectorArchivos + Send + Sync>,
    /// Turno compartido con `jugar`, `detener`, `gestionar` y el hilo de
    /// vigilancia.
    control: Arc<ControlSesion>,
}

impl Estado {
    pub fn new(
        puertos: PuertosJuego,
        selector: Arc<dyn SelectorArchivos + Send + Sync>,
        tiempos: TiemposVigilancia,
    ) -> Self {
        let control = Arc::new(ControlSesion::new());
        let PuertosJuego {
            pantalla,
            repo,
            juegos,
            lanzador,
            notificador,
            ..
        } = &puertos;
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            repo.clone(),
            lanzador.clone(),
            control.clone(),
        );
        Self {
            consultas: Consultas::new(pantalla.clone(), repo.clone(), juegos.clone()),
            aplicar: AplicarModo::new(pantalla.clone(), repo.clone()),
            terminar: TerminarSesion::new(pantalla.clone(), repo.clone()),
            recuperar: RecuperarSesion::new(pantalla.clone(), repo.clone(), notificador.clone()),
            jugar: IniciarJuego::new(puertos, control.clone(), tiempos),
            gestionar,
            selector,
            control,
        }
    }

    /// Al arrancar (desde `setup`): limpia o restaura una sesión vieja.
    /// Los avisos salen por el `Notificador`.
    pub fn recuperar_al_arrancar(&self) {
        let _ = self.control.con_turno(|_| self.recuperar.ejecutar());
    }

    /// Al cerrar (`RunEvent::Exit`), en un solo turno: corta la vigilancia
    /// (para que su hilo no intente restaurar mientras la app se cierra) y
    /// `terminar()` de mejor esfuerzo, sin eventos. Si el turno sigue tomado
    /// tras `ESPERA_AL_SALIR`, se salta; lo que quede lo limpia
    /// `recuperar_al_arrancar` la próxima vez.
    pub fn terminar_al_salir(&self) {
        let resultado = self.control.con_turno_si_puede(ESPERA_AL_SALIR, |turno| {
            turno.cortar_vigilancia();
            self.terminar.terminar()
        });
        match resultado {
            None => registrar!("[salir] turno ocupado; se deja la sesión para el próximo arranque"),
            Some(Err(error)) => registrar!("[salir] no se pudo terminar la sesión: {error}"),
            Some(Ok(_)) => {}
        }
    }
}

#[tauri::command]
pub fn listar_monitores(estado: State<'_, Estado>) -> Vec<Monitor> {
    estado.consultas.listar_monitores()
}

#[tauri::command]
pub fn listar_modos(estado: State<'_, Estado>, monitor_id: String) -> Result<Vec<Modo>, ErrorApp> {
    estado.consultas.listar_modos(&monitor_id)
}

#[tauri::command]
pub async fn aplicar_modo(
    estado: State<'_, Estado>,
    monitor_id: String,
    modo: Modo,
) -> Result<Sesion, ErrorApp> {
    estado
        .control
        .con_turno(|_| estado.aplicar.ejecutar(&monitor_id, modo))
}

#[tauri::command]
pub async fn restaurar(estado: State<'_, Estado>) -> Result<Sesion, ErrorApp> {
    // Si restaura bien, la vigilancia (si hay) ya no tiene nada que hacer.
    // Con FALLO_RESTAURAR sigue, para que pueda terminar sola.
    estado.control.con_turno(|turno| {
        let resultado = estado.terminar.ejecutar();
        if resultado.is_ok() {
            turno.cortar_vigilancia();
        }
        resultado
    })
}

#[tauri::command]
pub fn estado_sesion(estado: State<'_, Estado>) -> Result<Sesion, ErrorApp> {
    estado.consultas.estado_sesion()
}

#[tauri::command]
pub fn listar_juegos(estado: State<'_, Estado>) -> Result<Vec<Juego>, ErrorApp> {
    estado.consultas.listar_juegos()
}

/// Sin `id` crea y con `id` edita. Devuelve el juego como quedó guardado.
#[tauri::command]
pub async fn guardar_juego(
    estado: State<'_, Estado>,
    juego: JuegoEntrada,
) -> Result<Juego, ErrorApp> {
    estado.gestionar.guardar(&juego)
}

/// Responde `null` si se borró.
#[tauri::command]
pub async fn borrar_juego(estado: State<'_, Estado>, id: String) -> Result<(), ErrorApp> {
    estado.gestionar.borrar(&id)
}

/// Abre el diálogo de Windows para elegir un `.exe`. Responde la ruta o
/// `null` si se cancela o el diálogo falla (nunca da error: el `Result` es
/// solo porque Tauri lo pide en los comandos `async` con `State`). Es `async`
/// para que el diálogo no frene el hilo de la ventana; no toma el turno.
#[tauri::command]
pub async fn elegir_exe(estado: State<'_, Estado>) -> Result<Option<String>, ErrorApp> {
    Ok(estado.selector.elegir_exe())
}

/// Responde en cuanto el juego se lanzó; la vigilancia sigue en su hilo
/// (se suelta el `JoinHandle`).
#[tauri::command]
pub async fn jugar(estado: State<'_, Estado>, id: String) -> Result<Sesion, ErrorApp> {
    estado
        .jugar
        .ejecutar(&id)
        .map(|(sesion, _vigilancia)| sesion)
}

/// No cierra el juego. Sin sesión activa no hace nada.
#[tauri::command]
pub async fn detener(estado: State<'_, Estado>) -> Result<Sesion, ErrorApp> {
    estado.jugar.detener()
}
