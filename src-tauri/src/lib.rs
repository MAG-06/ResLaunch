//! Composition root: elige los adaptadores (reales o simulados), arma los
//! casos de uso y registra los comandos.

// Primero: define `registrar!` (stderr sin bloquear) para todo el crate.
#[macro_use]
pub mod registro;

// `pub` a propósito: con `--features simulado` los adaptadores reales no se
// usan y, siendo privados, clippy daría `dead_code`.
pub mod adaptadores;
pub mod arranque;
pub mod casos_uso;
mod comandos;
pub mod dominio;
pub mod puertos;
pub mod ventana;

use std::error::Error;
use std::sync::Arc;

use tauri::{Manager, RunEvent, WindowEvent};

use adaptadores::tauri::{NotificadorTauri, VentanaTauri, bandeja};
use casos_uso::{Buzon, NotificadorBuzon, PuertosJuego, TiemposVigilancia};
use comandos::Estado;
use puertos::{
    Atajo, ControlVentana, Inicio, Lanzador, Pantalla, RepoJuegos, RepoPortadas, RepoSesion,
    SelectorArchivos, Steam, Ventanas, Vigilante,
};
use ventana::debe_prevenir_salida;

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
    portadas: Arc<dyn RepoPortadas + Send + Sync>,
    atajo: Arc<dyn Atajo + Send + Sync>,
    inicio: Arc<dyn Inicio + Send + Sync>,
    steam: Arc<dyn Steam + Send + Sync>,
    ventanas: Arc<dyn Ventanas + Send + Sync>,
}

/// Con `--features simulado`: todo en memoria. No toca la resolución real,
/// no escribe `sesion.json` ni `games.json`, no abre ni mira procesos, y el
/// atajo es falso (no registra nada en Windows; `estado_atajo` dice
/// `registrado: true` y no hay forma de pulsarlo). El
/// "Juego de prueba" aparece a los ~4 s y se cierra a los ~20 s. Los juegos
/// creados o editados se pierden al cerrar. "Elegir imagen" da siempre un
/// PNG de 1×1 que vive en memoria; las portadas también se pierden al cerrar.
/// Hay dos monitores: "Pantalla 1" (`\\.\DISPLAY1`, con modelo) y
/// "Pantalla 2" (`\\.\DISPLAY2`, 1280x1024, sin modelo).
#[cfg(feature = "simulado")]
fn crear_adaptadores(
    _app: &tauri::App,
    _empaquetada: bool,
    _control: Arc<dyn ControlVentana + Send + Sync>,
) -> Result<Adaptadores, Box<dyn Error>> {
    use adaptadores::simulado::{
        AtajoSimulado, InicioSimulado, LanzadorSimulado, ModoSteamSimulado, PantallaSimulada,
        RUTA_STEAM_SIMULADO, RepoJuegosMemoria, RepoPortadasMemoria, RepoSesionMemoria,
        SelectorArchivosSimulado, SteamSimulado, VentanasSimulado, VigilanteSimulado,
    };
    use dominio::Modo;

    registrar!("[reslaunch] modo simulado: no se toca la pantalla ni se abren juegos");
    let vigilante = Arc::new(VigilanteSimulado::demo());
    // Acepta el exe del "Juego de prueba", el steam.exe del juego de Steam demo
    // y el steam.exe que informa la biblioteca de Steam simulada, para que un
    // juego agregado desde la lista de Steam se pueda guardar y jugar.
    let lanzador = LanzadorSimulado::new(&[
        RepoJuegosMemoria::RUTA_DEMO,
        RepoJuegosMemoria::RUTA_STEAM,
        RUTA_STEAM_SIMULADO,
    ]);
    lanzador.reiniciar_al_lanzar(vigilante.clone());
    // Dos monitores: el principal con modelo y un secundario sin modelo.
    let pantalla = PantallaSimulada::new();
    pantalla.agregar_monitor(
        r"\\.\DISPLAY2",
        Modo::new(1280, 1024, 60),
        vec![
            Modo::new(1280, 1024, 75),
            Modo::new(1280, 1024, 60),
            Modo::new(1024, 768, 60),
        ],
    );
    Ok(Adaptadores {
        pantalla: Arc::new(pantalla),
        repo: Arc::new(RepoSesionMemoria::default()),
        juegos: Arc::new(RepoJuegosMemoria::con_ejemplos_y_steam()),
        lanzador: Arc::new(lanzador),
        vigilante,
        // "Elige" siempre el exe del "Juego de prueba", que el lanzador acepta.
        selector: Arc::new(SelectorArchivosSimulado::new()),
        portadas: Arc::new(RepoPortadasMemoria::con_demo()),
        atajo: Arc::new(AtajoSimulado::new(true)),
        inicio: Arc::new(InicioSimulado::new()),
        // Solo en simulado: RESLAUNCH_SIM_STEAM = sin_steam | vacio | fallo
        // (sin ella, los 3 juegos de ejemplo).
        steam: Arc::new(SteamSimulado::new(ModoSteamSimulado::desde_variable(
            std::env::var("RESLAUNCH_SIM_STEAM").ok().as_deref(),
        ))),
        ventanas: Arc::new(VentanasSimulado::new()),
    })
}

