//! `ControlVentana` real: crea y destruye la ventana `main` y su WebView.
//!
//! En la bandeja no hay ventana ni WebView: solo sigue vivo Rust (vigilancia,
//! atajo, bandeja, restauración). Al detectar un juego la ventana se va sola;
//! al abrirla desde la bandeja se vuelve a crear y React relee todo.
//!
//! **Las decisiones no están aquí.** Qué hacer ante cada suceso (crear, mostrar,
//! destruir, esperar, salir) lo decide [`MaquinaVentana`], que es pura y se
//! prueba en `crate::ventana`. Este adaptador solo traduce la [`Accion`] a
//! llamadas de Tauri y guarda el `HWND` de la ventana de ahora (que es de
//! Tauri, no de la máquina).
//!
//! Por qué un hilo trabajador: crear el WebView2 desde un comando síncrono o
//! desde un manejador de eventos se traba en Windows (es el hilo del bucle de
//! eventos el que arma el WebView). Así que todas las órdenes que crean o
//! destruyen van a un **hilo propio** por un canal, se procesan de a una (nunca
//! dos ventanas a la vez) y quien pide **encola y vuelve enseguida**. Ese hilo
//! no toma el turno de `ControlSesion`.
//!
//! La ventana nace con `"create": false` en `tauri.conf.json`: no la crea
//! Tauri, la crea este adaptador con `WebviewWindowBuilder::from_config` a
//! partir de la misma config (así no se copian a mano tamaño, título ni
//! colores).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Manager, WebviewWindowBuilder};

use crate::casos_uso::Buzon;
use crate::puertos::ControlVentana;
use crate::ventana::{Accion, MaquinaVentana, Suceso, debe_salir_si_no_se_crea};

/// Etiqueta de la ventana principal (la de `tauri.conf.json`).
const ETIQUETA: &str = "main";

/// Órdenes que procesa el hilo trabajador, de a una.
enum Orden {
    /// Crear la ventana si no hay, o mostrarla y enfocarla si ya está.
    /// `es_arranque`: si falla la creación y no hay bandeja, se cierra la app.
    CrearOMostrar { es_arranque: bool },
    /// Destruir la ventana y su WebView (gateado por el diálogo).
    Destruir,
    /// Al detectar el juego: según el foco de ahora, destruir o esperar.
    Detectar,
}

pub struct VentanaTauri {
    ordenes: Sender<Orden>,
    /// Las decisiones; compartidas con el hilo trabajador.
    maquina: Arc<Mutex<MaquinaVentana>>,
    /// `HWND` de la ventana de ahora (como `isize`), para el diálogo.
    hwnd: Arc<Mutex<Option<isize>>>,
}

impl VentanaTauri {
    /// Arranca el hilo trabajador. `config` es la config de la ventana `main`
    /// (de `app.config().app.windows`), para recrearla igual.
    pub fn iniciar(app: AppHandle, buzon: Arc<Buzon>, config: Option<WindowConfig>) -> Self {
        let (ordenes, cola) = channel::<Orden>();
        let maquina = Arc::new(Mutex::new(MaquinaVentana::new()));
        let hwnd = Arc::new(Mutex::new(None));
        let trabajador = Trabajador {
            app,
            buzon,
            config,
            maquina: maquina.clone(),
            hwnd: hwnd.clone(),
        };
        if let Err(error) = thread::Builder::new()
            .name("reslaunch-ventana".into())
            .spawn(move || trabajador.correr(cola))
        {
            registrar!("[ventana] no se pudo crear el hilo trabajador: {error}");
        }
        Self {
            ordenes,
            maquina,
            hwnd,
        }
    }

    /// Pasa un suceso a la máquina y devuelve la acción.
    fn decidir(&self, suceso: Suceso) -> Accion {
        bloquear(&self.maquina).recibir(suceso)
    }

    fn encolar(&self, orden: Orden) {
        if self.ordenes.send(orden).is_err() {
            registrar!("[ventana] el hilo de la ventana ya no está");
        }
    }
}

