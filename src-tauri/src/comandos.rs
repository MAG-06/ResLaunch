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
//! `async` para no congelar la ventana mientras esperan. `elegir_exe` y
//! `elegir_imagen` también son `async`: el diálogo corre en su propio hilo y
//! la ventana no espera.
//!
//! `invoke("guardar_juego", { juego })`: los campos de `juego` van en
//! snake_case, igual que en la respuesta de `listar_juegos`.
//!
//! Portadas: `invoke("poner_portada", { id, ruta })`,
//! `invoke("quitar_portada", { id })` e `invoke("leer_portada", { id })`.
//! `poner_portada` y `quitar_portada` esperan el turno; `leer_portada` lee y
//! codifica hasta 2 MB. Los tres son `async` para no frenar la ventana.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, State};

use crate::casos_uso::{
    AplicarModo, Avisos, Buzon, Consultas, ConsultasSteam, ControlSesion, GestionarInicio,
    GestionarJuegos, IniciarJuego, Origen, PuertosJuego, RecuperarSesion, Restaurar,
    TerminarSesion, TiemposVigilancia, TrabajadorAtajo,
};
use crate::dominio::{
    AccionSalir, BibliotecaSteam, ErrorApp, EstadoAtajo, EstadoInicio, Evento, Juego, JuegoEntrada,
    Modo, Monitor, SalirSolicitado, Sesion, TipoSesion, Ventana,
};
use crate::puertos::{
    Atajo, ControlVentana, Inicio, Notificador, RepoPortadas, SelectorArchivos, Ventanas,
};

/// Cuánto se espera el turno al cerrar la app antes de saltarse la limpieza.
const ESPERA_AL_SALIR: Duration = Duration::from_millis(300);

/// Lo que se guarda en `tauri::State`.
pub struct Estado {
    consultas: Consultas,
    aplicar: AplicarModo,
    terminar: TerminarSesion,
    /// Compartido con el hilo trabajador del atajo.
    restaurar: Arc<Restaurar>,
    recuperar: RecuperarSesion,
    jugar: IniciarJuego,
    gestionar: GestionarJuegos,
    /// Steam y ventanas abiertas (solo lectura, sin turno).
    consultas_steam: ConsultasSteam,
    /// "Iniciar con Windows". No toca la sesión ni la pantalla, así que no
    /// toma el turno.
    inicio: GestionarInicio,
    /// Solo abre un diálogo: no toca `games.json` ni la sesión, así que no
    /// necesita caso de uso ni turno.
    selector: Arc<dyn SelectorArchivos + Send + Sync>,
    /// Turno compartido con `jugar`, `detener`, `gestionar`, el hilo de
    /// vigilancia y el del atajo.
    control: Arc<ControlSesion>,
    notificador: Arc<dyn Notificador + Send + Sync>,
    /// Lo que pasó mientras React no escuchaba (restauración, error, salir).
    /// Lo entrega `tomar_avisos` al montar.
    buzon: Arc<Buzon>,
    /// Crea/destruye la ventana y su WebView. En la bandeja no hay ninguna.
    control_ventana: Arc<dyn ControlVentana + Send + Sync>,
    /// El atajo de emergencia, para pararlo al salir.
    atajo: Mutex<Option<Arc<dyn Atajo + Send + Sync>>>,
    /// Lo que respondió `Atajo::iniciar`.
    atajo_registrado: AtomicBool,
}