/// Real: WinAPI + la carpeta de datos con `sesion.json`, `games.json` y
/// `portadas\`. Normal: `%APPDATA%\com.reslaunch.app\` (como siempre).
/// Empaquetada: `LocalState` del paquete, con copia inicial la 1.ª vez.
#[cfg(all(windows, not(feature = "simulado")))]
fn crear_adaptadores(
    app: &tauri::App,
    empaquetada: bool,
    control: Arc<dyn ControlVentana + Send + Sync>,
) -> Result<Adaptadores, Box<dyn Error>> {
    use adaptadores::json::{RepoJuegosJson, RepoPortadasDisco, RepoSesionJson};
    use adaptadores::windows::{
        AtajoWindows, InicioStartup, InicioWindows, LanzadorWindows, PantallaWindows,
        SelectorArchivosWindows, SteamWindows, VentanasWindows, VigilanteWindows, carpeta_datos,
        copia_inicial,
    };

    // Tauri vive solo aquí: `lib.rs` resuelve la ruta normal y la pasa.
    let dir_normal = app.path().app_data_dir()?;
    // Normal: `%APPDATA%\com.reslaunch.app` como siempre. Empaquetada:
    // `LocalState`. Empaquetada sin poder resolver LocalState → error (no abre).
    let carpeta = carpeta_datos(empaquetada, &dir_normal)?;
    std::fs::create_dir_all(&carpeta)?;

    // Copia inicial: solo empaquetada, tras ganar la instancia única y antes de
    // crear los repos y de `recuperar_al_arrancar`. El origen es la carpeta de
    // la versión normal (`dir_normal`). Mejor esfuerzo: un fallo no impide
    // abrir, solo queda en el registro.
    if empaquetada {
        registrar_copia(&copia_inicial::copiar_si_hace_falta(&dir_normal, &carpeta));
    }

    // "Iniciar con Windows": empaquetada usa la tarea de inicio del paquete;
    // la normal, la entrada de `Run`. Mismo contrato, caminos distintos.
    let inicio: Arc<dyn Inicio + Send + Sync> = if empaquetada {
        Arc::new(InicioStartup::new())
    } else {
        Arc::new(InicioWindows::new())
    };

    Ok(Adaptadores {
        pantalla: Arc::new(PantallaWindows::new()),
        repo: Arc::new(RepoSesionJson::new(carpeta.join("sesion.json"))),
        juegos: Arc::new(RepoJuegosJson::new(carpeta.join("games.json"))),
        lanzador: Arc::new(LanzadorWindows::new()),
        vigilante: Arc::new(VigilanteWindows::new()),
        // El diálogo pide el HWND de la ventana de ahora a `control` (la
        // ventana se recrea, así que el HWND cambia).
        selector: Arc::new(SelectorArchivosWindows::new(control)),
        portadas: Arc::new(RepoPortadasDisco::new(carpeta)),
        atajo: Arc::new(AtajoWindows::new()),
        inicio,
        steam: Arc::new(SteamWindows::new()),
        ventanas: Arc::new(VentanasWindows::new()),
    })
}

