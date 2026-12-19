//! `jugar` y `detener`.
//!
//! `jugar(id)`, con el turno tomado:
//! 1. sesión activa → `SESION_ACTIVA`;
//! 2. juego → `JUEGO_NO_EXISTE`; exe → `EXE_NO_EXISTE` (antes de guardar nada);
//! 3. guarda la sesión con `juego_id` y aplica el perfil ([`AplicarModo`]);
//! 4. lanza; si falla → restaura y `FALLO_ABRIR_JUEGO`;
//! 5. `sesion-iniciada`, responde y la vigilancia sigue en otro hilo;
//! 6. espera `proceso_vigilar` (120 s / 2 s): si no aparece → restaura,
//!    `error PROCESO_NO_DETECTADO` y `modo-restaurado "error"`; si aparece
//!    → anota el `pid` en la sesión y `juego-detectado`;
//! 7. cuando muere (relanzamiento: se busca por nombre ahora y otra vez tras
//!    `gracia`; si aparece con otro pid, se anota) → `juego-cerrado` →
//!    restaura → `modo-restaurado "juego_cerrado"`.
//!
//! Si al restaurar los datos de la sesión estaban dañados, el motivo es
//! `"sesion_danada"` (salida de emergencia de [`TerminarSesion`]).
//!
//! `detener()`: [`Restaurar`] con [`Origen::Detener`]: restaura, corta la
//! vigilancia y emite `modo-restaurado "detener"`. No cierra el juego. Sin
//! sesión, nada.
//!
//! El hilo solo restaura o emite con el turno tomado y si su ficha sigue
//! vigente: así ni una vigilancia vieja termina una sesión nueva, ni
//! `detener` y el vigilante restauran a la vez.

use std::path::Path;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::{AplicarModo, ControlSesion, Ficha, Origen, Restaurar, TerminarSesion};
use crate::dominio::{
    ConjuntoJuego, ErrorApp, Evento, Juego, JuegoCerrado, JuegoDetectado, Motivo, Sesion,
    SesionIniciada, appid_de_lanzamiento, genericos_en, procesos_del_juego,
};
use crate::puertos::{
    ControlVentana, Lanzador, Notificador, Pantalla, RepoJuegos, RepoSesion, Steam, Vigilante,
};

/// Cada cuántos intentos se avisa en stderr mientras se espera el proceso.
const AVISAR_CADA: u32 = 5;

/// Tiempos de la vigilancia. Los tests los bajan a milisegundos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TiemposVigilancia {
    /// Cuánto se espera a que aparezca `proceso_vigilar`.
    pub espera_maxima: Duration,
    /// Cada cuánto se mira.
    pub intervalo: Duration,
    /// Relanzamiento: cuando muere el pid, cuánto se espera antes del segundo intento
    /// de buscarlo por nombre.
    pub gracia: Duration,
}

impl Default for TiemposVigilancia {
    fn default() -> Self {
        Self {
            espera_maxima: Duration::from_secs(120),
            intervalo: Duration::from_secs(2),
            gracia: Duration::from_secs(2),
        }
    }
}

impl TiemposVigilancia {
    /// Cuántas esperas de `intervalo` entran en `espera_maxima` (120/2 = 60,
    /// o sea 61 búsquedas: en 0 s, 2 s, …, 120 s). Al menos 1.
    pub fn esperas(&self) -> u32 {
        let intervalo = self.intervalo.as_millis().max(1);
        u32::try_from(self.espera_maxima.as_millis() / intervalo)
            .unwrap_or(u32::MAX)
            .max(1)
    }
}

/// Los puertos que usa `jugar`.
pub struct PuertosJuego {
    pub pantalla: Arc<dyn Pantalla + Send + Sync>,
    pub repo: Arc<dyn RepoSesion + Send + Sync>,
    pub juegos: Arc<dyn RepoJuegos + Send + Sync>,
    pub lanzador: Arc<dyn Lanzador + Send + Sync>,
    pub vigilante: Arc<dyn Vigilante + Send + Sync>,
    pub notificador: Arc<dyn Notificador + Send + Sync>,
    pub steam: Arc<dyn Steam + Send + Sync>,
    /// Para que la ventana se vaya sola a la bandeja al detectar el juego.
    pub control_ventana: Arc<dyn ControlVentana + Send + Sync>,
}

pub struct IniciarJuego {
    pantalla: Arc<dyn Pantalla + Send + Sync>,
    repo: Arc<dyn RepoSesion + Send + Sync>,
    juegos: Arc<dyn RepoJuegos + Send + Sync>,
    lanzador: Arc<dyn Lanzador + Send + Sync>,
    vigilante: Arc<dyn Vigilante + Send + Sync>,
    notificador: Arc<dyn Notificador + Send + Sync>,
    steam: Arc<dyn Steam + Send + Sync>,
    control_ventana: Arc<dyn ControlVentana + Send + Sync>,
    aplicar: AplicarModo,
    terminar: Arc<TerminarSesion>,
    restaurar: Restaurar,
    control: Arc<ControlSesion>,
    tiempos: TiemposVigilancia,
}

impl IniciarJuego {
    pub fn new(
        puertos: PuertosJuego,
        control: Arc<ControlSesion>,
        tiempos: TiemposVigilancia,
    ) -> Self {
        let PuertosJuego {
            pantalla,
            repo,
            juegos,
            lanzador,
            vigilante,
            notificador,
            steam,
            control_ventana,
        } = puertos;
        Self {
            aplicar: AplicarModo::new(pantalla.clone(), repo.clone()),
            terminar: Arc::new(TerminarSesion::new(pantalla.clone(), repo.clone())),
            restaurar: Restaurar::new(
                pantalla.clone(),
                repo.clone(),
                notificador.clone(),
                control.clone(),
                control_ventana.clone(),
            ),
            pantalla,
            repo,
            juegos,
            lanzador,
            vigilante,
            notificador,
            steam,
            control_ventana,
            control,
            tiempos,
        }
    }

    /// `jugar(id)`. Devuelve la sesión y el hilo de vigilancia (el comando lo
    /// suelta; los tests lo esperan con `join`).
    ///
    /// Errores: `SESION_ACTIVA`, `JUEGO_NO_EXISTE`, `EXE_NO_EXISTE`,
    /// `MONITOR_NO_EXISTE`, `MODO_NO_SOPORTADO`, `FALLO_APLICAR_MODO`,
    /// `FALLO_ABRIR_JUEGO`, `DATOS_INVALIDOS`, `FALLO_GUARDAR`.
    pub fn ejecutar(&self, id: &str) -> Result<(Sesion, JoinHandle<()>), ErrorApp> {
        self.control.con_turno(|turno| {
            // 1-2. Validar sin guardar nada.
            if let Some(sesion) = self.repo.leer()?
                && sesion.activa
            {
                return Err(ErrorApp::sesion_activa());
            }
            let juego = self
                .juegos
                .buscar(id)?
                .ok_or_else(ErrorApp::juego_no_existe)?;
            if !self.lanzador.existe(&juego.ruta_exe) {
                registrar!("[iniciar_juego] no existe el exe de «{}»", juego.id);
                return Err(ErrorApp::exe_no_existe());
            }
            let monitor_id = juego
                .perfil
                .resolver_monitor(&self.pantalla.monitores())
                .ok_or_else(|| {
                    registrar!(
                        "[iniciar_juego] el monitor {} del perfil no existe",
                        juego.perfil.monitor_id
                    );
                    ErrorApp::monitor_no_existe()
                })?;

            // Qué vigilar (por nombre o por carpeta). Va después de los errores
            // de siempre y antes de guardar nada: un `FALLO_STEAM` aquí no deja
            // sesión ni toca la pantalla.
            let plan = self.plan_de(&juego)?;

            // 3. Guardar y aplicar (si aplicar falla, AplicarModo borra).
            let modo = juego.perfil.modo();
            let sesion = self
                .aplicar
                .ejecutar_para(&monitor_id, modo, Some(juego.id.clone()))?;

            // Foto previa (justo antes de lanzar) para no contar como el juego
            // los procesos de nombre genérico que ya estaban abiertos.
            let objetivo = self.objetivo_con_foto_previa(plan);

            // 4. Lanzar.
            if let Err(error) = self.lanzador.lanzar(&juego.ruta_exe, &juego.argumentos) {
                registrar!("[iniciar_juego] no se pudo abrir «{}»: {error}", juego.id);
                if let Err(error) = self.terminar.terminar() {
                    registrar!("[iniciar_juego] tampoco se pudo restaurar: {error}");
                }
                return Err(ErrorApp::fallo_abrir_juego());
            }

            // 5. Avisar y vigilar en otro hilo.
            let ficha = turno.nueva_vigilancia();
            self.notificador
                .emitir(Evento::SesionIniciada(SesionIniciada {
                    juego_id: juego.id.clone(),
                    monitor_id,
                    modo_aplicado: modo,
                }));
            // Empieza una partida: apaga una espera de ocultar que hubiera
            // quedado armada de la partida anterior (ver `MaquinaVentana`).
            self.control_ventana.sesion_iniciada();
            let vigilancia = Vigilancia {
                juego_id: juego.id.clone(),
                objetivo,
                ficha,
                repo: self.repo.clone(),
                vigilante: self.vigilante.clone(),
                notificador: self.notificador.clone(),
                control_ventana: self.control_ventana.clone(),
                terminar: self.terminar.clone(),
                control: self.control.clone(),
                tiempos: self.tiempos,
            };
            Ok((sesion, thread::spawn(move || vigilancia.correr())))
        })
    }