impl Estado {
    pub fn new(
        puertos: PuertosJuego,
        selector: Arc<dyn SelectorArchivos + Send + Sync>,
        portadas: Arc<dyn RepoPortadas + Send + Sync>,
        inicio: Arc<dyn Inicio + Send + Sync>,
        ventanas: Arc<dyn Ventanas + Send + Sync>,
        buzon: Arc<Buzon>,
        tiempos: TiemposVigilancia,
    ) -> Self {
        let control = Arc::new(ControlSesion::new());
        // `steam` y `control_ventana` ya vienen en `puertos`: se toman de ahí
        // (y no como argumentos aparte) para no inflar la firma.
        let PuertosJuego {
            pantalla,
            repo,
            juegos,
            lanzador,
            notificador,
            steam,
            control_ventana,
            ..
        } = &puertos;
        let steam = steam.clone();
        let control_ventana = control_ventana.clone();
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            repo.clone(),
            lanzador.clone(),
            portadas.clone(),
            steam.clone(),
            control.clone(),
        );
        Self {
            consultas: Consultas::new(pantalla.clone(), repo.clone(), juegos.clone(), portadas),
            consultas_steam: ConsultasSteam::new(steam, ventanas),
            aplicar: AplicarModo::new(pantalla.clone(), repo.clone()),
            terminar: TerminarSesion::new(pantalla.clone(), repo.clone()),
            restaurar: Arc::new(Restaurar::new(
                pantalla.clone(),
                repo.clone(),
                notificador.clone(),
                control.clone(),
                control_ventana.clone(),
            )),
            recuperar: RecuperarSesion::new(
                pantalla.clone(),
                repo.clone(),
                notificador.clone(),
                buzon.clone(),
            ),
            notificador: notificador.clone(),
            jugar: IniciarJuego::new(puertos, control.clone(), tiempos),
            gestionar,
            inicio: GestionarInicio::new(inicio),
            selector,
            control,
            buzon,
            control_ventana,
            atajo: Mutex::new(None),
            atajo_registrado: AtomicBool::new(false),
        }
    }

    /// La ventana y su WebView (para la X, el foco y mostrar desde la bandeja).
    pub fn control(&self) -> &Arc<dyn ControlVentana + Send + Sync> {
        &self.control_ventana
    }

    /// Lo que React pide al montar: los avisos que se guardaron sin ventana.
    /// Desde esta llamada, Rust considera que React escucha.
    pub fn tomar_avisos(&self) -> Avisos {
        self.buzon.tomar()
    }

    /// Al arrancar (desde `setup`, después de `recuperar_al_arrancar`):
    /// arranca el hilo trabajador y registra el atajo. Si no se puede, queda
    /// en el registro técnico, `estado_atajo` dice `registrado: false` y la
    /// app sigue normal.
    pub fn iniciar_atajo(&self, atajo: Arc<dyn Atajo + Send + Sync>) {
        let (aviso, avisos) = mpsc::sync_channel(1);
        // El trabajador queda suelto: termina solo cuando el atajo suelta
        // `aviso` (al pararlo, o enseguida si no se pudo registrar).
        if let Err(error) =
            TrabajadorAtajo::arrancar(self.restaurar.clone(), self.notificador.clone(), avisos)
        {
            registrar!("[atajo] no se pudo crear el hilo trabajador: {error}; sin atajo");
            return;
        }
        let registrado = atajo.iniciar(aviso);
        self.atajo_registrado.store(registrado, Ordering::Relaxed);
        *self.atajo.lock().unwrap_or_else(PoisonError::into_inner) = Some(atajo);
    }

    /// Qué sesión hay ahora, leída **sin turno** (solo lee el archivo; no
    /// espera a `jugar`). Para la X y la bandeja.
    pub fn tipo_sesion(&self) -> TipoSesion {
        TipoSesion::de(&self.consultas.estado_sesion())
    }

    /// "Detener" / "Restaurar pantalla" del menú de la bandeja. Vuelve a
    /// mirar la sesión (con el turno) en vez de confiar en el texto del
    /// menú. Si falla, evento `error` con el código.
    pub fn accion_bandeja(&self) {
        match self.restaurar.terminar(Origen::Bandeja) {
            Ok(None) => registrar!("[bandeja] no hay sesión: no se hace nada"),
            Ok(Some(_)) => registrar!("[bandeja] pantalla restaurada"),
            Err(error) => {
                registrar!("[bandeja] no se pudo restaurar: {error}");
                self.notificador.emitir(Evento::Error(error));
            }
        }
    }

    /// "Salir" desde la bandeja. Con sesión emite `salir-solicitado` (React
    /// confirma y llama a `salir`); quien llama muestra la ventana. Sin
    /// sesión, hay que cerrar ya.
    pub fn pedir_salir(&self) -> AccionSalir {
        let accion = self.tipo_sesion().al_salir();
        if accion == AccionSalir::Preguntar {
            registrar!("[bandeja] Salir con una sesión activa: se pide confirmación");
            self.notificador
                .emitir(Evento::SalirSolicitado(SalirSolicitado {}));
        }
        accion
    }

    /// Lo que responde `estado_atajo`.
    pub fn estado_atajo(&self) -> EstadoAtajo {
        EstadoAtajo::new(self.atajo_registrado.load(Ordering::Relaxed))
    }

    /// Al cerrar (`RunEvent::Exit`, antes de `terminar_al_salir`): quita el
    /// atajo y para su hilo.
    pub fn detener_atajo(&self) {
        let atajo = self
            .atajo
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(atajo) = atajo {
            atajo.detener();
        }
    }

    /// Al arrancar (desde `setup`): limpia o restaura una sesión vieja.
    /// Los avisos salen por el `Notificador`.
    pub fn recuperar_al_arrancar(&self) {
        let _ = self.control.con_turno(|_| self.recuperar.ejecutar());
    }

    /// Al cerrar (`RunEvent::Exit`), en un solo turno: corta la vigilancia
    /// (para que su hilo no intente restaurar mientras la app se cierra) y
    /// `terminar()` de mejor esfuerzo, sin eventos (con datos dañados también
    /// hace la salida de emergencia). Si el turno sigue tomado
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
    // "Aplicar" es otra partida que no es de juego: su restauración irá con
    // `de_juego: false` y se limpian los avisos de la anterior.
    estado.buzon.nueva_partida(false);
    estado
        .control
        .con_turno(|_| estado.aplicar.ejecutar(&monitor_id, modo))
}

