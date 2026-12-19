//! Atajo de emergencia: qué pasa al pulsarlo.
//!
//! El adaptador del atajo solo avisa por un canal (`sync_channel(1)` +
//! `try_send`, así nunca se traba su bucle de mensajes). Este hilo
//! trabajador (`reslaunch-atajo-trabajo`, de vida larga) recibe el aviso y,
//! sin confirmación:
//! - con sesión (de juego o de "Aplicar") → [`Restaurar`] con
//!   [`Origen::Atajo`]: restaura, corta la vigilancia y emite
//!   `modo-restaurado "atajo"` (`"sesion_danada"` si los datos estaban
//!   dañados). No cierra el juego;
//! - sin sesión → solo el registro técnico;
//! - si falla → evento `error` con el código tal cual (normalmente
//!   `FALLO_RESTAURAR`).
//!
//! Espera el turno como cualquier comando. Después de cada pulsación vacía
//! lo que se haya acumulado mientras restauraba: dos pulsaciones seguidas
//! restauran una sola vez. Termina cuando se suelta el último `SyncSender`
//! (al parar el atajo o si no se pudo registrar).

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};

use super::{Origen, Restaurar};
use crate::dominio::Evento;
use crate::puertos::Notificador;

/// El hilo trabajador del atajo.
pub struct TrabajadorAtajo {
    hilo: JoinHandle<()>,
    atendidas: Arc<AtomicUsize>,
}

impl TrabajadorAtajo {
    /// Arranca el hilo. Error solo si el sistema no deja crear el hilo.
    pub fn arrancar(
        restaurar: Arc<Restaurar>,
        notificador: Arc<dyn Notificador + Send + Sync>,
        avisos: Receiver<()>,
    ) -> io::Result<Self> {
        let atendidas = Arc::new(AtomicUsize::new(0));
        let contador = atendidas.clone();
        let hilo = thread::Builder::new()
            .name("reslaunch-atajo-trabajo".into())
            .spawn(move || {
                for () in &avisos {
                    contador.fetch_add(1, Ordering::Relaxed);
                    usar_atajo(&restaurar, &*notificador);
                    let descartadas = avisos.try_iter().count();
                    if descartadas > 0 {
                        registrar!(
                            "[atajo] se ignoraron {descartadas} pulsaciones mientras se restauraba"
                        );
                    }
                }
            })?;
        Ok(Self { hilo, atendidas })
    }

    /// Cuántas pulsaciones se atendieron (sin contar las descartadas).
    pub fn atendidas(&self) -> usize {
        self.atendidas.load(Ordering::Relaxed)
    }

    /// Espera a que el hilo termine (después de soltar el `SyncSender`).
    pub fn esperar(self) {
        if self.hilo.join().is_err() {
            registrar!("[atajo] el hilo trabajador entró en pánico");
        }
    }
}