/// Deja en el registro qué hizo la copia inicial (sin rutas del usuario).
#[cfg(all(windows, not(feature = "simulado")))]
fn registrar_copia(copia: &adaptadores::windows::copia_inicial::Copia) {
    use adaptadores::windows::copia_inicial::Copia;
    match copia {
        Copia::Hecha { portadas } => registrar!("[copia] hecha ({portadas} portadas)"),
        Copia::YaHabia => registrar!("[copia] no hacía falta (ya hay datos)"),
        Copia::SinOrigen => registrar!("[copia] no había origen que copiar"),
        Copia::OrigenInvalido => {
            registrar!("[copia] el games.json de origen no es válido: no se copia")
        }
        Copia::FalloGames => registrar!("[copia] no se pudo escribir games.json en el paquete"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ¿Arranca por el argumento `--minimized`? Se lee antes que nada.
    let minimizado = arranque::es_minimizado(std::env::args().skip(1));

    // ¿Corre dentro de un paquete MSIX? Una sola vez, al principio. Decide la
    // carpeta de datos y la copia inicial (ambas en `crear_adaptadores`).
    #[cfg(all(windows, not(feature = "simulado")))]
    let empaquetada = adaptadores::windows::hay_paquete();
    #[cfg(any(not(windows), feature = "simulado"))]
    let empaquetada = false;

    // ¿Arranca oculto (solo bandeja)? Por `--minimized` o, en el paquete,
    // porque Windows lo lanzó como tarea de inicio. La activación se lee una
    // sola vez, aquí, antes de la instancia única: así una 2.ª copia que lance
    // la tarea también sale callada. En la versión normal, oculto = argumento.
    #[cfg(all(windows, not(feature = "simulado")))]
    let oculto = {
        let activacion = empaquetada && adaptadores::windows::activacion_oculta();
        arranque::es_arranque_oculto(minimizado, activacion)
    };
    #[cfg(any(not(windows), feature = "simulado"))]
    let oculto = minimizado;

    // Instancia única: lo primero, antes de recuperar la sesión, del atajo y
    // de la bandeja, para que una 2.ª copia no toque `sesion.json` ni la
    // pantalla. `None` = esta copia debe salir (ya avisó a la 1.ª si tocaba).
    #[cfg(windows)]
    let instancia = match adaptadores::windows::reservar(oculto) {
        Some(instancia) => instancia,
        None => return,
    };

    let app = tauri::Builder::default()
        .setup(move |app| {
            // El buzón y el control de la ventana primero: no dependen de los
            // adaptadores, y el selector de archivos necesita el control para
            // pedir el HWND de la ventana de ahora.
            let buzon = Arc::new(Buzon::new());
            let config_main = app
                .config()
                .app
                .windows
                .iter()
                .find(|c| c.label == "main")
                .cloned();
            if config_main.is_none() {
                registrar!("[reslaunch] no está la config de la ventana main en tauri.conf.json");
            }
            let control: Arc<dyn ControlVentana + Send + Sync> = Arc::new(VentanaTauri::iniciar(
                app.handle().clone(),
                buzon.clone(),
                config_main,
            ));

            let a = crear_adaptadores(app, empaquetada, control.clone())?;
            // Los eventos van a Tauri y, mientras React no escucha, al buzón.
            let notificador = Arc::new(NotificadorBuzon::new(
                Arc::new(NotificadorTauri::new(app.handle().clone())),
                buzon.clone(),
            ));
            let puertos = PuertosJuego {
                pantalla: a.pantalla,
                repo: a.repo,
                juegos: a.juegos,
                lanzador: a.lanzador,
                vigilante: a.vigilante,
                notificador,
                steam: a.steam.clone(),
                control_ventana: control.clone(),
            };
            let estado = Estado::new(
                puertos,
                a.selector,
                a.portadas,
                a.inicio,
                a.ventanas,
                buzon,
                TiemposVigilancia::default(),
            );
            // Síncrono: cuando React lea `estado_sesion`, la sesión vieja ya
            // se limpió. React aún no escucha sus eventos: el buzón los guarda
            // para `tomar_avisos`.
            estado.recuperar_al_arrancar();
            // Atajo de emergencia en su propio hilo. Si la combinación está
            // ocupada, la app sigue sin atajo.
            estado.iniciar_atajo(a.atajo);
            app.manage(estado);
            // Ícono en la bandeja, siempre. Si falla, la app sigue sin él. El
            // control lo necesita: sin bandeja, la ventana no se destruye nunca.
            let bandeja_ok = bandeja::crear(app);
            control.marcar_bandeja(bandeja_ok);
            // La ventana nace con `"create": false`: la crea el control aquí,
            // tras recuperar la sesión, salvo que el arranque sea oculto
            // (`--minimized` o tarea de inicio) y la bandeja esté (si no, se
            // crea igual para no dejar al usuario sin UI).
            if arranque::mostrar_al_arrancar(oculto, bandeja_ok) {
                control.crear_al_arrancar();
            }
            Ok(())
        })
        // La X durante una sesión de juego destruye la ventana y su WebView (la
        // app sigue en la bandeja, con el atajo y la vigilancia). Sin bandeja se
        // mantiene la ventana. Sin sesión de juego (también con "Aplicar" o
        // datos dañados) cierra la app de verdad. El foco maneja el ocultado
        // automático al detectar el juego.
        .on_window_event(|ventana, evento| {
            if ventana.label() != "main" {
                return;
            }
            let Some(estado) = ventana.try_state::<Estado>() else {
                return;
            };
            match evento {
                WindowEvent::CloseRequested { api, .. } => {
                    // La decisión la toma la máquina de la ventana: con sesión
                    // de juego y bandeja, a la bandeja; con sesión de juego y
                    // sin bandeja, se mantiene la ventana; sin sesión de juego,
                    // cerrar la app. Siempre `prevent_close`: la salida real va
                    // por `exit(0)`, que vuelve como ExitRequested con
                    // `code: Some(0)` (ahí sí se deja salir).
                    api.prevent_close();
                    let es_juego = estado.tipo_sesion().ocultar_al_cerrar();
                    if estado.control().cerrar(es_juego) {
                        ventana.app_handle().exit(0);
                    }
                }
                WindowEvent::Focused(tiene) => {
                    let es_juego = estado.tipo_sesion().ocultar_al_cerrar();
                    estado.control().foco(*tiene, es_juego);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            comandos::listar_monitores,
            comandos::listar_modos,
            comandos::aplicar_modo,
            comandos::restaurar,
            comandos::estado_sesion,
            comandos::estado_atajo,
            comandos::listar_juegos,
            comandos::guardar_juego,
            comandos::borrar_juego,
            comandos::elegir_exe,
            comandos::elegir_imagen,
            comandos::poner_portada,
            comandos::quitar_portada,
            comandos::leer_portada,
            comandos::listar_juegos_steam,
            comandos::leer_portada_steam,
            comandos::poner_portada_steam,
            comandos::listar_ventanas,
            comandos::jugar,
            comandos::detener,
            comandos::estado_inicio,
            comandos::poner_inicio,
            comandos::tomar_avisos,
            comandos::salir,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    // El estado de la app ya está listo: el hilo que espera avisos de otras
    // copias puede pedir la ventana (se crea si no hay, o se muestra). Con
    // `--minimized` también, por si llega una 2.ª copia después.
    #[cfg(windows)]
    instancia.escuchar(app.handle().clone());

    app.run(move |app, evento| match evento {
        // Se cerró la última ventana (destruir a la bandeja): la app sigue
        // viva (`code: None` → `prevent_exit`). Si la salida fue pedida con
        // `app.exit(n)`/`restart` (`code: Some(_)`), se deja salir.
        RunEvent::ExitRequested { code, api, .. } => {
            if debe_prevenir_salida(code) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Some(estado) = app.try_state::<Estado>() {
                // Primero el atajo, para que no restaure mientras se cierra.
                estado.detener_atajo();
                estado.terminar_al_salir();
            }
            // Para el hilo de instancia (marca de salida + señal), sin mostrar
            // la ventana. El mutex lo libera Windows al morir el proceso.
            #[cfg(windows)]
            instancia.detener();
        }
        _ => {}
    });
}