impl ControlVentana for VentanaTauri {
    fn crear_o_mostrar(&self) {
        // La acción es siempre `CrearOMostrar` (y de paso cancela esperas).
        let _ = self.decidir(Suceso::AbrirDesdeBandeja);
        self.encolar(Orden::CrearOMostrar { es_arranque: false });
    }

    fn crear_al_arrancar(&self) {
        let _ = self.decidir(Suceso::AbrirDesdeBandeja);
        self.encolar(Orden::CrearOMostrar { es_arranque: true });
    }

    fn cerrar(&self, es_sesion_juego: bool) -> bool {
        match self.decidir(Suceso::CerrarVentana { es_sesion_juego }) {
            Accion::Salir => true,
            Accion::Destruir => {
                registrar!("[ventana] X durante un juego: a la bandeja");
                self.encolar(Orden::Destruir);
                false
            }
            _ => {
                // Sin bandeja y con sesión de juego: se mantiene la ventana.
                registrar!("[ventana] X durante un juego sin bandeja: se mantiene la ventana");
                false
            }
        }
    }

    fn al_detectar_juego(&self) {
        // La decisión (mirar el foco y armar o destruir) la toma el hilo
        // trabajador, que primero comprueba que la ventana exista.
        self.encolar(Orden::Detectar);
    }

    fn foco(&self, tiene: bool, es_juego: bool) {
        if let Accion::Destruir = self.decidir(Suceso::CambioFoco {
            tiene,
            es_sesion_juego: es_juego,
        }) {
            registrar!("[ventana] la ventana perdió el foco con el juego activo: a la bandeja");
            self.encolar(Orden::Destruir);
        }
    }

    fn sesion_iniciada(&self) {
        let _ = self.decidir(Suceso::SesionIniciada);
    }

    fn sesion_terminada(&self) {
        let _ = self.decidir(Suceso::SesionTerminada);
    }

    fn hwnd(&self) -> Option<isize> {
        *bloquear(&self.hwnd)
    }

    fn dialogo(&self, abierto: bool) {
        // Al cerrar un diálogo con una destrucción aplazada, la máquina pide
        // destruir: se re-encola (ya sin diálogo, se hará de verdad).
        if let Accion::Destruir = self.decidir(Suceso::Dialogo(abierto)) {
            self.encolar(Orden::Destruir);
        }
    }

    fn marcar_bandeja(&self, ok: bool) {
        let _ = self.decidir(Suceso::BandejaCreada(ok));
    }
}

/// Lo que vive en el hilo trabajador.
struct Trabajador {
    app: AppHandle,
    buzon: Arc<Buzon>,
    config: Option<WindowConfig>,
    maquina: Arc<Mutex<MaquinaVentana>>,
    hwnd: Arc<Mutex<Option<isize>>>,
}

impl Trabajador {
    fn correr(self, cola: Receiver<Orden>) {
        for orden in cola {
            match orden {
                Orden::CrearOMostrar { es_arranque } => self.crear_o_mostrar(es_arranque),
                Orden::Destruir => self.destruir_respetando_dialogo(),
                Orden::Detectar => self.detectar(),
            }
        }
    }

    fn decidir(&self, suceso: Suceso) -> Accion {
        bloquear(&self.maquina).recibir(suceso)
    }

    fn crear_o_mostrar(&self, es_arranque: bool) {
        if let Some(ventana) = self.app.get_webview_window(ETIQUETA) {
            let r = ventana
                .unminimize()
                .and_then(|()| ventana.show())
                .and_then(|()| ventana.set_focus());
            if let Err(error) = r {
                registrar!("[ventana] no se pudo mostrar: {error}");
            }
            self.anotar_hwnd(&ventana);
            return;
        }
        let Some(config) = &self.config else {
            registrar!("[ventana] no hay config de la ventana main: no se puede crear");
            self.tras_fallo_de_creacion(es_arranque);
            return;
        };
        match WebviewWindowBuilder::from_config(&self.app, config).and_then(|c| c.build()) {
            Ok(ventana) => {
                self.anotar_hwnd(&ventana);
                // La config trae `"visible": false`: se muestra y se enfoca.
                if let Err(error) = ventana.show().and_then(|()| ventana.set_focus()) {
                    registrar!("[ventana] creada pero no se pudo mostrar: {error}");
                }
                // No se supone el foco: la máquina parte "sin foco conocido" y
                // solo los eventos `Focused` reales lo cambian. Si `set_focus`
                // no logra traer la ventana al frente (Windows a veces lo
                // bloquea) y nunca llega un `Focused(true)`, al detectar el
                // juego se la da por sin foco y se oculta ya, en vez de quedar
                // esperando un `Focused(false)` que no vendría.
                registrar!("[ventana] ventana creada");
            }
            Err(error) => {
                registrar!("[ventana] no se pudo crear la ventana: {error}");
                self.tras_fallo_de_creacion(es_arranque);
            }
        }
    }

