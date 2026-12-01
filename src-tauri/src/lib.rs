//! Composition root: elige los adaptadores (reales o simulados), arma los
//! casos de uso y registra los comandos.

// Primero: define `registrar!` (stderr sin bloquear) para todo el crate.
#[macro_use]
pub mod registro;

// `pub` a propósito: con `--features simulado` los adaptadores reales no se
// usan y, siendo privados, clippy daría `dead_code`.
pub mod adaptadores;
pub mod casos_uso;
mod comandos;
pub mod dominio;
pub mod puertos;

use std::error::Error;
use std::sync::Arc;

use tauri::{Manager, RunEvent};

use adaptadores::tauri::NotificadorTauri;
use casos_uso::{PuertosJuego, TiemposVigilancia};
use comandos::Estado;
use puertos::{Lanzador, Pantalla, RepoJuegos, RepoSesion, SelectorArchivos, Vigilante};

#[cfg(all(not(windows), not(feature = "simulado")))]
compile_error!("ResLaunch solo funciona en Windows. En otro sistema usa `--features simulado`.");

/// Todos los adaptadores menos el `Notificador` (que es siempre el de Tauri).
struct Adaptadores {
    pantalla: Arc<dyn Pantalla + Send + Sync>,
    repo: Arc<dyn RepoSesion + Send + Sync>,
    juegos: Arc<dyn RepoJuegos + Send + Sync>,
    lanzador: Arc<dyn Lanzador + Send + Sync>,
    vigilante: Arc<dyn Vigilante + Send + Sync>,
    selector: Arc<dyn SelectorArchivos + Send + Sync>,
}

/// Con `--features simulado`: todo en memoria. No toca la resolución real,
/// no escribe `sesion.json` ni `games.json`, no abre ni mira procesos. El
/// "Juego de prueba" aparece a los ~4 s y se cierra a los ~20 s. Los juegos
/// creados o editados se pierden al cerrar.
#[cfg(feature = "simulado")]
fn crear_adaptadores(_app: &tauri::App) -> Result<Adaptadores, Box<dyn Error>> {
    use adaptadores::simulado::{
        LanzadorSimulado, PantallaSimulada, RepoJuegosMemoria, RepoSesionMemoria,
        SelectorArchivosSimulado, VigilanteSimulado,
    };

    registrar!("[reslaunch] modo simulado: no se toca la pantalla ni se abren juegos");
    let vigilante = Arc::new(VigilanteSimulado::demo());
    let lanzador = LanzadorSimulado::new(&[RepoJuegosMemoria::RUTA_DEMO]);
    lanzador.reiniciar_al_lanzar(vigilante.clone());
    Ok(Adaptadores {
        pantalla: Arc::new(PantallaSimulada::new()),
        repo: Arc::new(RepoSesionMemoria::default()),
        juegos: Arc::new(RepoJuegosMemoria::con_ejemplos()),
        lanzador: Arc::new(lanzador),
        vigilante,
        // "Elige" siempre el exe del "Juego de prueba", que el lanzador acepta.
        selector: Arc::new(SelectorArchivosSimulado::new()),
    })
}

/// Real: WinAPI + `app_data_dir()` (`%APPDATA%\com.reslaunch.app\`) con
/// `sesion.json` y `games.json`.
#[cfg(all(windows, not(feature = "simulado")))]
fn crear_adaptadores(app: &tauri::App) -> Result<Adaptadores, Box<dyn Error>> {
    use adaptadores::json::{RepoJuegosJson, RepoSesionJson};
    use adaptadores::windows::{
        LanzadorWindows, PantallaWindows, SelectorArchivosWindows, VigilanteWindows,
    };

    let carpeta = app.path().app_data_dir()?;
    std::fs::create_dir_all(&carpeta)?;
    Ok(Adaptadores {
        pantalla: Arc::new(PantallaWindows::new()),
        repo: Arc::new(RepoSesionJson::new(carpeta.join("sesion.json"))),
        juegos: Arc::new(RepoJuegosJson::new(carpeta.join("games.json"))),
        lanzador: Arc::new(LanzadorWindows::new()),
        vigilante: Arc::new(VigilanteWindows::new()),
        selector: Arc::new(SelectorArchivosWindows::new(hwnd_principal(app))),
    })
}

/// `HWND` de la ventana `main` como número, para que el diálogo de elegir
/// exe sea modal sobre ella. Si no se puede, `None`: el diálogo se abre sin
/// dueño.
#[cfg(all(windows, not(feature = "simulado")))]
fn hwnd_principal(app: &tauri::App) -> Option<isize> {
    let Some(ventana) = app.get_webview_window("main") else {
        registrar!("[reslaunch] no está la ventana main: el diálogo se abre sin dueño");
        return None;
    };
    match ventana.hwnd() {
        Ok(hwnd) => Some(hwnd.0 as isize),
        Err(error) => {
            registrar!(
                "[reslaunch] no se pudo obtener el HWND ({error}): el diálogo se abre sin dueño"
            );
            None
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let a = crear_adaptadores(app)?;
            // Los eventos van a Tauri también en simulado.
            let puertos = PuertosJuego {
                pantalla: a.pantalla,
                repo: a.repo,
                juegos: a.juegos,
                lanzador: a.lanzador,
                vigilante: a.vigilante,
                notificador: Arc::new(NotificadorTauri::new(app.handle().clone())),
            };
            let estado = Estado::new(puertos, a.selector, TiemposVigilancia::default());
            // Síncrono: cuando React lea `estado_sesion`, la sesión vieja ya
            // se limpió. Sus eventos pueden perderse (React aún no escucha).
            estado.recuperar_al_arrancar();
            app.manage(estado);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            comandos::listar_monitores,
            comandos::listar_modos,
            comandos::aplicar_modo,
            comandos::restaurar,
            comandos::estado_sesion,
            comandos::listar_juegos,
            comandos::guardar_juego,
            comandos::borrar_juego,
            comandos::elegir_exe,
            comandos::jugar,
            comandos::detener,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    app.run(|app, evento| {
        if let RunEvent::Exit = evento
            && let Some(estado) = app.try_state::<Estado>()
        {
            estado.terminar_al_salir();
        }
    });
}