/// Lo que React pide al montar (después de suscribirse): los avisos que se
/// guardaron mientras no había WebView —última restauración, último error y si
/// quedó un "Salir" pendiente—. Entrega una sola vez y limpia. Nunca da error.
#[tauri::command]
pub fn tomar_avisos(estado: State<'_, Estado>) -> Avisos {
    estado.tomar_avisos()
}

/// Responde la sesión inactiva. Sin evento, salvo con datos dañados
/// (`modo-restaurado "sesion_danada"`). Si restaura bien, corta la
/// vigilancia (si hay); con un error sigue, para que pueda terminar sola.
#[tauri::command]
pub async fn restaurar(estado: State<'_, Estado>) -> Result<Sesion, ErrorApp> {
    estado.restaurar.ejecutar(Origen::Restaurar)
}

/// `{ registrado, combinacion: "Ctrl+Alt+Shift+R" }`. Sin errores.
#[tauri::command]
pub fn estado_atajo(estado: State<'_, Estado>) -> EstadoAtajo {
    estado.estado_atajo()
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

/// Cierra la app (responde `null`, sin errores). La limpieza es la de
/// siempre al salir: se para el atajo y se termina la sesión, sin eventos.
/// React lo llama después de confirmar un `salir-solicitado`.
#[tauri::command]
pub fn salir(app: AppHandle) {
    registrar!("[salir] pedido por el frontend");
    app.exit(0);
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

/// Como `elegir_exe`, con filtro de imágenes (PNG, JPG, WebP). Comparte el
/// "uno a la vez" con `elegir_exe`. Responde la ruta o `null`.
#[tauri::command]
pub async fn elegir_imagen(estado: State<'_, Estado>) -> Result<Option<String>, ErrorApp> {
    Ok(estado.selector.elegir_imagen())
}

/// Copia la imagen a `portadas/` y responde el juego con su `portada`.
/// Se puede aunque el juego esté en uso.
#[tauri::command]
pub async fn poner_portada(
    estado: State<'_, Estado>,
    id: String,
    ruta: String,
) -> Result<Juego, ErrorApp> {
    estado.gestionar.poner_portada(&id, &ruta)
}

/// Responde el juego con `portada: null`. Sin portada no es error.
#[tauri::command]
pub async fn quitar_portada(estado: State<'_, Estado>, id: String) -> Result<Juego, ErrorApp> {
    estado.gestionar.quitar_portada(&id)
}

/// `data:image/<tipo>;base64,…` o `null` si no hay una portada que sirva.
#[tauri::command]
pub async fn leer_portada(
    estado: State<'_, Estado>,
    id: String,
) -> Result<Option<String>, ErrorApp> {
    estado.consultas.leer_portada(&id)
}

/// Juegos instalados de Steam, con su ruta. Error: `FALLO_STEAM`. `async`
/// para no frenar la ventana (lee archivos); no toma el turno.
#[tauri::command]
pub async fn listar_juegos_steam(estado: State<'_, Estado>) -> Result<BibliotecaSteam, ErrorApp> {
    estado.consultas_steam.listar_juegos_steam()
}

/// Portada de un juego de Steam como `data:image/<tipo>;base64,…`, o `null`.
/// Error: `DATOS_INVALIDOS` si el `appid` no es solo dígitos.
/// `invoke("leer_portada_steam", { appid })`.
#[tauri::command]
pub async fn leer_portada_steam(
    estado: State<'_, Estado>,
    appid: String,
) -> Result<Option<String>, ErrorApp> {
    estado.consultas_steam.leer_portada_steam(&appid)
}

/// Pone la portada de un juego tomándola de Steam. Errores:
/// `DATOS_INVALIDOS`, `IMAGEN_INVALIDA`, `JUEGO_NO_EXISTE`, `FALLO_GUARDAR`.
/// `invoke("poner_portada_steam", { id, appid })`.
#[tauri::command]
pub async fn poner_portada_steam(
    estado: State<'_, Estado>,
    id: String,
    appid: String,
) -> Result<Juego, ErrorApp> {
    estado.gestionar.poner_portada_steam(&id, &appid)
}

/// Ventanas abiertas, para el botón "Detectar". Sin errores (el `Result` es
/// solo porque Tauri lo pide en los comandos `async` con `State`). `async`
/// para no frenar la ventana; no toma el turno.
#[tauri::command]
pub async fn listar_ventanas(estado: State<'_, Estado>) -> Result<Vec<Ventana>, ErrorApp> {
    Ok(estado.consultas_steam.listar_ventanas())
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

/// `{ estado: "activado" | "desactivado" | "bloqueado" }`. Error:
/// `FALLO_INICIO`. `async` para no frenar la ventana (lee el registro); no
/// toma el turno.
#[tauri::command]
pub async fn estado_inicio(estado: State<'_, Estado>) -> Result<EstadoInicio, ErrorApp> {
    estado.inicio.estado()
}

/// Enciende (`activo: true`) o apaga (`false`) el inicio con Windows y
/// responde el estado como quedó. `invoke("poner_inicio", { activo })`.
/// Error: `FALLO_INICIO`.
#[tauri::command]
pub async fn poner_inicio(
    estado: State<'_, Estado>,
    activo: bool,
) -> Result<EstadoInicio, ErrorApp> {
    estado.inicio.poner(activo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{
        AtajoSimulado, ControlVentanaSimulado, InicioSimulado, LanzadorSimulado,
        NotificadorMemoria, PantallaSimulada, RepoJuegosMemoria, RepoPortadasMemoria,
        RepoSesionMemoria, SelectorArchivosSimulado, SteamSimulado, VentanasSimulado,
        VigilanteSimulado,
    };
    use crate::casos_uso::{AplicarModo, Buzon, NotificadorBuzon, RestauracionAviso};
    use crate::dominio::{Evento, Modo, Motivo};
    use crate::puertos::{Pantalla, RepoSesion};

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        notificador: Arc<NotificadorMemoria>,
        buzon: Arc<Buzon>,
        estado: Estado,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let notificador = Arc::new(NotificadorMemoria::default());
        let buzon = Arc::new(Buzon::new());
        // Como en producción: los eventos pasan por el buzón antes de emitirse.
        let notificador_buzon = Arc::new(NotificadorBuzon::new(notificador.clone(), buzon.clone()));
        let estado = Estado::new(
            PuertosJuego {
                pantalla: pantalla.clone(),
                repo: repo.clone(),
                juegos: Arc::new(RepoJuegosMemoria::con_ejemplos()),
                lanzador: Arc::new(LanzadorSimulado::new(&[])),
                vigilante: Arc::new(VigilanteSimulado::new()),
                notificador: notificador_buzon,
                steam: Arc::new(SteamSimulado::con_juegos()),
                control_ventana: Arc::new(ControlVentanaSimulado::new()),
            },
            Arc::new(SelectorArchivosSimulado::new()),
            Arc::new(RepoPortadasMemoria::new()),
            Arc::new(InicioSimulado::new()),
            Arc::new(VentanasSimulado::new()),
            buzon.clone(),
            TiemposVigilancia::default(),
        );
        Entorno {
            pantalla,
            repo,
            notificador,
            buzon,
            estado,
        }
    }

    #[test]
    fn terminar_al_salir_con_danado_hace_la_salida_sin_evento() {
        let e = entorno();
        e.repo.forzar_danado(true);
        e.pantalla
            .fijar_modo_actual(PantallaSimulada::ID_PRINCIPAL, Modo::new(1440, 1080, 60));

        e.estado.terminar_al_salir();

        assert_eq!(e.repo.apartados(), 1);
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.pantalla
                .modo_actual(PantallaSimulada::ID_PRINCIPAL)
                .unwrap(),
            Modo::new(1920, 1080, 60)
        );
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn al_arrancar_si_no_se_puede_abrir_no_hay_salida() {
        let e = entorno();
        e.repo.forzar_datos_invalidos(true);

        e.estado.recuperar_al_arrancar();

        assert_eq!(e.pantalla.llamadas().registro, 0);
        assert_eq!(e.repo.apartados(), 0);
        assert_eq!(
            e.notificador.eventos(),
            vec![crate::dominio::Evento::Error(ErrorApp::datos_invalidos())]
        );
    }

    #[test]
    fn sin_atajo_iniciado_estado_atajo_dice_no_registrado() {
        let e = entorno();
        assert_eq!(e.estado.estado_atajo(), EstadoAtajo::new(false));
        e.estado.detener_atajo(); // no hace nada
    }

    #[test]
    fn atajo_registrado_restaura_y_al_salir_se_para() {
        let e = entorno();
        let atajo = Arc::new(AtajoSimulado::new(true));
        e.estado.iniciar_atajo(atajo.clone());
        assert_eq!(
            e.estado.estado_atajo(),
            EstadoAtajo {
                registrado: true,
                combinacion: "Ctrl+Alt+Shift+R".into()
            }
        );
        AplicarModo::new(e.pantalla.clone(), e.repo.clone())
            .ejecutar(PantallaSimulada::ID_PRINCIPAL, Modo::new(1440, 1080, 60))
            .unwrap();

        assert!(atajo.pulsar());
        assert!(
            e.notificador
                .esperar(Duration::from_secs(5), |ev| ev.len() == 1)
        );
        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::modo_restaurado(
                Motivo::Atajo,
                Modo::new(1920, 1080, 60)
            )]
        );

        e.estado.detener_atajo();
        assert!(!atajo.pulsar(), "parado: ya no avisa");
    }

    #[test]
    fn registro_fallido_da_registrado_false_y_la_app_sigue() {
        let e = entorno();
        let atajo = Arc::new(AtajoSimulado::new(false));
        e.estado.iniciar_atajo(atajo.clone());

        assert!(!e.estado.estado_atajo().registrado);
        assert!(!atajo.pulsar());
        // Lo demás funciona igual.
        AplicarModo::new(e.pantalla.clone(), e.repo.clone())
            .ejecutar(PantallaSimulada::ID_PRINCIPAL, Modo::new(1440, 1080, 60))
            .unwrap();
        assert_eq!(
            e.estado.restaurar.ejecutar(Origen::Restaurar).unwrap(),
            Sesion::inactiva()
        );
        assert_eq!(
            e.estado.consultas.estado_sesion().unwrap(),
            Sesion::inactiva()
        );
        e.estado.detener_atajo();
    }

    // ---------- Bandeja, X y Salir ----------

    fn guardar(e: &Entorno, juego: Option<&str>) {
        let sesion = Sesion::nueva(
            PantallaSimulada::ID_PRINCIPAL,
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-30T12:00:00Z".into(),
        )
        .con_juego(juego.map(String::from));
        e.repo.guardar(&sesion).unwrap();
        e.pantalla
            .fijar_modo_actual(PantallaSimulada::ID_PRINCIPAL, Modo::new(1440, 1080, 60));
    }

    #[test]
    fn tipo_sesion_para_la_x_y_el_menu() {
        let e = entorno();
        assert_eq!(e.estado.tipo_sesion(), TipoSesion::Ninguna);
        assert!(!e.estado.tipo_sesion().ocultar_al_cerrar());

        guardar(&e, Some("brawl"));
        assert_eq!(e.estado.tipo_sesion(), TipoSesion::Juego);
        assert!(e.estado.tipo_sesion().ocultar_al_cerrar());
        assert_eq!(e.estado.tipo_sesion().item_bandeja().texto, "Detener");

        let e = entorno();
        guardar(&e, None);
        assert_eq!(e.estado.tipo_sesion(), TipoSesion::Aplicar);
        assert!(!e.estado.tipo_sesion().ocultar_al_cerrar());

        let e = entorno();
        e.repo.forzar_danado(true);
        assert_eq!(e.estado.tipo_sesion(), TipoSesion::Danada);
        assert!(!e.estado.tipo_sesion().ocultar_al_cerrar());
    }

    #[test]
    fn tipo_sesion_no_espera_el_turno() {
        let e = entorno();
        guardar(&e, Some("brawl"));
        let tipo = e.estado.control.con_turno(|_| e.estado.tipo_sesion());
        assert_eq!(tipo, TipoSesion::Juego);
    }

    #[test]
    fn accion_bandeja_con_juego_emite_detener_y_con_aplicar_restaurar() {
        for (juego, motivo) in [(Some("brawl"), Motivo::Detener), (None, Motivo::Restaurar)] {
            let e = entorno();
            guardar(&e, juego);

            e.estado.accion_bandeja();

            assert_eq!(
                e.notificador.eventos(),
                vec![Evento::modo_restaurado(motivo, Modo::new(1920, 1080, 60))]
            );
            assert_eq!(e.estado.tipo_sesion(), TipoSesion::Ninguna);
        }
    }

    #[test]
    fn accion_bandeja_con_danado_emite_sesion_danada() {
        let e = entorno();
        e.repo.forzar_danado(true);

        e.estado.accion_bandeja();

        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::modo_restaurado(
                Motivo::SesionDanada,
                Modo::new(1920, 1080, 60)
            )]
        );
    }

    #[test]
    fn accion_bandeja_si_falla_emite_error_con_el_codigo() {
        let e = entorno();
        guardar(&e, None);
        e.pantalla.forzar_fallo_restaurar(true);

        e.estado.accion_bandeja();

        assert_eq!(
            e.notificador.eventos(),
            vec![Evento::Error(ErrorApp::fallo_restaurar())]
        );
        assert_eq!(
            e.estado.tipo_sesion(),
            TipoSesion::Aplicar,
            "la sesión sigue"
        );
    }

    #[test]
    fn accion_bandeja_sin_sesion_no_hace_nada() {
        let e = entorno();
        e.estado.accion_bandeja();
        assert!(e.notificador.eventos().is_empty());
        assert_eq!(e.pantalla.cambios(), 0);
    }

    #[test]
    fn tomar_avisos_entrega_lo_que_paso_sin_ventana_y_limpia() {
        let e = entorno();
        // Como una sesión de juego en curso (sesion-iniciada marca de_juego).
        e.buzon.nueva_partida(true);
        guardar(&e, Some("brawl"));

        // Pasa algo sin ventana: se detiene desde la bandeja.
        e.estado.accion_bandeja();

        let avisos = e.estado.tomar_avisos();
        assert_eq!(
            avisos.restauracion,
            Some(RestauracionAviso {
                motivo: Motivo::Detener,
                modo: Modo::new(1920, 1080, 60),
                de_juego: true,
            })
        );
        assert!(
            e.estado.tomar_avisos().restauracion.is_none(),
            "se entrega una sola vez"
        );
    }

    #[test]
    fn salir_con_sesion_emite_salir_solicitado_y_sin_sesion_sale_ya() {
        let e = entorno();
        assert_eq!(e.estado.pedir_salir(), AccionSalir::SalirYa);
        assert!(e.notificador.eventos().is_empty());

        for juego in [Some("brawl"), None] {
            let e = entorno();
            guardar(&e, juego);

            assert_eq!(e.estado.pedir_salir(), AccionSalir::Preguntar);

            assert_eq!(
                e.notificador.eventos(),
                vec![Evento::SalirSolicitado(SalirSolicitado {})]
            );
            assert!(
                e.repo.leer().unwrap().unwrap().activa,
                "pedir no termina nada"
            );
        }
    }
}