    /// `detener()`: siempre devuelve la sesión inactiva. Si restaurar falla
    /// (`FALLO_RESTAURAR`), la vigilancia sigue para que pueda terminar sola.
    pub fn detener(&self) -> Result<Sesion, ErrorApp> {
        // `Restaurar` ya avisa `sesion_terminada` al control de la ventana
        // (apaga una espera de ocultar que quedara armada), así que aquí no se
        // repite.
        self.restaurar.ejecutar(Origen::Detener)
    }

    /// Decide qué vigilar: por el nombre del exe (lo de siempre) o, si el
    /// juego se lanza con Steam, por el conjunto de `.exe` de su carpeta.
    /// Puede devolver `FALLO_STEAM` (antes de guardar nada).
    fn plan_de(&self, juego: &Juego) -> Result<Plan, ErrorApp> {
        match appid_de_lanzamiento(&juego.ruta_exe, &juego.proceso_vigilar, &juego.argumentos) {
            Some(appid) => {
                let carpeta = carpeta_de_exe(&juego.ruta_exe);
                let exes = self.steam.exes_de_juego(&carpeta, &appid)?;
                registrar!(
                    "[iniciar_juego] «{}» se vigila por carpeta: {} exe(s)",
                    juego.id,
                    exes.len()
                );
                Ok(Plan::Conjunto(exes))
            }
            None => Ok(Plan::Nombre(juego.proceso_a_vigilar())),
        }
    }

    /// Convierte el plan en el objetivo de la vigilancia. En el modo carpeta
    /// toma la foto previa; si falla, los nombres genéricos se ignoran (no se
    /// bloquea el juego por eso).
    fn objetivo_con_foto_previa(&self, plan: Plan) -> Objetivo {
        match plan {
            Plan::Nombre(proceso) => Objetivo::Nombre(proceso),
            Plan::Conjunto(exes) => {
                let genericos_previos = self.vigilante.foto().map(|f| genericos_en(&f, &exes));
                if genericos_previos.is_none() {
                    registrar!(
                        "[iniciar_juego] la foto previa al lanzar falló; los procesos de nombre \
                         genérico no se usarán para detectar (solo los nombres propios)"
                    );
                }
                Objetivo::Conjunto(ConjuntoJuego {
                    exes,
                    genericos_previos,
                })
            }
        }
    }
}

/// Qué vigilar, ya decidido en el turno pero antes de guardar.
enum Plan {
    /// Por el nombre del exe (lo de siempre).
    Nombre(String),
    /// Por el conjunto de `.exe` de la carpeta del juego.
    Conjunto(Vec<String>),
}