fn usar_atajo(restaurar: &Restaurar, notificador: &dyn Notificador) {
    registrar!("[atajo] pulsado");
    match restaurar.terminar(Origen::Atajo) {
        Ok(None) => registrar!("[atajo] no hay sesión: no se hace nada"),
        Ok(Some(_)) => registrar!("[atajo] pantalla restaurada"),
        Err(error) => {
            registrar!("[atajo] no se pudo restaurar: {error}");
            notificador.emitir(Evento::Error(error));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::adaptadores::simulado::{
        AtajoSimulado, ControlVentanaSimulado, LanzadorSimulado, NotificadorMemoria,
        PantallaSimulada, RepoJuegosMemoria, RepoSesionMemoria, SteamSimulado, Vida,
        VigilanteSimulado,
    };
    use crate::casos_uso::{
        AplicarModo, ControlSesion, IniciarJuego, PuertosJuego, TiemposVigilancia,
    };
    use crate::dominio::{ErrorApp, Modo, Motivo, Sesion};
    use crate::puertos::{Atajo, Pantalla, RepoSesion};

    const ID: &str = PantallaSimulada::ID_PRINCIPAL;
    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const ESTIRADO: Modo = Modo::new(1440, 1080, 60);
    const TOPE: Duration = Duration::from_secs(5);

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        notificador: Arc<NotificadorMemoria>,
        control: Arc<ControlSesion>,
        atajo: AtajoSimulado,
        trabajador: TrabajadorAtajo,
    }

    fn entorno() -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let notificador = Arc::new(NotificadorMemoria::default());
        let control = Arc::new(ControlSesion::new());
        let restaurar = Arc::new(Restaurar::new(
            pantalla.clone(),
            repo.clone(),
            notificador.clone(),
            control.clone(),
            Arc::new(ControlVentanaSimulado::new()),
        ));
        let (aviso, avisos) = mpsc::sync_channel(1);
        let atajo = AtajoSimulado::new(true);
        assert!(atajo.iniciar(aviso));
        let trabajador = TrabajadorAtajo::arrancar(restaurar, notificador.clone(), avisos).unwrap();
        Entorno {
            pantalla,
            repo,
            notificador,
            control,
            atajo,
            trabajador,
        }
    }

    /// Suelta el atajo y espera a que el trabajador termine todo.
    fn terminar(e: Entorno) -> (usize, Arc<NotificadorMemoria>) {
        e.atajo.detener();
        let atendidas = e.trabajador.atendidas.clone();
        e.trabajador.esperar();
        (atendidas.load(Ordering::Relaxed), e.notificador)
    }

    fn aplicar(e: &Entorno) {
        AplicarModo::new(e.pantalla.clone(), e.repo.clone())
            .ejecutar(ID, ESTIRADO)
            .unwrap();
    }

    #[test]
    fn con_sesion_de_aplicar_restaura_y_emite_atajo() {
        let e = entorno();
        aplicar(&e);

        assert!(e.atajo.pulsar());
        let (atendidas, notificador) = {
            let pantalla = e.pantalla.clone();
            let repo = e.repo.clone();
            let r = terminar(e);
            assert_eq!(pantalla.modo_actual(ID).unwrap(), ORIGINAL);
            assert_eq!(repo.leer().unwrap(), None);
            r
        };

        assert_eq!(atendidas, 1);
        assert_eq!(
            notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::Atajo, ORIGINAL)]
        );
    }

    #[test]
    fn con_sesion_de_juego_restaura_emite_atajo_y_corta_la_vigilancia() {
        let e = entorno();
        let vigilante = Arc::new(VigilanteSimulado::new());
        vigilante.programar(
            VigilanteSimulado::PROCESO_DEMO,
            vec![Vida::new(100, 1, None)],
        );
        let juego = IniciarJuego::new(
            PuertosJuego {
                pantalla: e.pantalla.clone(),
                repo: e.repo.clone(),
                juegos: Arc::new(RepoJuegosMemoria::con_ejemplos()),
                lanzador: Arc::new(LanzadorSimulado::new(&[RepoJuegosMemoria::RUTA_DEMO])),
                vigilante,
                notificador: e.notificador.clone(),
                steam: Arc::new(SteamSimulado::con_juegos()),
                control_ventana: Arc::new(ControlVentanaSimulado::new()),
            },
            e.control.clone(),
            TiemposVigilancia {
                espera_maxima: Duration::from_secs(30),
                intervalo: Duration::from_millis(1),
                gracia: Duration::from_millis(1),
            },
        );
        let (_, hilo) = juego.ejecutar(RepoJuegosMemoria::ID_DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2));

        assert!(e.atajo.pulsar());
        // La vigilancia queda cortada: su hilo vuelve enseguida (el juego
        // "sigue vivo" para siempre, nadie lo cierra).
        hilo.join().unwrap();

        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado", "modo-restaurado"],
            "sin juego-cerrado: el juego no se cierra"
        );
        assert_eq!(
            e.notificador.eventos().last(),
            Some(&Evento::modo_restaurado(Motivo::Atajo, ORIGINAL))
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        terminar(e);
    }

    /// Un `IniciarJuego` que comparte el entorno del atajo, con un juego que se
    /// lanza con Steam (vigilancia por carpeta) y los `.exe` que devuelve el
    /// `SteamSimulado`. Tiempos largos: la vigilancia no termina sola.
    fn juego_de_steam(
        e: &Entorno,
        vigilante: Arc<VigilanteSimulado>,
        exes: Vec<&str>,
    ) -> IniciarJuego {
        let mut juego = RepoJuegosMemoria::juego(
            RepoJuegosMemoria::ID_STEAM,
            "Juego de Steam",
            RepoJuegosMemoria::RUTA_STEAM,
        );
        juego.argumentos = format!("-applaunch {}", RepoJuegosMemoria::APPID_STEAM);
        IniciarJuego::new(
            PuertosJuego {
                pantalla: e.pantalla.clone(),
                repo: e.repo.clone(),
                juegos: Arc::new(RepoJuegosMemoria::new(vec![juego])),
                lanzador: Arc::new(LanzadorSimulado::new(&[RepoJuegosMemoria::RUTA_STEAM])),
                vigilante,
                notificador: e.notificador.clone(),
                steam: Arc::new(SteamSimulado::con_juegos().con_exes(exes)),
                control_ventana: Arc::new(ControlVentanaSimulado::new()),
            },
            e.control.clone(),
            TiemposVigilancia {
                espera_maxima: Duration::from_secs(30),
                intervalo: Duration::from_millis(1),
                gracia: Duration::from_millis(1),
            },
        )
    }

    #[test]
    fn con_juego_de_steam_esperando_el_atajo_restaura_y_corta_la_vigilancia() {
        let e = entorno();
        // Sin programar ningún proceso: la vigilancia por carpeta se queda
        // esperando a que aparezca el juego.
        let juego = juego_de_steam(&e, Arc::new(VigilanteSimulado::new()), vec!["Juego.exe"]);
        let (_, hilo) = juego.ejecutar(RepoJuegosMemoria::ID_STEAM).unwrap();
        assert!(
            e.notificador.esperar(TOPE, |ev| ev.len() == 1),
            "sesion-iniciada"
        );

        assert!(e.atajo.pulsar());
        hilo.join().unwrap(); // la vigilancia, cortada, vuelve enseguida

        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "modo-restaurado"],
            "sin juego-detectado: el juego nunca apareció"
        );
        assert_eq!(
            e.notificador.eventos().last(),
            Some(&Evento::modo_restaurado(Motivo::Atajo, ORIGINAL))
        );
        assert_eq!(
            e.repo.leer().unwrap(),
            None,
            "sesion.json queda igual que con el atajo por nombre"
        );
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        terminar(e);
    }

    #[test]
    fn con_juego_de_steam_detectado_el_atajo_restaura_y_corta_la_vigilancia() {
        let e = entorno();
        let vigilante = Arc::new(VigilanteSimulado::new());
        vigilante.programar("Juego.exe", vec![Vida::new(100, 1, None)]);
        let juego = juego_de_steam(&e, vigilante, vec!["Juego.exe"]);
        let (_, hilo) = juego.ejecutar(RepoJuegosMemoria::ID_STEAM).unwrap();
        assert!(
            e.notificador.esperar(TOPE, |ev| ev.len() == 2),
            "iniciada + detectado"
        );

        assert!(e.atajo.pulsar());
        hilo.join().unwrap(); // el juego "sigue vivo": solo lo corta el atajo

        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado", "modo-restaurado"],
            "sin juego-cerrado: el juego no se cierra"
        );
        assert_eq!(
            e.notificador.eventos().last(),
            Some(&Evento::modo_restaurado(Motivo::Atajo, ORIGINAL))
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        terminar(e);
    }

    #[test]
    fn sin_sesion_no_hace_nada() {
        let e = entorno();
        let pantalla = e.pantalla.clone();

        assert!(e.atajo.pulsar());
        let (atendidas, notificador) = terminar(e);

        assert_eq!(atendidas, 1);
        assert!(notificador.eventos().is_empty());
        assert_eq!(pantalla.cambios(), 0);
    }

    #[test]
    fn con_datos_danados_emite_sesion_danada() {
        let e = entorno();
        e.repo.forzar_danado(true);
        let repo = e.repo.clone();

        assert!(e.atajo.pulsar());
        let (_, notificador) = terminar(e);

        assert_eq!(
            notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::SesionDanada, ORIGINAL)]
        );
        assert_eq!(repo.apartados(), 1);
    }

    #[test]
    fn si_falla_emite_error_fallo_restaurar_y_la_sesion_sigue() {
        let e = entorno();
        aplicar(&e);
        e.pantalla.forzar_fallo_restaurar(true);
        e.pantalla.forzar_fallo_registro(true);
        let ficha = e.control.con_turno(|t| t.nueva_vigilancia());
        let control = e.control.clone();
        let repo = e.repo.clone();

        assert!(e.atajo.pulsar());
        let (_, notificador) = terminar(e);

        assert_eq!(
            notificador.eventos(),
            vec![Evento::Error(ErrorApp::fallo_restaurar())]
        );
        assert!(repo.leer().unwrap().unwrap().activa, "la sesión sigue");
        assert!(
            control.con_turno(|t| t.es_vigente(&ficha)),
            "la vigilancia sigue"
        );
    }

    #[test]
    fn dos_pulsaciones_seguidas_restauran_una_sola_vez() {
        let e = entorno();
        aplicar(&e);

        // Con el turno tomado (como si `jugar` lo tuviera), el trabajador se
        // queda esperando con la primera pulsación; las siguientes se acumulan.
        e.control.con_turno(|_| {
            assert!(e.atajo.pulsar(), "primera");
            let limite = Instant::now() + TOPE;
            // Cuando la cola vuelve a aceptar, el trabajador ya tomó la primera.
            while !e.atajo.pulsar() {
                assert!(Instant::now() < limite, "el trabajador no tomó la primera");
                thread::sleep(Duration::from_millis(1));
            }
            assert!(!e.atajo.pulsar(), "la cola es de 1: esta se descarta");
        });
        let pantalla = e.pantalla.clone();
        let (atendidas, notificador) = terminar(e);

        assert_eq!(atendidas, 1, "la acumulada se vació sin atender");
        assert_eq!(pantalla.llamadas().restaurar, 1);
        assert_eq!(
            notificador.eventos(),
            vec![Evento::modo_restaurado(Motivo::Atajo, ORIGINAL)]
        );
    }

    #[test]
    fn espera_el_turno_si_otro_lo_tiene() {
        let e = entorno();
        aplicar(&e);

        e.control.con_turno(|_| {
            assert!(e.atajo.pulsar());
            thread::sleep(Duration::from_millis(50));
            assert!(
                e.notificador.eventos().is_empty(),
                "no restaura con el turno tomado"
            );
            assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ESTIRADO);
        });

        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 1));
        assert_eq!(e.pantalla.modo_actual(ID).unwrap(), ORIGINAL);
        assert_eq!(e.repo.leer().unwrap(), None::<Sesion>);
        terminar(e);
    }
}