    /// Un fallo al crear la ventana queda en el registro técnico (lo escribe
    /// quien llama, con el error real) y deja la máquina limpia (sin foco, sin
    /// espera y sin destrucción pendiente) para que el próximo intento parta de
    /// cero. La app sigue y el próximo clic en la bandeja reintenta; solo si
    /// falla en el arranque y tampoco hay bandeja, se cierra con `exit(1)` para
    /// no quedar viva sin ninguna interfaz.
    fn tras_fallo_de_creacion(&self, es_arranque: bool) {
        let hay_bandeja = {
            let mut maquina = bloquear(&self.maquina);
            maquina.recibir(Suceso::CreacionFallida);
            maquina.hay_bandeja()
        };
        if debe_salir_si_no_se_crea(es_arranque, hay_bandeja) {
            registrar!(
                "[ventana] no se pudo crear la ventana en el arranque y no hay bandeja: se cierra la app"
            );
            self.app.exit(1);
        } else {
            registrar!(
                "[ventana] la app sigue sin ventana; el próximo clic en la bandeja reintenta crearla"
            );
        }
    }

    /// Antes de destruir, la máquina gatea por el diálogo: si hay uno abierto,
    /// se aplaza (y correrá al cerrarlo); si no, se destruye de verdad.
    fn destruir_respetando_dialogo(&self) {
        match self.decidir(Suceso::IntentarDestruir) {
            Accion::Destruir => self.destruir(),
            _ => registrar!("[ventana] destruir aplazado: hay un diálogo abierto"),
        }
    }

    fn destruir(&self) {
        match self.app.get_webview_window(ETIQUETA) {
            Some(ventana) => match ventana.destroy() {
                Ok(()) => {
                    self.al_quedar_sin_ventana();
                    registrar!("[ventana] ventana destruida: la app sigue en la bandeja");
                }
                Err(error) => registrar!("[ventana] no se pudo destruir: {error}"),
            },
            None => self.al_quedar_sin_ventana(),
        }
    }

    fn detectar(&self) {
        if self.app.get_webview_window(ETIQUETA).is_none() {
            return; // ya no hay ventana: nada que ocultar
        }
        match self.decidir(Suceso::JuegoDetectado) {
            Accion::Destruir => {
                registrar!("[ventana] juego detectado sin foco: a la bandeja");
                self.destruir_respetando_dialogo();
            }
            _ => registrar!(
                "[ventana] juego detectado: la ventana sigue abierta (tiene el foco o no hay bandeja)"
            ),
        }
    }

    fn anotar_hwnd<R: tauri::Runtime>(&self, ventana: &tauri::WebviewWindow<R>) {
        match ventana.hwnd() {
            Ok(h) => *bloquear(&self.hwnd) = Some(h.0 as isize),
            Err(error) => registrar!("[ventana] no se pudo leer el HWND: {error}"),
        }
    }

    /// Al quedar sin ventana (destruida o ya inexistente): React deja de
    /// escuchar, se olvida el `HWND` y la máquina limpia su estado de ventana.
    fn al_quedar_sin_ventana(&self) {
        self.buzon.ventana_destruida();
        *bloquear(&self.hwnd) = None;
        let _ = self.decidir(Suceso::VentanaDestruida);
    }
}

fn bloquear<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