/// Carpeta que contiene a `ruta_exe` (cadena vacía si no tiene).
fn carpeta_de_exe(ruta_exe: &str) -> String {
    Path::new(ruta_exe)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// De entre los procesos vivos del conjunto, el pid a seguir: si el `actual`
/// sigue ahí, ese; si no, el primero que quede. `None` si no queda ninguno.
fn elegir_pid(vivos: &[(u32, String)], actual: u32) -> Option<u32> {
    if vivos.iter().any(|(pid, _)| *pid == actual) {
        Some(actual)
    } else {
        vivos.first().map(|(pid, _)| *pid)
    }
}

/// Qué proceso(s) vigilar.
#[derive(Clone)]
enum Objetivo {
    /// Por el nombre del exe (lo de siempre).
    Nombre(String),
    /// Por el conjunto de `.exe` de la carpeta del juego.
    Conjunto(ConjuntoJuego),
}

/// Lo que se lleva el hilo.
struct Vigilancia {
    juego_id: String,
    objetivo: Objetivo,
    ficha: Ficha,
    repo: Arc<dyn RepoSesion + Send + Sync>,
    vigilante: Arc<dyn Vigilante + Send + Sync>,
    notificador: Arc<dyn Notificador + Send + Sync>,
    control_ventana: Arc<dyn ControlVentana + Send + Sync>,
    terminar: Arc<TerminarSesion>,
    control: Arc<ControlSesion>,
    tiempos: TiemposVigilancia,
}

impl Vigilancia {
    fn correr(self) {
        match self.objetivo.clone() {
            Objetivo::Nombre(proceso) => self.correr_nombre(proceso),
            Objetivo::Conjunto(conjunto) => self.correr_conjunto(conjunto),
        }
    }

    /// Vigilancia por nombre (comportamiento de siempre).
    fn correr_nombre(self, proceso: String) {
        // 6. Esperar a que aparezca.
        let Some(mut pid) = self.esperar_que_aparezca(&proceso) else {
            if !self.ficha_cortada() {
                registrar!(
                    "[vigilancia] «{proceso}» no apareció en {:?}; {}",
                    self.tiempos.espera_maxima,
                    self.vigilante.diagnostico(&proceso)
                );
                self.finalizar(Motivo::Error, None);
            }
            return;
        };
        let vigente = self.si_vigente(|| {
            self.anotar_pid(pid);
            self.notificador
                .emitir(Evento::JuegoDetectado(JuegoDetectado {
                    juego_id: self.juego_id.clone(),
                    pid,
                }));
            // La ventana se va sola a la bandeja (una vez por partida).
            self.control_ventana.al_detectar_juego();
        });
        if !vigente {
            return;
        }

        // 7. Esperar a que muera (con la búsqueda por relanzamiento). Un fallo
        // al leer la lista nunca cuenta como muerte ni como "no apareció": se
        // asume que el juego sigue, igual que la vigilancia por carpeta. Solo
        // una lectura buena sin el proceso (tras la gracia) cierra.
        let mut fallo_avisado = false;
        loop {
            if self.ficha.esperar(self.tiempos.intervalo) {
                return;
            }
            match self.vigilante.sigue_vivo(pid, &proceso) {
                // La lista falló: se asume que el juego sigue.
                None => {
                    self.avisar_fallo_lista_una_vez(&mut fallo_avisado, &proceso);
                    continue;
                }
                Some(true) => {
                    fallo_avisado = false;
                    continue;
                }
                Some(false) => fallo_avisado = false,
            }
            registrar!("[vigilancia] el pid {pid} de «{proceso}» murió; se busca por nombre");
            match self.vigilante.buscar(&proceso) {
                None => {
                    self.avisar_fallo_lista_una_vez(&mut fallo_avisado, &proceso);
                    continue;
                }
                Some(Some(otro)) => {
                    registrar!("[vigilancia] «{proceso}» se relanzó: {pid} → {otro}");
                    pid = otro;
                    self.si_vigente(|| self.anotar_pid(pid));
                    continue;
                }
                Some(None) => {}
            }
            if self.ficha.esperar(self.tiempos.gracia) {
                return;
            }
            registrar!("[vigilancia] el pid {pid} murió; segundo intento por nombre («{proceso}»)");
            match self.vigilante.buscar(&proceso) {
                None => {
                    self.avisar_fallo_lista_una_vez(&mut fallo_avisado, &proceso);
                    continue;
                }
                Some(Some(otro)) => {
                    registrar!("[vigilancia] «{proceso}» se relanzó tarde: {pid} → {otro}");
                    pid = otro;
                    self.si_vigente(|| self.anotar_pid(pid));
                    continue;
                }
                // Lectura buena y no está: ahora sí, cerrado.
                Some(None) => break,
            }
        }
        registrar!("[vigilancia] «{proceso}» se cerró");
        self.finalizar(
            Motivo::JuegoCerrado,
            Some(Evento::JuegoCerrado(JuegoCerrado {
                juego_id: self.juego_id.clone(),
            })),
        );
    }

    /// Vigilancia por carpeta: el juego sigue abierto mientras quede algún
    /// proceso del conjunto. Una foto que falla se toma como "sigue abierto".
    fn correr_conjunto(self, conjunto: ConjuntoJuego) {
        // 6. Esperar a que aparezca alguno del conjunto.
        let Some(mut pid) = self.esperar_conjunto(&conjunto) else {
            if !self.ficha_cortada() {
                registrar!(
                    "[vigilancia] ningún proceso del juego apareció en {:?}",
                    self.tiempos.espera_maxima
                );
                self.finalizar(Motivo::Error, None);
            }
            return;
        };
        let vigente = self.si_vigente(|| {
            self.anotar_pid(pid);
            self.notificador
                .emitir(Evento::JuegoDetectado(JuegoDetectado {
                    juego_id: self.juego_id.clone(),
                    pid,
                }));
            // La ventana se va sola a la bandeja (una vez por partida).
            self.control_ventana.al_detectar_juego();
        });
        if !vigente {
            return;
        }

        // 7. Seguir mientras quede alguno (con una segunda oportunidad tras la
        // gracia, como los relanzamientos del modo por nombre). Una foto que
        // falla se asume como "sigue abierto", no se restaura.
        let que = conjunto.exes.join(", ");
        let mut fallo_avisado = false;
        loop {
            if self.ficha.esperar(self.tiempos.intervalo) {
                return;
            }
            match self.vivos_del_conjunto(&conjunto) {
                None => {
                    self.avisar_fallo_lista_una_vez(&mut fallo_avisado, &que);
                    continue;
                }
                Some(vivos) => {
                    fallo_avisado = false;
                    if let Some(actualizado) = self.seguir_pid(&vivos, pid) {
                        pid = actualizado;
                        continue;
                    }
                }
            }
            // Ninguno vivo: segunda oportunidad tras la gracia.
            registrar!("[vigilancia] no queda ningún proceso del juego; segundo intento");
            if self.ficha.esperar(self.tiempos.gracia) {
                return;
            }
            match self.vivos_del_conjunto(&conjunto) {
                None => {
                    self.avisar_fallo_lista_una_vez(&mut fallo_avisado, &que);
                    continue;
                }
                Some(vivos) => {
                    fallo_avisado = false;
                    if let Some(actualizado) = self.seguir_pid(&vivos, pid) {
                        pid = actualizado;
                        continue;
                    }
                }
            }
            break;
        }
        registrar!("[vigilancia] el juego se cerró (ninguno del conjunto sigue)");
        self.finalizar(
            Motivo::JuegoCerrado,
            Some(Evento::JuegoCerrado(JuegoCerrado {
                juego_id: self.juego_id.clone(),
            })),
        );
    }

    /// Procesos del conjunto vivos ahora, o `None` si la foto falló (que se
    /// toma como "sigue abierto"; quien llama avisa una vez por racha).
    fn vivos_del_conjunto(&self, conjunto: &ConjuntoJuego) -> Option<Vec<(u32, String)>> {
        self.vigilante
            .foto()
            .map(|foto| procesos_del_juego(&foto, conjunto))
    }

    /// Si queda algún proceso del conjunto, el pid a seguir (anotando el nuevo
    /// si cambió, sin evento). `None` si no queda ninguno.
    fn seguir_pid(&self, vivos: &[(u32, String)], pid: u32) -> Option<u32> {
        let nuevo = elegir_pid(vivos, pid)?;
        if nuevo != pid {
            registrar!("[vigilancia] el pid del juego cambió: {pid} → {nuevo}");
            self.si_vigente(|| self.anotar_pid(nuevo));
        }
        Some(nuevo)
    }

    /// `Some(pid)` si aparece; `None` si se acabó el tiempo o la cortaron.
    /// Cada [`AVISAR_CADA`] intentos deja una línea en stderr (con el
    /// tiempo real que pasó), para diagnosticar `PROCESO_NO_DETECTADO`.
    fn esperar_que_aparezca(&self, proceso: &str) -> Option<u32> {
        let esperas = self.tiempos.esperas();
        let total = esperas + 1;
        let inicio = Instant::now();
        for numero in 0..=esperas {
            let intento = numero + 1;
            if numero % AVISAR_CADA == 0 {
                registrar!(
                    "[vigilancia] buscando «{proceso}» (intento {intento}/{total}, {:.1} s)",
                    inicio.elapsed().as_secs_f32()
                );
            }
            // Un fallo de la lista (`None`) se trata igual que "no está"
            // (`Some(None)`): se sigue esperando; el tope no cambia.
            if let Some(Some(pid)) = self.vigilante.buscar(proceso) {
                registrar!(
                    "[vigilancia] «{proceso}» encontrado: pid {pid} (intento {intento}/{total}, {:.1} s)",
                    inicio.elapsed().as_secs_f32()
                );
                return Some(pid);
            }
            if numero == esperas || self.ficha.esperar(self.tiempos.intervalo) {
                return None;
            }
        }
        None
    }

    /// Como [`Self::esperar_que_aparezca`] pero por carpeta: el primer pid del
    /// conjunto que aparezca.
    fn esperar_conjunto(&self, conjunto: &ConjuntoJuego) -> Option<u32> {
        let esperas = self.tiempos.esperas();
        let total = esperas + 1;
        let inicio = Instant::now();
        for numero in 0..=esperas {
            let intento = numero + 1;
            if numero % AVISAR_CADA == 0 {
                registrar!(
                    "[vigilancia] buscando el juego (intento {intento}/{total}, {:.1} s)",
                    inicio.elapsed().as_secs_f32()
                );
            }
            if let Some(foto) = self.vigilante.foto()
                && let Some((pid, nombre)) = procesos_del_juego(&foto, conjunto).first()
            {
                registrar!(
                    "[vigilancia] juego encontrado: «{nombre}» pid {pid} (intento {intento}/{total}, {:.1} s)",
                    inicio.elapsed().as_secs_f32()
                );
                return Some(*pid);
            }
            if numero == esperas || self.ficha.esperar(self.tiempos.intervalo) {
                return None;
            }
        }
        None
    }

    /// Escribe `pid` en la sesión de este juego (escritura atómica del
    /// repo). Va con el turno tomado. Si no se puede, solo queda en el
    /// registro: la vigilancia y el juego siguen.
    fn anotar_pid(&self, pid: u32) {
        match self.repo.leer() {
            Ok(Some(mut sesion))
                if sesion.activa && sesion.juego_id.as_deref() == Some(self.juego_id.as_str()) =>
            {
                sesion.pid = Some(pid);
                if let Err(error) = self.repo.guardar(&sesion) {
                    registrar!("[vigilancia] no se pudo anotar el pid {pid}: {error}");
                }
            }
            Ok(_) => registrar!(
                "[vigilancia] no hay sesión de «{}» para anotar el pid {pid}",
                self.juego_id
            ),
            Err(error) => registrar!("[vigilancia] no se pudo anotar el pid {pid}: {error}"),
        }
    }

    fn ficha_cortada(&self) -> bool {
        !self
            .control
            .con_turno(|turno| turno.es_vigente(&self.ficha))
    }

    /// Avisa una sola vez por racha que no se pudo leer la lista y que se asume
    /// que el juego sigue. Quien llama rearma `avisado` (lo pone en `false`) con
    /// la primera lectura buena, para que una nueva racha vuelva a avisar.
    fn avisar_fallo_lista_una_vez(&self, avisado: &mut bool, que: &str) {
        if !*avisado {
            registrar!(
                "[vigilancia] no se pudo leer la lista de procesos ({que}); se asume que el juego sigue"
            );
            *avisado = true;
        }
    }

    /// Ejecuta `accion` con el turno tomado si la ficha sigue vigente.
    fn si_vigente(&self, accion: impl FnOnce()) -> bool {
        self.control.con_turno(|turno| {
            let vigente = turno.es_vigente(&self.ficha);
            if vigente {
                accion();
            }
            vigente
        })
    }

    /// Final de la vigilancia: `antes` (p. ej. `juego-cerrado`), restaurar y
    /// avisar. Con `Motivo::Error` es el caso `PROCESO_NO_DETECTADO`.
    fn finalizar(&self, motivo: Motivo, antes: Option<Evento>) {
        self.si_vigente(|| {
            // La partida termina: apaga una espera de ocultar que quedara
            // armada (solo si esta vigilancia sigue vigente, para no pisar una
            // partida nueva).
            self.control_ventana.sesion_terminada();
            if let Some(evento) = antes {
                self.notificador.emitir(evento);
            }
            let resultado = self.terminar.terminar();
            if motivo == Motivo::Error {
                self.notificador
                    .emitir(Evento::Error(ErrorApp::proceso_no_detectado()));
            }
            match resultado {
                Ok(Some(fin)) => {
                    let motivo = if fin.por_danado {
                        Motivo::SesionDanada
                    } else {
                        motivo
                    };
                    self.notificador
                        .emitir(Evento::modo_restaurado(motivo, fin.modo));
                }
                Ok(None) => {}
                Err(error) => {
                    registrar!("[vigilancia] no se pudo restaurar: {error}");
                    self.notificador.emitir(Evento::Error(error));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptadores::simulado::{
        ControlVentanaSimulado, LanzadorSimulado, Llamadas, NotificadorMemoria, PantallaSimulada,
        RUTA_STEAM_SIMULADO, RepoJuegosMemoria, RepoSesionMemoria, SteamSimulado, Vida,
        VigilanteSimulado,
    };
    use crate::dominio::{Juego, Modo, ModoRestaurado};
    use crate::registro::pruebas;

    const ORIGINAL: Modo = Modo::new(1920, 1080, 60);
    const PERFIL: Modo = Modo::new(1440, 1080, 60);
    const DEMO: &str = RepoJuegosMemoria::ID_DEMO;
    const PROCESO: &str = VigilanteSimulado::PROCESO_DEMO;
    const TOPE: Duration = Duration::from_secs(5);
    const SIN_LLAMADAS: Llamadas = Llamadas {
        aplicar: 0,
        restaurar: 0,
        registro: 0,
    };

    struct Entorno {
        pantalla: Arc<PantallaSimulada>,
        repo: Arc<RepoSesionMemoria>,
        lanzador: Arc<LanzadorSimulado>,
        vigilante: Arc<VigilanteSimulado>,
        notificador: Arc<NotificadorMemoria>,
        ventana: Arc<ControlVentanaSimulado>,
        caso: IniciarJuego,
    }

    /// Un juego que se lanza con Steam (steam.exe + `-applaunch`), para la
    /// vigilancia por carpeta.
    fn juego_steam() -> Juego {
        let mut juego = RepoJuegosMemoria::juego(DEMO, "Juego Steam", r"E:\Steam\steam.exe");
        juego.argumentos = "-applaunch 400".into();
        juego.proceso_vigilar = String::new();
        juego
    }

    /// Intervalo de 1 ms: 60 esperas = 60 ms para "no apareció".
    fn rapido() -> TiemposVigilancia {
        TiemposVigilancia {
            espera_maxima: Duration::from_millis(60),
            intervalo: Duration::from_millis(1),
            gracia: Duration::from_millis(1),
        }
    }

    /// Espera larga: el hilo sigue esperando mientras el test hace `detener`.
    fn lento() -> TiemposVigilancia {
        TiemposVigilancia {
            espera_maxima: Duration::from_secs(30),
            ..rapido()
        }
    }

    fn entorno_con(juegos: Vec<Juego>, tiempos: TiemposVigilancia) -> Entorno {
        armar(
            juegos,
            Arc::new(SteamSimulado::con_juegos()),
            &[RepoJuegosMemoria::RUTA_DEMO],
            tiempos,
        )
    }

    /// Entorno para la vigilancia por carpeta: el juego Steam, el lanzador que
    /// acepta su steam.exe y el `SteamSimulado` dado.
    fn entorno_steam(steam: Arc<SteamSimulado>, tiempos: TiemposVigilancia) -> Entorno {
        armar(
            vec![juego_steam()],
            steam,
            &[r"E:\Steam\steam.exe"],
            tiempos,
        )
    }

    fn armar(
        juegos: Vec<Juego>,
        steam: Arc<SteamSimulado>,
        exes_lanzables: &[&str],
        tiempos: TiemposVigilancia,
    ) -> Entorno {
        let pantalla = Arc::new(PantallaSimulada::new());
        let repo = Arc::new(RepoSesionMemoria::default());
        let lanzador = Arc::new(LanzadorSimulado::new(exes_lanzables));
        let vigilante = Arc::new(VigilanteSimulado::new());
        let notificador = Arc::new(NotificadorMemoria::default());
        let ventana = Arc::new(ControlVentanaSimulado::new());
        let caso = IniciarJuego::new(
            PuertosJuego {
                pantalla: pantalla.clone(),
                repo: repo.clone(),
                juegos: Arc::new(RepoJuegosMemoria::new(juegos)),
                lanzador: lanzador.clone(),
                vigilante: vigilante.clone(),
                notificador: notificador.clone(),
                steam,
                control_ventana: ventana.clone(),
            },
            Arc::new(ControlSesion::new()),
            tiempos,
        );
        Entorno {
            pantalla,
            repo,
            lanzador,
            vigilante,
            notificador,
            ventana,
            caso,
        }
    }

    fn entorno(tiempos: TiemposVigilancia) -> Entorno {
        let juegos = vec![
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO),
            RepoJuegosMemoria::juego(
                RepoJuegosMemoria::ID_SIN_EXE,
                "Juego sin exe",
                RepoJuegosMemoria::RUTA_SIN_EXE,
            ),
        ];
        entorno_con(juegos, tiempos)
    }

    fn jugar_y_esperar(e: &Entorno) -> Sesion {
        let (sesion, hilo) = e.caso.ejecutar(DEMO).unwrap();
        hilo.join().unwrap();
        sesion
    }

    fn restaurado(motivo: Motivo) -> Evento {
        Evento::ModoRestaurado(ModoRestaurado {
            motivo,
            modo: ORIGINAL,
        })
    }

    fn detectado(pid: u32) -> Evento {
        Evento::JuegoDetectado(JuegoDetectado {
            juego_id: DEMO.into(),
            pid,
        })
    }

    fn iniciada() -> Evento {
        Evento::SesionIniciada(SesionIniciada {
            juego_id: DEMO.into(),
            monitor_id: PantallaSimulada::ID_PRINCIPAL.into(),
            modo_aplicado: PERFIL,
        })
    }

    fn cerrado() -> Evento {
        Evento::JuegoCerrado(JuegoCerrado {
            juego_id: DEMO.into(),
        })
    }

    /// No se guardó sesión, no se tocó la pantalla, no se lanzó ni se emitió.
    fn sin_efectos(e: &Entorno) {
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
        assert!(e.lanzador.lanzados().is_empty());
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn tiempos_por_defecto_del_contrato() {
        let t = TiemposVigilancia::default();
        assert_eq!(t.espera_maxima, Duration::from_secs(120));
        assert_eq!(t.intervalo, Duration::from_secs(2));
        assert_eq!(t.gracia, Duration::from_secs(2));
        assert_eq!(t.esperas(), 60);
    }

    #[test]
    fn jugar_feliz_en_orden_y_sin_sesion_al_final() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 3, Some(6))]);

        let sesion = jugar_y_esperar(&e);

        assert!(sesion.activa);
        assert_eq!(sesion.juego_id.as_deref(), Some(DEMO));
        assert_eq!(sesion.modo_aplicado, Some(PERFIL));
        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.pantalla
                .modo_actual(PantallaSimulada::ID_PRINCIPAL)
                .unwrap(),
            ORIGINAL
        );
        assert_eq!(
            e.lanzador.lanzados(),
            vec![(RepoJuegosMemoria::RUTA_DEMO.into(), String::new())]
        );
    }

    #[test]
    fn al_detectar_el_juego_la_ventana_se_oculta_una_vez() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 3, Some(6))]);
        jugar_y_esperar(&e);
        assert_eq!(
            e.ventana.detectar_llamado(),
            1,
            "la ventana se va sola una sola vez por partida"
        );
    }

    #[test]
    fn si_el_juego_no_se_detecta_la_ventana_no_se_oculta() {
        let e = entorno(rapido());
        jugar_y_esperar(&e);
        assert_eq!(e.ventana.detectar_llamado(), 0);
    }

    #[test]
    fn el_relanzamiento_no_vuelve_a_ocultar_la_ventana() {
        let e = entorno(lento());
        e.vigilante.programar(
            PROCESO,
            vec![Vida::new(100, 1, Some(3)), Vida::new(200, 3, None)],
        );
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(esperar_pid(&e, 200), "se relanzó con otro pid");

        e.caso.detener().unwrap();
        hilo.join().unwrap();

        assert_eq!(
            e.ventana.detectar_llamado(),
            1,
            "cambiar de pid no vuelve a ocultar la ventana"
        );
    }

    #[test]
    fn al_jugar_se_avisa_al_control_y_al_terminar_tambien() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 3, Some(6))]);
        jugar_y_esperar(&e);
        assert_eq!(e.ventana.sesion_iniciada_llamado(), 1, "empezó una partida");
        assert_eq!(e.ventana.detectar_llamado(), 1);
        assert_eq!(
            e.ventana.sesion_terminada_llamado(),
            1,
            "al cerrarse el juego se avisa el fin de la sesión"
        );
    }

    #[test]
    fn detener_avisa_al_control_que_termino_la_sesion() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        e.caso.detener().unwrap();
        hilo.join().unwrap();

        assert_eq!(e.ventana.sesion_iniciada_llamado(), 1);
        assert_eq!(
            e.ventana.sesion_terminada_llamado(),
            1,
            "detener avisa el fin de la sesión una vez"
        );
    }

    #[test]
    fn la_sesion_guardada_lleva_el_juego() {
        let e = entorno(lento());
        e.vigilante.programar(PROCESO, vec![Vida::new(1, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        let guardada = e.repo.leer().unwrap().unwrap();
        assert_eq!(guardada.juego_id.as_deref(), Some(DEMO));
        assert_eq!(guardada.modo_original, Some(ORIGINAL));

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn sesion_activa_no_toca_nada() {
        let e = entorno(rapido());
        let previa = Sesion::nueva(
            PantallaSimulada::ID_PRINCIPAL,
            ORIGINAL,
            Modo::new(1280, 720, 60),
            "2026-11-28T14:05:00Z".into(),
        );
        e.repo.guardar(&previa).unwrap();

        let error = e.caso.ejecutar(DEMO).unwrap_err();

        assert!(error.es(ErrorApp::SESION_ACTIVA));
        assert_eq!(e.repo.leer().unwrap(), Some(previa));
        assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
        assert!(e.lanzador.lanzados().is_empty());
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn sesion_danada_o_activa_incompleta_da_datos_invalidos_no_sesion_activa() {
        for forma in 0..2 {
            let e = entorno(rapido());
            if forma == 0 {
                e.repo.forzar_danado(true);
            } else {
                let mut incompleta = Sesion::nueva(
                    PantallaSimulada::ID_PRINCIPAL,
                    ORIGINAL,
                    PERFIL,
                    "2026-11-28T14:05:00Z".into(),
                );
                incompleta.monitor_id = None;
                e.repo.guardar(&incompleta).unwrap();
            }

            let error = e.caso.ejecutar(DEMO).unwrap_err();

            assert!(
                error.es(ErrorApp::DATOS_INVALIDOS),
                "forma {forma}: {error}"
            );
            assert_eq!(e.pantalla.llamadas(), SIN_LLAMADAS);
            assert!(e.lanzador.lanzados().is_empty());
            assert!(e.notificador.eventos().is_empty());
        }
    }

    // ---------- pid ----------

    /// Espera hasta que la sesión guardada tenga ese `pid`.
    fn esperar_pid(e: &Entorno, pid: u32) -> bool {
        let limite = Instant::now() + TOPE;
        while Instant::now() < limite {
            if e.repo.leer().ok().flatten().and_then(|s| s.pid) == Some(pid) {
                return true;
            }
            thread::sleep(Duration::from_millis(1));
        }
        false
    }

    #[test]
    fn el_pid_es_null_al_lanzar_y_se_anota_al_detectar() {
        let e = entorno(lento());
        e.vigilante.pausar();
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (sesion, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert_eq!(sesion.pid, None);
        assert_eq!(e.repo.leer().unwrap().unwrap().pid, None);

        e.vigilante.reanudar();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2));
        let guardada = e.repo.leer().unwrap().unwrap();
        assert_eq!(guardada.pid, Some(100));
        assert_eq!(guardada.juego_id.as_deref(), Some(DEMO));
        assert_eq!(guardada.modo_aplicado, Some(PERFIL));

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn el_pid_se_actualiza_al_relanzar() {
        let e = entorno(lento());
        // 1: buscar 100 · 2: vivo · 3: muerto · 4: buscar 200 · luego vivo siempre.
        e.vigilante.programar(
            PROCESO,
            vec![Vida::new(100, 1, Some(3)), Vida::new(200, 3, None)],
        );
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert!(esperar_pid(&e, 200), "se anotó el pid nuevo");
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "sin evento nuevo al relanzar"
        );

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn si_no_se_puede_anotar_el_pid_la_vigilancia_sigue() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, Some(4))]);
        e.vigilante.pausar();
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        e.repo.forzar_fallo_guardar(true);
        e.vigilante.reanudar();
        hilo.join().unwrap();

        let nombres = e.notificador.nombres();
        assert_eq!(
            nombres[..3],
            ["sesion-iniciada", "juego-detectado", "juego-cerrado"]
        );
    }

    #[test]
    fn si_la_sesion_se_dana_durante_el_juego_al_cerrarse_emite_sesion_danada() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, Some(6))]);
        e.vigilante.pausar();
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.vigilante.esperar_bloqueados(1, TOPE));
        e.repo.forzar_danado(true);
        e.vigilante.reanudar();
        hilo.join().unwrap();

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::SesionDanada)
            ]
        );
        assert_eq!(e.repo.apartados(), 1);
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn juego_no_existe_no_toca_nada() {
        let e = entorno(rapido());
        let error = e.caso.ejecutar("no-esta").unwrap_err();
        assert!(error.es(ErrorApp::JUEGO_NO_EXISTE));
        sin_efectos(&e);
    }

    #[test]
    fn exe_no_existe_no_toca_nada() {
        let e = entorno(rapido());
        let error = e.caso.ejecutar(RepoJuegosMemoria::ID_SIN_EXE).unwrap_err();
        assert!(error.es(ErrorApp::EXE_NO_EXISTE));
        sin_efectos(&e);
    }

    #[test]
    fn games_json_danado_da_datos_invalidos() {
        let pantalla = Arc::new(PantallaSimulada::new());
        let juegos = Arc::new(RepoJuegosMemoria::con_ejemplos());
        juegos.forzar_danado(true);
        let caso = IniciarJuego::new(
            PuertosJuego {
                pantalla: pantalla.clone(),
                repo: Arc::new(RepoSesionMemoria::default()),
                juegos,
                lanzador: Arc::new(LanzadorSimulado::new(&[])),
                vigilante: Arc::new(VigilanteSimulado::new()),
                notificador: Arc::new(NotificadorMemoria::default()),
                steam: Arc::new(SteamSimulado::con_juegos()),
                control_ventana: Arc::new(ControlVentanaSimulado::new()),
            },
            Arc::new(ControlSesion::new()),
            rapido(),
        );
        assert!(
            caso.ejecutar(DEMO)
                .unwrap_err()
                .es(ErrorApp::DATOS_INVALIDOS)
        );
        assert_eq!(pantalla.llamadas(), SIN_LLAMADAS);
    }

    #[test]
    fn fallo_al_aplicar_no_deja_sesion() {
        let e = entorno(rapido());
        e.pantalla
            .forzar_fallo_aplicar(Some(ErrorApp::fallo_aplicar_modo()));

        let error = e.caso.ejecutar(DEMO).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_APLICAR_MODO));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert!(e.lanzador.lanzados().is_empty());
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn fallo_al_lanzar_restaura_y_da_fallo_abrir_juego() {
        let e = entorno(rapido());
        e.lanzador.forzar_fallo(true);

        let error = e.caso.ejecutar(DEMO).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_ABRIR_JUEGO));
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.pantalla
                .modo_actual(PantallaSimulada::ID_PRINCIPAL)
                .unwrap(),
            ORIGINAL
        );
        assert_eq!(e.pantalla.llamadas().restaurar, 1);
        assert!(e.notificador.eventos().is_empty());
    }

    #[test]
    fn el_proceso_nunca_aparece() {
        let e = entorno(rapido());

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                Evento::Error(ErrorApp::proceso_no_detectado()),
                restaurado(Motivo::Error)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(
            e.vigilante.llamadas().0,
            61,
            "60 esperas de 1 ms = 61 búsquedas"
        );
    }

    #[test]
    fn el_proceso_nunca_aparece_y_restaurar_falla() {
        let e = entorno(rapido());
        e.pantalla.forzar_fallo_restaurar(true);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                Evento::Error(ErrorApp::proceso_no_detectado()),
                Evento::Error(ErrorApp::fallo_restaurar())
            ]
        );
        assert!(e.repo.leer().unwrap().unwrap().activa, "la sesión sigue");
    }

    #[test]
    fn detener_mientras_espera_el_proceso() {
        let e = entorno(lento());
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert_eq!(e.caso.detener().unwrap(), Sesion::inactiva());
        hilo.join().unwrap(); // vuelve enseguida, sin esperar los 30 s

        assert_eq!(
            e.notificador.eventos(),
            vec![iniciada(), restaurado(Motivo::Detener)]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn detener_mientras_el_juego_corre() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2));

        e.caso.detener().unwrap();
        hilo.join().unwrap();

        assert_eq!(
            e.notificador.eventos(),
            vec![iniciada(), detectado(100), restaurado(Motivo::Detener)],
            "después de detener la vigilancia no restaura ni emite"
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        assert_eq!(e.lanzador.lanzados().len(), 1, "no se relanzó nada");
    }

    #[test]
    fn detener_sin_sesion_no_hace_nada() {
        let e = entorno(rapido());
        assert_eq!(e.caso.detener().unwrap(), Sesion::inactiva());
        sin_efectos(&e);
    }

    #[test]
    fn detener_con_fallo_restaurar_deja_seguir_a_la_vigilancia() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, Some(20))]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2));
        // Se para al vigilante para que el juego no "se cierre" en medio.
        e.vigilante.pausar();
        assert!(e.vigilante.esperar_bloqueados(1, TOPE));
        e.pantalla.forzar_fallo_restaurar(true);

        assert!(e.caso.detener().unwrap_err().es(ErrorApp::FALLO_RESTAURAR));
        e.pantalla.forzar_fallo_restaurar(false);
        e.vigilante.reanudar();
        hilo.join().unwrap();

        // El juego se cerró solo y la vigilancia, que siguió, restauró.
        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn una_vigilancia_vieja_no_termina_una_sesion_nueva() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        e.vigilante.pausar();

        // Sesión A: su hilo queda parado dentro de `buscar`.
        let (_, hilo_viejo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.vigilante.esperar_bloqueados(1, TOPE));
        e.caso.detener().unwrap();

        // Sesión B, con el hilo viejo todavía parado.
        let (_, hilo_nuevo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.vigilante.esperar_bloqueados(2, TOPE));
        e.vigilante.reanudar();

        hilo_viejo.join().unwrap(); // ve otra generación y sale callado
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 4));
        assert!(e.repo.leer().unwrap().unwrap().activa, "B sigue activa");
        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                restaurado(Motivo::Detener),
                iniciada(),
                detectado(100)
            ],
            "un solo juego-detectado: el de B"
        );

        e.caso.detener().unwrap();
        hilo_nuevo.join().unwrap();
    }

    #[test]
    fn proceso_vigilar_vacio_usa_el_nombre_del_exe() {
        let e = entorno(rapido());
        // El juego demo tiene `proceso_vigilar: ""` y su exe es demo.exe.
        e.vigilante
            .programar("demo.exe", vec![Vida::new(5, 1, Some(2))]);
        jugar_y_esperar(&e);
        assert!(e.notificador.eventos().contains(&detectado(5)));
    }

    #[test]
    fn compara_el_proceso_sin_importar_mayusculas() {
        let mut juego =
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO);
        juego.proceso_vigilar = "Brawlhalla.exe".into();
        let e = entorno_con(vec![juego], rapido());
        e.vigilante
            .programar("BRAWLHALLA.EXE", vec![Vida::new(9, 2, Some(3))]);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.nombres(),
            vec![
                "sesion-iniciada",
                "juego-detectado",
                "juego-cerrado",
                "modo-restaurado"
            ]
        );
    }

    #[test]
    fn monitor_principal_aunque_sea_display7() {
        let e = entorno(rapido());
        e.pantalla
            .cambiar_device_name(PantallaSimulada::ID_PRINCIPAL, r"\\.\DISPLAY7");
        e.vigilante
            .programar(PROCESO, vec![Vida::new(1, 1, Some(2))]);

        let sesion = jugar_y_esperar(&e);

        assert_eq!(sesion.monitor_id.as_deref(), Some(r"\\.\DISPLAY7"));
    }

    #[test]
    fn monitor_del_perfil_que_no_existe_no_toca_nada() {
        let mut juego =
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO);
        juego.perfil.monitor_id = r"\\.\DISPLAY9".into();
        let e = entorno_con(vec![juego], rapido());

        let error = e.caso.ejecutar(DEMO).unwrap_err();

        assert!(error.es(ErrorApp::MONITOR_NO_EXISTE));
        sin_efectos(&e);
    }

    #[test]
    fn modo_del_perfil_no_soportado_no_toca_nada() {
        let mut juego =
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO);
        juego.perfil.hz = 75;
        let e = entorno_con(vec![juego], rapido());

        assert!(
            e.caso
                .ejecutar(DEMO)
                .unwrap_err()
                .es(ErrorApp::MODO_NO_SOPORTADO)
        );
        sin_efectos(&e);
    }

    #[test]
    fn jugar_otra_vez_despues_de_terminar() {
        let e = entorno(rapido());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(1, 1, Some(2))]);
        jugar_y_esperar(&e);
        e.vigilante.reiniciar();
        assert!(e.caso.ejecutar(DEMO).map(|(_, h)| h.join()).is_ok());
    }

    // ---------- Registro de diagnóstico ----------

    /// Juego demo que vigila un proceso con nombre único (para filtrar el log).
    fn entorno_con_proceso(proceso: &str) -> Entorno {
        let mut juego =
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO);
        juego.proceso_vigilar = proceso.into();
        entorno_con(vec![juego], rapido())
    }

    #[test]
    fn registra_cada_5_intentos_y_cuando_lo_encuentra() {
        let e = entorno_con_proceso("zz-cada5.exe");
        e.vigilante
            .programar("zz-cada5.exe", vec![Vida::new(1, 12, Some(13))]);

        jugar_y_esperar(&e);

        let buscando = pruebas::que_contienen("buscando «zz-cada5.exe»");
        assert_eq!(buscando.len(), 3, "{buscando:?}");
        assert!(buscando[0].starts_with("[vigilancia] buscando «zz-cada5.exe» (intento 1/61, "));
        assert!(buscando[1].contains("(intento 6/61, "));
        assert!(buscando[2].contains("(intento 11/61, "));
        let encontrado = pruebas::que_contienen("«zz-cada5.exe» encontrado");
        assert_eq!(encontrado.len(), 1);
        assert!(
            encontrado[0].contains("pid 1 (intento 12/61, "),
            "{encontrado:?}"
        );
    }

    #[test]
    fn registra_el_no_detectado_con_el_diagnostico() {
        let e = entorno_con_proceso("zz-nunca.exe");

        jugar_y_esperar(&e);

        assert_eq!(pruebas::que_contienen("buscando «zz-nunca.exe»").len(), 13);
        assert_eq!(
            pruebas::que_contienen("«zz-nunca.exe» no apareció").len(),
            1
        );
    }

    #[test]
    fn registra_la_entrada_en_p1() {
        let e = entorno_con_proceso("zz-p1.exe");
        e.vigilante
            .programar("zz-p1.exe", vec![Vida::new(100, 1, Some(3))]);

        jugar_y_esperar(&e);

        assert_eq!(
            pruebas::que_contienen("el pid 100 de «zz-p1.exe» murió; se busca por nombre").len(),
            1
        );
        assert_eq!(
            pruebas::que_contienen("el pid 100 murió; segundo intento por nombre («zz-p1.exe»)")
                .len(),
            1
        );
        assert_eq!(pruebas::que_contienen("«zz-p1.exe» se cerró").len(), 1);
    }

    // ---------- Relanzamientos ----------

    #[test]
    fn p1_relanzamiento_inmediato_sigue_con_el_nuevo_pid() {
        let e = entorno(rapido());
        // 1: buscar→100 · 2: vivo · 3: muerto · 4: buscar→200 (ya está)
        // 5-7: vivo · 8: muerto · 9 y 10: buscar → nada → cerrado.
        e.vigilante.programar(
            PROCESO,
            vec![Vida::new(100, 1, Some(3)), Vida::new(200, 3, Some(8))],
        );

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ],
            "un solo juego-detectado"
        );
        assert_eq!(e.vigilante.pids_consultados(), vec![100, 200]);
    }

    #[test]
    fn p1_relanzamiento_con_retraso_de_un_intervalo() {
        let e = entorno(rapido());
        // 1: buscar→100 · 2: vivo · 3: muerto · 4: buscar → nada
        // (gracia) · 5: buscar→200 · 6-8: vivo · 9: muerto · 10, 11: nada.
        e.vigilante.programar(
            PROCESO,
            vec![Vida::new(100, 1, Some(3)), Vida::new(200, 5, Some(9))],
        );

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.vigilante.pids_consultados(), vec![100, 200]);
    }

    #[test]
    fn p1_relanzamiento_demasiado_tarde_da_el_juego_por_cerrado() {
        let e = entorno(rapido());
        // Aparece recién en el intento 6: después de los dos intentos por nombre.
        e.vigilante.programar(
            PROCESO,
            vec![Vida::new(100, 1, Some(3)), Vida::new(200, 6, None)],
        );

        jugar_y_esperar(&e);

        assert_eq!(e.vigilante.pids_consultados(), vec![100]);
        assert_eq!(e.notificador.nombres().last(), Some(&"modo-restaurado"));
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    // ---------- Fallo de la lista en el camino por nombre ----------

    #[test]
    fn p1_fallo_de_lista_con_juego_detectado_no_restaura_ni_emite() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // La lista falla en plena partida: se asume "sigue abierto".
        e.vigilante.forzar_fallo_lista(true);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "no restaura ni emite mientras la lista falla"
        );
        assert!(e.repo.leer().unwrap().unwrap().activa, "la sesión sigue");

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn p1_varios_fallos_y_luego_lectura_buena_sigue_con_el_mismo_pid() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // Racha de fallos y después una lectura buena con el juego vivo.
        e.vigilante.forzar_fallo_lista(true);
        thread::sleep(Duration::from_millis(20));
        e.vigilante.forzar_fallo_lista(false);
        thread::sleep(Duration::from_millis(20));

        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "sigue la sesión, sin eventos nuevos"
        );
        let s = e.repo.leer().unwrap().unwrap();
        assert!(s.activa);
        assert_eq!(s.pid, Some(100), "el mismo pid");

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn p1_fallo_en_la_espera_inicial_sigue_esperando_y_luego_detecta() {
        let e = entorno(lento());
        // Arranca con la lista fallando; el proceso aparece al leerse bien.
        e.vigilante.forzar_fallo_lista(true);
        e.vigilante.programar(PROCESO, vec![Vida::new(77, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        // Con la lista fallando no detecta nada: sigue esperando (tope intacto).
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada"],
            "aún esperando, sin dar por cerrado"
        );

        // Lectura buena: el juego que aparece se detecta.
        e.vigilante.forzar_fallo_lista(false);
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");
        assert!(e.notificador.eventos().contains(&detectado(77)));

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn p1_fallo_durante_el_juego_no_cierra_y_la_lectura_buena_sin_proceso_cierra() {
        let e = entorno(lento());
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // Fallos seguidos durante la partida y el relanzamiento: no cierra.
        e.vigilante.forzar_fallo_lista(true);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "la lista fallando no cierra"
        );
        assert!(e.repo.leer().unwrap().unwrap().activa);

        // Ahora el juego ya no está y la lista se lee bien: cierra y restaura.
        e.vigilante
            .programar(PROCESO, vec![Vida::new(100, 1, Some(1))]);
        e.vigilante.forzar_fallo_lista(false);
        assert!(
            e.notificador.esperar(TOPE, |ev| ev.len() == 4),
            "cierra tras una lectura buena sin el proceso"
        );
        assert_eq!(
            e.notificador.nombres(),
            vec![
                "sesion-iniciada",
                "juego-detectado",
                "juego-cerrado",
                "modo-restaurado"
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
        hilo.join().unwrap();
    }

    #[test]
    fn p1_el_aviso_de_fallo_de_lista_no_se_repite_por_racha() {
        let e = entorno_con_proceso("zz-aviso-nombre.exe");
        e.vigilante
            .programar("zz-aviso-nombre.exe", vec![Vida::new(100, 1, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // Muchas vueltas con la lista fallando: un solo aviso.
        e.vigilante.forzar_fallo_lista(true);
        thread::sleep(Duration::from_millis(30));
        e.caso.detener().unwrap();
        hilo.join().unwrap();

        assert_eq!(
            pruebas::que_contienen("zz-aviso-nombre.exe); se asume que el juego sigue").len(),
            1,
            "un solo aviso por racha de fallos"
        );
    }

    // ---------- Vigilancia por carpeta (juego de Steam) ----------

    fn steam_con(exes: Vec<&str>) -> Arc<SteamSimulado> {
        Arc::new(SteamSimulado::con_juegos().con_exes(exes))
    }

    #[test]
    fn carpeta_un_proceso_feliz() {
        let e = entorno_steam(steam_con(vec!["Brawlhalla.exe"]), rapido());
        // Aparece en la 1.ª mirada del conjunto (intento 2) y muere en el 5.
        e.vigilante
            .programar("Brawlhalla.exe", vec![Vida::new(100, 2, Some(5))]);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn carpeta_el_juego_aparece_mas_tarde_dentro_de_la_espera() {
        let e = entorno_steam(steam_con(vec!["Juego.exe"]), rapido());
        e.vigilante
            .programar("Juego.exe", vec![Vida::new(7, 4, Some(7))]);

        jugar_y_esperar(&e);

        assert!(e.notificador.eventos().contains(&detectado(7)));
        assert_eq!(e.notificador.nombres().last(), Some(&"modo-restaurado"));
    }

    #[test]
    fn carpeta_un_proceso_muere_pero_otro_sigue_actualiza_pid_sin_evento() {
        let e = entorno_steam(steam_con(vec!["Aux.exe", "Main.exe"]), lento());
        // Aux (detectado primero) muere en el 6; Main sigue vivo siempre.
        e.vigilante
            .programar("Aux.exe", vec![Vida::new(50, 2, Some(6))]);
        e.vigilante
            .programar("Main.exe", vec![Vida::new(100, 2, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert!(esperar_pid(&e, 100), "el pid pasó de Aux a Main");
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "al cambiar de proceso no hay evento nuevo"
        );

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn carpeta_lanzador_cierra_y_el_juego_aparece_dentro_de_la_gracia() {
        // El lanzador (Boot) se detecta primero y muere en el 4; nada vivo en
        // el 4, y en la segunda oportunidad (tras la gracia, intento 5) aparece
        // el juego. No restaura, pasa el pid de Boot a Game y no emite nada
        // nuevo. (El concurrente —dos vivos a la vez— lo cubre otro test; aquí
        // hay un hueco sin ningún proceso del conjunto, como un relanzamiento.)
        let e = entorno_steam(steam_con(vec!["Boot.exe", "Game.exe"]), lento());
        e.vigilante
            .programar("Boot.exe", vec![Vida::new(50, 2, Some(4))]);
        e.vigilante
            .programar("Game.exe", vec![Vida::new(100, 5, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert!(esperar_pid(&e, 100), "el pid pasó del lanzador al juego");
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "no restaura ni emite un evento nuevo al relanzarse dentro de la gracia"
        );

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn carpeta_lanzador_cierra_y_el_juego_aparece_despues_de_la_gracia_restaura() {
        // Igual que el anterior, pero el juego recién aparece en el 6: la
        // segunda oportunidad ya miró (en el 5) y no había nada, así que se da
        // por cerrado y restaura, igual que hoy.
        let e = entorno_steam(steam_con(vec!["Boot.exe", "Game.exe"]), rapido());
        e.vigilante
            .programar("Boot.exe", vec![Vida::new(50, 2, Some(4))]);
        e.vigilante
            .programar("Game.exe", vec![Vida::new(100, 6, None)]);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(50),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn carpeta_nombre_propio_ya_abierto_se_detecta() {
        let e = entorno_steam(steam_con(vec!["Propio.exe"]), rapido());
        // Ya estaba abierto antes de lanzar (desde 1): un nombre propio cuenta igual.
        e.vigilante
            .programar("Propio.exe", vec![Vida::new(9, 1, Some(5))]);

        jugar_y_esperar(&e);

        assert!(e.notificador.eventos().contains(&detectado(9)));
    }

    #[test]
    fn carpeta_generico_ya_abierto_no_cuenta_pero_uno_nuevo_si() {
        let e = entorno_steam(steam_con(vec!["launcher.exe"]), rapido());
        // launcher 11 ya estaba antes (desde 1) y sigue; 22 aparece nuevo en el 3.
        e.vigilante.programar(
            "launcher.exe",
            vec![Vida::new(11, 1, None), Vida::new(22, 3, Some(6))],
        );

        jugar_y_esperar(&e);

        let eventos = e.notificador.eventos();
        assert!(eventos.contains(&detectado(22)), "{eventos:?}");
        assert!(!eventos.contains(&detectado(11)), "el viejo no cuenta");
        // Aunque el launcher viejo siga abierto, el juego se da por cerrado.
        assert_eq!(eventos.last(), Some(&restaurado(Motivo::JuegoCerrado)));
    }

    #[test]
    fn carpeta_un_ayudante_abierto_no_impide_cerrar() {
        // El conjunto solo trae el exe del juego (los ayudantes se filtran en
        // el adaptador): un anti-cheat vivo no está en el conjunto y se ignora.
        let e = entorno_steam(steam_con(vec!["Juego.exe"]), rapido());
        e.vigilante
            .programar("Juego.exe", vec![Vida::new(5, 2, Some(5))]);
        e.vigilante
            .programar("EasyAntiCheat.exe", vec![Vida::new(99, 1, None)]);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos().last(),
            Some(&restaurado(Motivo::JuegoCerrado))
        );
    }

    #[test]
    fn carpeta_si_la_foto_falla_en_plena_partida_no_restaura() {
        let e = entorno_steam(steam_con(vec!["Juego.exe"]), lento());
        e.vigilante
            .programar("Juego.exe", vec![Vida::new(5, 2, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // Con la foto fallando, la vigilancia asume "sigue abierto": no cierra.
        e.vigilante.forzar_fallo_foto(true);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(
            e.notificador.nombres(),
            vec!["sesion-iniciada", "juego-detectado"],
            "no restaura mientras la foto falla"
        );
        assert!(e.repo.leer().unwrap().unwrap().activa, "la sesión sigue");

        e.caso.detener().unwrap();
        hilo.join().unwrap();
    }

    #[test]
    fn carpeta_sin_exe_util_da_fallo_steam_sin_tocar_nada() {
        // Juego desinstalado / carpeta sin ningún .exe útil.
        let e = entorno_steam(
            Arc::new(SteamSimulado::con_juegos().sin_carpeta()),
            rapido(),
        );

        let error = e.caso.ejecutar(DEMO).unwrap_err();

        assert!(error.es(ErrorApp::FALLO_STEAM), "{error}");
        sin_efectos(&e);
    }

    #[test]
    fn carpeta_detener_mientras_espera_el_juego() {
        let e = entorno_steam(steam_con(vec!["Juego.exe"]), lento());
        // No se programa ningún proceso: nunca aparece, el hilo espera.
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();

        assert_eq!(e.caso.detener().unwrap(), Sesion::inactiva());
        hilo.join().unwrap();

        assert_eq!(
            e.notificador.eventos(),
            vec![iniciada(), restaurado(Motivo::Detener)]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }

    #[test]
    fn carpeta_con_la_foto_fallando_desde_el_inicio_no_detecta_y_avisa() {
        // Si la foto falla ya en la previa y sigue fallando, no se detecta nada
        // (PROCESO_NO_DETECTADO) y queda el aviso de la foto previa fallida.
        let e = entorno_steam(steam_con(vec!["Juego.exe"]), rapido());
        e.vigilante.forzar_fallo_foto(true);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                Evento::Error(ErrorApp::proceso_no_detectado()),
                restaurado(Motivo::Error)
            ]
        );
        assert!(!pruebas::que_contienen("la foto previa al lanzar falló").is_empty());
    }

    #[test]
    fn carpeta_el_aviso_de_fallo_de_foto_no_se_repite_por_racha() {
        let e = entorno_steam(steam_con(vec!["zz-aviso-carpeta.exe"]), lento());
        e.vigilante
            .programar("zz-aviso-carpeta.exe", vec![Vida::new(5, 2, None)]);
        let (_, hilo) = e.caso.ejecutar(DEMO).unwrap();
        assert!(e.notificador.esperar(TOPE, |ev| ev.len() == 2), "detectado");

        // Muchas vueltas con la foto fallando: un solo aviso (igual que por nombre).
        e.vigilante.forzar_fallo_foto(true);
        thread::sleep(Duration::from_millis(30));
        e.caso.detener().unwrap();
        hilo.join().unwrap();

        assert_eq!(
            pruebas::que_contienen("zz-aviso-carpeta.exe); se asume que el juego sigue").len(),
            1,
            "un solo aviso por racha de fallos"
        );
    }

    #[test]
    fn carpeta_juego_de_steam_de_la_lista_corre_todo_el_flujo() {
        // Un juego agregado desde la lista de Steam: su ruta_exe es el steam.exe
        // que informa la biblioteca simulada y se lanza con `-applaunch`. Se
        // vigila por carpeta y corre el flujo completo (esperando → detectado →
        // cerrado → restaurado), igual que el "Juego de Steam (demo)".
        let mut juego = RepoJuegosMemoria::juego(DEMO, "Portal", RUTA_STEAM_SIMULADO);
        juego.argumentos = "-applaunch 400".into();
        juego.proceso_vigilar = String::new();
        let e = armar(
            vec![juego],
            steam_con(vec!["Portal.exe"]),
            &[RUTA_STEAM_SIMULADO],
            rapido(),
        );
        // Aparece en la 1.ª mirada del conjunto (intento 2) y muere en el 5.
        e.vigilante
            .programar("Portal.exe", vec![Vida::new(100, 2, Some(5))]);

        jugar_y_esperar(&e);

        assert_eq!(
            e.notificador.eventos(),
            vec![
                iniciada(),
                detectado(100),
                cerrado(),
                restaurado(Motivo::JuegoCerrado)
            ]
        );
        assert_eq!(e.repo.leer().unwrap(), None);
    }
}
