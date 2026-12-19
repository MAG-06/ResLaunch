//! Crear, editar y borrar juegos.
//!
//! `guardar(entrada)`:
//! 1. limpia y valida los campos → `DATOS_INVALIDOS` con el campo;
//! 2. el exe tiene que existir → `EXE_NO_EXISTE` (sin turno: no depende del
//!    estado y así un disco lento no frena a `jugar`);
//! 3. con el turno tomado:
//!    - si la sesión activa es de ese juego → `JUEGO_EN_USO` (con
//!      `sesion.json` dañado → `DATOS_INVALIDOS`: no se puede saber);
//!    - sin `id` = crear: `id` nuevo, `creado` = `actualizado` = ahora,
//!      `portada` vacía, va al final;
//!    - con `id` = editar: si no está → `JUEGO_NO_EXISTE`; conserva `creado`
//!      (si estaba vacío, ahora) y `portada`; `actualizado` = ahora;
//!    - escribe (`DATOS_INVALIDOS` si `games.json` está dañado, sin escribir;
//!      `FALLO_GUARDAR`).
//!
//! `borrar(id)`, con el turno tomado: `JUEGO_EN_USO`, `JUEGO_NO_EXISTE`,
//! `DATOS_INVALIDOS` o `FALLO_GUARDAR`. Después de quitarlo de la lista
//! borra sus portadas (mejor esfuerzo).
//!
//! `poner_portada(id, ruta)`:
//! 1. **sin turno**: lee la imagen y la valida por sus bytes →
//!    `IMAGEN_INVALIDA` (no existe, no es PNG/JPG/WebP o pasa de 2 MB);
//! 2. con el turno: lee la sesión (`DATOS_INVALIDOS` si está dañada; **no**
//!    mira si el juego está en uso), busca el juego (`DATOS_INVALIDOS`,
//!    `JUEGO_NO_EXISTE`) y revisa que su `id` sirva como nombre de archivo
//!    (`DATOS_INVALIDOS`). Hasta aquí no se escribió nada;
//! 3. escribe la imagen en `portadas/<id>.<ext>` (`FALLO_GUARDAR`);
//! 4. guarda el juego con `portada` = esa ruta y `actualizado` = ahora. Si
//!    falla, borra la imagen nueva salvo que tenga la misma ruta que la
//!    anterior (así `games.json` nunca apunta a un archivo que no está) y
//!    `FALLO_GUARDAR`;
//! 5. borra las portadas de ese `id` con otra extensión.
//!
//! `quitar_portada(id)`, con el turno: sesión y juego como arriba; si tenía
//! portada, `portada: null` y `actualizado` = ahora (`FALLO_GUARDAR`); si
//! no tenía, no escribe. Después borra los archivos (mejor esfuerzo).
//!
//! Solo se borran archivos `portadas/<id>.<ext>` armados con el `id`, nunca
//! la ruta que diga `games.json` (que puede estar escrita a mano).
//!
//! El turno es el mismo que usa `jugar`: entre revisar la sesión y escribir
//! no puede arrancar un juego, y `jugar` nunca lee una lista a medio cambiar.

use std::sync::Arc;
use std::time::SystemTime;

use super::ControlSesion;
use crate::dominio::{
    ErrorApp, Juego, JuegoEntrada, TipoImagen, appid_valido, id_sirve_para_archivo, iso8601_utc,
    revisar_imagen, ruta_portada, tipo_de_ruta_propia,
};
use crate::puertos::{Lanzador, RepoJuegos, RepoPortadas, RepoSesion, Steam};

/// Función que da un texto nuevo cada vez (la fecha actual o un `id`).
type Generador = Box<dyn Fn() -> String + Send + Sync>;

pub struct GestionarJuegos {
    juegos: Arc<dyn RepoJuegos + Send + Sync>,
    sesion: Arc<dyn RepoSesion + Send + Sync>,
    lanzador: Arc<dyn Lanzador + Send + Sync>,
    portadas: Arc<dyn RepoPortadas + Send + Sync>,
    steam: Arc<dyn Steam + Send + Sync>,
    control: Arc<ControlSesion>,
    /// Fecha y hora actual en ISO 8601 (UTC).
    ahora: Generador,
    /// `id` para un juego nuevo.
    nuevo_id: Generador,
}

impl GestionarJuegos {
    /// Con el reloj del sistema y `id` UUID v4.
    pub fn new(
        juegos: Arc<dyn RepoJuegos + Send + Sync>,
        sesion: Arc<dyn RepoSesion + Send + Sync>,
        lanzador: Arc<dyn Lanzador + Send + Sync>,
        portadas: Arc<dyn RepoPortadas + Send + Sync>,
        steam: Arc<dyn Steam + Send + Sync>,
        control: Arc<ControlSesion>,
    ) -> Self {
        Self {
            juegos,
            sesion,
            lanzador,
            portadas,
            steam,
            control,
            ahora: Box::new(|| iso8601_utc(SystemTime::now())),
            nuevo_id: Box::new(|| uuid::Uuid::new_v4().to_string()),
        }
    }

    /// Para los tests: reloj e `id` falsos.
    #[cfg(test)]
    fn con_generadores(
        mut self,
        ahora: impl Fn() -> String + Send + Sync + 'static,
        nuevo_id: impl Fn() -> String + Send + Sync + 'static,
    ) -> Self {
        self.ahora = Box::new(ahora);
        self.nuevo_id = Box::new(nuevo_id);
        self
    }

    /// Crea (sin `id`) o edita (con `id`) y devuelve el juego guardado.
    ///
    /// Errores: `DATOS_INVALIDOS`, `EXE_NO_EXISTE`, `JUEGO_NO_EXISTE`,
    /// `JUEGO_EN_USO`, `FALLO_GUARDAR`.
    pub fn guardar(&self, entrada: &JuegoEntrada) -> Result<Juego, ErrorApp> {
        let limpia = entrada.limpiar()?;
        if !self.lanzador.existe(&limpia.ruta_exe) {
            registrar!("[gestionar_juegos] no existe el exe de «{}»", limpia.nombre);
            return Err(ErrorApp::exe_no_existe());
        }
        self.control.con_turno(|_| match limpia.id.clone() {
            None => {
                self.exigir_libre(None)?;
                self.crear(limpia)
            }
            Some(id) => {
                self.exigir_libre(Some(&id))?;
                self.editar(&id, limpia)
            }
        })
    }

    /// Errores: `JUEGO_EN_USO`, `JUEGO_NO_EXISTE`, `DATOS_INVALIDOS`,
    /// `FALLO_GUARDAR`.
    pub fn borrar(&self, id: &str) -> Result<(), ErrorApp> {
        self.control.con_turno(|_| {
            self.exigir_libre(Some(id))?;
            self.juegos.borrar(id)?;
            self.borrar_portadas(id, None);
            Ok(())
        })
    }

    /// Pone (o cambia) la portada y devuelve el juego guardado. Se puede
    /// aunque el juego esté en uso.
    ///
    /// Errores: `IMAGEN_INVALIDA`, `JUEGO_NO_EXISTE`, `DATOS_INVALIDOS`,
    /// `FALLO_GUARDAR`.
    pub fn poner_portada(&self, id: &str, ruta: &str) -> Result<Juego, ErrorApp> {
        let bytes = self.portadas.leer_origen(ruta)?;
        let tipo = revisar_imagen(&bytes).map_err(|motivo| {
            registrar!("[portadas] la imagen elegida no sirve: {motivo}");
            ErrorApp::imagen_invalida()
        })?;
        self.escribir_portada(id, tipo, &bytes)
    }

    /// Pone (o cambia) la portada tomándola de Steam por su `appid`, con las
    /// mismas reglas que `poner_portada`. Primero valida el `appid`, después
    /// la imagen y recién después el juego.
    ///
    /// Errores: `DATOS_INVALIDOS` (appid), `IMAGEN_INVALIDA`,
    /// `JUEGO_NO_EXISTE`, `FALLO_GUARDAR`.
    pub fn poner_portada_steam(&self, id: &str, appid: &str) -> Result<Juego, ErrorApp> {
        if !appid_valido(appid) {
            registrar!("[portadas] appid inválido para la portada de Steam");
            return Err(ErrorApp::campo_invalido(
                "El identificador de Steam no es válido.",
            ));
        }
        let bytes = self.steam.portada(appid).ok_or_else(|| {
            registrar!("[portadas] Steam no tiene una portada usable para {appid}");
            ErrorApp::imagen_invalida()
        })?;
        let tipo = revisar_imagen(&bytes).map_err(|motivo| {
            registrar!("[portadas] la portada de Steam no sirve: {motivo}");
            ErrorApp::imagen_invalida()
        })?;
        self.escribir_portada(id, tipo, &bytes)
    }

    /// Escribe la imagen ya validada en `portadas/<id>.<ext>` y actualiza el
    /// juego, con el turno tomado. Es el cuerpo común de `poner_portada` y
    /// `poner_portada_steam`.
    fn escribir_portada(
        &self,
        id: &str,
        tipo: TipoImagen,
        bytes: &[u8],
    ) -> Result<Juego, ErrorApp> {
        self.control.con_turno(|_| {
            let anterior = self.juego_para_portada(id)?;
            if !id_sirve_para_archivo(&anterior.id) {
                registrar!(
                    "[portadas] el id «{}» no sirve como nombre de archivo",
                    anterior.id
                );
                return Err(ErrorApp::juego_invalido(&anterior.nombre));
            }
            self.portadas.guardar(&anterior.id, tipo, bytes)?;

            let tipo_anterior = tipo_de_ruta_propia(&anterior.id, anterior.portada.as_deref());
            let juego = Juego {
                portada: Some(ruta_portada(&anterior.id, tipo)),
                actualizado: (self.ahora)(),
                ..anterior
            };
            if let Err(error) = self.juegos.guardar(&juego) {
                // Queda solo la que `games.json` sigue nombrando (si es de
                // las nuestras); la nueva, si tiene otra ruta, se borra.
                self.portadas.borrar(&juego.id, tipo_anterior);
                return Err(error);
            }
            self.portadas.borrar(&juego.id, Some(tipo));
            Ok(juego)
        })
    }

    /// Quita la portada y devuelve el juego. Sin portada no es error (y no
    /// escribe `games.json`).
    ///
    /// Errores: `JUEGO_NO_EXISTE`, `DATOS_INVALIDOS`, `FALLO_GUARDAR`.
    pub fn quitar_portada(&self, id: &str) -> Result<Juego, ErrorApp> {
        self.control.con_turno(|_| {
            let anterior = self.juego_para_portada(id)?;
            let juego = if anterior.portada.is_some() {
                let juego = Juego {
                    portada: None,
                    actualizado: (self.ahora)(),
                    ..anterior
                };
                self.juegos.guardar(&juego)?;
                juego
            } else {
                anterior
            };
            self.borrar_portadas(&juego.id, None);
            Ok(juego)
        })
    }

    /// Lee la sesión (dañada → `DATOS_INVALIDOS`, sin mirar si está en uso)
    /// y busca el juego. Va con el turno tomado.
    fn juego_para_portada(&self, id: &str) -> Result<Juego, ErrorApp> {
        self.sesion.leer()?;
        self.juegos
            .buscar(id)?
            .ok_or_else(ErrorApp::juego_no_existe)
    }

    /// Borra los archivos de portada del `id` (mejor esfuerzo). Con un `id`
    /// que no sirve como nombre de archivo no se borra nada.
    fn borrar_portadas(&self, id: &str, conservar: Option<TipoImagen>) {
        if id_sirve_para_archivo(id) {
            self.portadas.borrar(id, conservar);
        } else {
            registrar!("[portadas] el id «{id}» no sirve como nombre de archivo: no se borra nada");
        }
    }

    /// Lee la sesión (así un `sesion.json` dañado frena cualquier cambio) y,
    /// si es la del juego `id`, `JUEGO_EN_USO`. Va con el turno tomado.
    fn exigir_libre(&self, id: Option<&str>) -> Result<(), ErrorApp> {
        let sesion = self.sesion.leer()?;
        let en_uso = match (id, sesion) {
            (Some(id), Some(sesion)) => sesion.activa && sesion.juego_id.as_deref() == Some(id),
            _ => false,
        };
        if en_uso {
            registrar!(
                "[gestionar_juegos] «{}» está en uso",
                id.unwrap_or_default()
            );
            return Err(ErrorApp::juego_en_uso());
        }
        Ok(())
    }

    fn crear(&self, limpia: JuegoEntrada) -> Result<Juego, ErrorApp> {
        let ahora = (self.ahora)();
        let juego = limpia.en_juego((self.nuevo_id)(), None, ahora.clone(), ahora);
        self.juegos.guardar(&juego)?;
        Ok(juego)
    }

    fn editar(&self, id: &str, limpia: JuegoEntrada) -> Result<Juego, ErrorApp> {
        let anterior = self
            .juegos
            .buscar(id)?
            .ok_or_else(ErrorApp::juego_no_existe)?;
        let ahora = (self.ahora)();
        let creado = if anterior.creado.trim().is_empty() {
            ahora.clone()
        } else {
            anterior.creado
        };
        let juego = limpia.en_juego(anterior.id, anterior.portada, creado, ahora);
        self.juegos.guardar(&juego)?;
        Ok(juego)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::adaptadores::simulado::{
        APPID_BALDURS, APPID_PORTAL, LanzadorSimulado, RUTA_STEAM_SIMULADO, RepoJuegosMemoria,
        RepoPortadasMemoria, RepoSesionMemoria, SteamSimulado,
    };
    use crate::dominio::{MAX_PORTADA, Modo, Sesion, imagen_de_prueba};

    const RUTA_NUEVO: &str = r"C:\Juegos\Nuevo\nuevo.exe";
    const DEMO: &str = RepoJuegosMemoria::ID_DEMO;

    struct Prueba {
        gestionar: GestionarJuegos,
        juegos: Arc<RepoJuegosMemoria>,
        sesion: Arc<RepoSesionMemoria>,
        portadas: Arc<RepoPortadasMemoria>,
        control: Arc<ControlSesion>,
    }

    /// Reloj que avanza un segundo en cada llamada e `id` `id-1`, `id-2`…
    fn prueba() -> Prueba {
        let (juegos, sesion, lanzador, control) = puertos();
        let portadas = Arc::new(origenes());
        let segundos = AtomicUsize::new(0);
        let ids = AtomicUsize::new(0);
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            sesion.clone(),
            lanzador,
            portadas.clone(),
            Arc::new(SteamSimulado::con_juegos()),
            control.clone(),
        )
        .con_generadores(
            move || {
                let s = segundos.fetch_add(1, Ordering::Relaxed);
                format!("2026-11-30T10:00:{s:02}Z")
            },
            move || format!("id-{}", ids.fetch_add(1, Ordering::Relaxed) + 1),
        );
        Prueba {
            gestionar,
            juegos,
            sesion,
            portadas,
            control,
        }
    }

    // "Archivos" que el usuario puede elegir como portada.
    const PNG: &str = r"C:\Imagenes\tapa.png";
    const JPG: &str = r"C:\Imagenes\tapa.jpg";
    const WEBP: &str = r"C:\Imagenes\tapa.webp";
    const MENTIRA: &str = r"C:\Imagenes\texto.png";
    const VACIA: &str = r"C:\Imagenes\vacia.png";
    const JUSTA: &str = r"C:\Imagenes\justa.png";
    const GRANDE: &str = r"C:\Imagenes\grande.png";
    const FALTA: &str = r"C:\Imagenes\no-esta.png";

    fn origenes() -> RepoPortadasMemoria {
        let repo = RepoPortadasMemoria::new();
        repo.poner_origen(PNG, &imagen_de_prueba(TipoImagen::Png, 64));
        repo.poner_origen(JPG, &imagen_de_prueba(TipoImagen::Jpg, 64));
        repo.poner_origen(WEBP, &imagen_de_prueba(TipoImagen::Webp, 64));
        repo.poner_origen(MENTIRA, b"esto es texto, no una imagen");
        repo.poner_origen(VACIA, b"");
        repo.poner_origen(JUSTA, &imagen_de_prueba(TipoImagen::Png, MAX_PORTADA));
        repo.poner_origen(GRANDE, &imagen_de_prueba(TipoImagen::Png, MAX_PORTADA + 1));
        repo
    }

    fn puertos() -> (
        Arc<RepoJuegosMemoria>,
        Arc<RepoSesionMemoria>,
        Arc<LanzadorSimulado>,
        Arc<ControlSesion>,
    ) {
        let mut demo =
            RepoJuegosMemoria::juego(DEMO, "Juego de prueba", RepoJuegosMemoria::RUTA_DEMO);
        demo.portada = Some("portada.png".into());
        let sin_exe = RepoJuegosMemoria::juego(
            RepoJuegosMemoria::ID_SIN_EXE,
            "Juego sin exe",
            RepoJuegosMemoria::RUTA_SIN_EXE,
        );
        (
            Arc::new(RepoJuegosMemoria::new(vec![demo, sin_exe])),
            Arc::new(RepoSesionMemoria::default()),
            Arc::new(LanzadorSimulado::new(&[
                RepoJuegosMemoria::RUTA_DEMO,
                RUTA_NUEVO,
                RUTA_STEAM_SIMULADO,
            ])),
            Arc::new(ControlSesion::new()),
        )
    }

    /// Lo que mandaría React para crear (con espacios de más).
    fn entrada() -> JuegoEntrada {
        serde_json::from_value(json!({
            "nombre": "  Nuevo ",
            "ruta_exe": format!(" {RUTA_NUEVO} "),
            "argumentos": " -windowed ",
            "proceso_vigilar": " nuevo.exe ",
            "perfil": { "monitor_id": "principal", "ancho": 1280, "alto": 720, "hz": 60 }
        }))
        .unwrap()
    }

    fn editar(id: &str) -> JuegoEntrada {
        JuegoEntrada {
            id: Some(id.into()),
            ..entrada()
        }
    }

    fn ids(repo: &RepoJuegosMemoria) -> Vec<String> {
        repo.listar().unwrap().into_iter().map(|j| j.id).collect()
    }

    fn sesion_de(juego_id: Option<&str>) -> Sesion {
        Sesion::nueva(
            r"\\.\DISPLAY1",
            Modo::new(1920, 1080, 60),
            Modo::new(1440, 1080, 60),
            "2026-11-30T09:00:00Z".into(),
        )
        .con_juego(juego_id.map(str::to_string))
    }

    #[test]
    fn crear_genera_id_y_fechas_sin_portada_con_trim_y_al_final() {
        let p = prueba();

        let juego = p.gestionar.guardar(&entrada()).unwrap();

        assert_eq!(juego.id, "id-1");
        assert_eq!(juego.creado, "2026-11-30T10:00:00Z");
        assert_eq!(juego.actualizado, juego.creado);
        assert_eq!(juego.portada, None);
        assert_eq!(juego.nombre, "Nuevo");
        assert_eq!(juego.ruta_exe, RUTA_NUEVO);
        assert_eq!(juego.argumentos, "-windowed");
        assert_eq!(juego.proceso_vigilar, "nuevo.exe");
        assert_eq!(
            ids(&p.juegos),
            [DEMO, RepoJuegosMemoria::ID_SIN_EXE, "id-1"]
        );
        // Ida y vuelta: lo devuelto es lo que queda guardado.
        assert_eq!(p.juegos.buscar("id-1").unwrap(), Some(juego));
    }

    #[test]
    fn crear_ignora_portada_y_fechas_que_mande_react() {
        let p = prueba();
        let entrada: JuegoEntrada = serde_json::from_value(json!({
            "id": null,
            "nombre": "Nuevo",
            "ruta_exe": RUTA_NUEVO,
            "portada": "C:/robada.png",
            "creado": "1999-01-01T00:00:00Z",
            "actualizado": "1999-01-01T00:00:00Z",
            "perfil": { "monitor_id": "principal", "ancho": 1280, "alto": 720, "hz": 60 }
        }))
        .unwrap();

        let juego = p.gestionar.guardar(&entrada).unwrap();

        assert_eq!(juego.portada, None);
        assert_eq!(juego.creado, "2026-11-30T10:00:00Z");
    }

    #[test]
    fn dos_crear_seguidos_dan_ids_distintos_con_uuid_real() {
        let (juegos, sesion, lanzador, control) = puertos();
        let gestionar = GestionarJuegos::new(
            juegos.clone(),
            sesion,
            lanzador,
            Arc::new(RepoPortadasMemoria::new()),
            Arc::new(SteamSimulado::con_juegos()),
            control,
        );

        let a = gestionar.guardar(&entrada()).unwrap();
        let b = gestionar.guardar(&entrada()).unwrap();

        assert_ne!(a.id, b.id);
        for juego in [&a, &b] {
            let uuid = uuid::Uuid::parse_str(&juego.id).unwrap();
            assert_eq!(uuid.get_version_num(), 4);
            assert_eq!(juego.creado.len(), "2026-11-30T10:00:00Z".len());
            assert!(juego.creado.ends_with('Z'));
        }
        assert_eq!(juegos.listar().unwrap().len(), 4);
    }

    #[test]
    fn editar_conserva_id_creado_portada_y_posicion_y_cambia_actualizado() {
        let p = prueba();
        let antes = p.juegos.buscar(DEMO).unwrap().unwrap();

        let juego = p.gestionar.guardar(&editar(DEMO)).unwrap();

        assert_eq!(juego.id, DEMO);
        assert_eq!(juego.creado, antes.creado);
        assert_eq!(juego.portada, Some("portada.png".into()));
        assert_eq!(juego.actualizado, "2026-11-30T10:00:00Z");
        assert_ne!(juego.actualizado, antes.actualizado);
        assert_eq!(juego.nombre, "Nuevo");
        assert_eq!(ids(&p.juegos), [DEMO, RepoJuegosMemoria::ID_SIN_EXE]);
        assert_eq!(p.juegos.buscar(DEMO).unwrap(), Some(juego.clone()));

        // Otra edición: el reloj avanzó.
        let otra = p.gestionar.guardar(&editar(DEMO)).unwrap();
        assert_eq!(otra.creado, antes.creado);
        assert_ne!(otra.actualizado, juego.actualizado);
    }

    #[test]
    fn editar_rellena_creado_solo_si_estaba_vacio() {
        let p = prueba();
        let mut a_mano = RepoJuegosMemoria::juego("a-mano", "A mano", RUTA_NUEVO);
        a_mano.creado = String::new();
        a_mano.actualizado = String::new();
        p.juegos.guardar(&a_mano).unwrap();

        let rellenado = p.gestionar.guardar(&editar("a-mano")).unwrap();
        assert_eq!(rellenado.creado, "2026-11-30T10:00:00Z");
        assert_eq!(rellenado.actualizado, rellenado.creado);

        let conservado = p.gestionar.guardar(&editar("a-mano")).unwrap();
        assert_eq!(conservado.creado, "2026-11-30T10:00:00Z");
        assert_eq!(conservado.actualizado, "2026-11-30T10:00:01Z");
    }

    #[test]
    fn editar_un_id_que_no_esta_da_juego_no_existe_sin_escribir() {
        let p = prueba();
        let error = p.gestionar.guardar(&editar("no-esta")).unwrap_err();
        assert!(error.es(ErrorApp::JUEGO_NO_EXISTE));
        assert_eq!(p.juegos.escrituras(), 0);
    }

    #[test]
    fn cada_campo_invalido_da_datos_invalidos_sin_escribir() {
        let p = prueba();
        let romper: [fn(&mut JuegoEntrada); 6] = [
            |e| e.nombre = " ".into(),
            |e| e.ruta_exe = String::new(),
            |e| e.perfil.monitor_id = String::new(),
            |e| e.perfil.ancho = 0,
            |e| e.perfil.alto = 0,
            |e| e.perfil.hz = 0,
        ];
        for romper in romper {
            for base in [entrada(), editar(DEMO)] {
                let mut e = base;
                romper(&mut e);
                let error = p.gestionar.guardar(&e).unwrap_err();
                assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
            }
        }
        assert_eq!(p.juegos.escrituras(), 0);
    }

    #[test]
    fn exe_que_no_existe_da_exe_no_existe_sin_escribir() {
        let p = prueba();
        for base in [entrada(), editar(DEMO)] {
            let e = JuegoEntrada {
                ruta_exe: r"C:\No\esta.exe".into(),
                ..base
            };
            assert!(
                p.gestionar
                    .guardar(&e)
                    .unwrap_err()
                    .es(ErrorApp::EXE_NO_EXISTE)
            );
        }
        assert_eq!(p.juegos.escrituras(), 0);
    }

    #[test]
    fn el_juego_de_la_sesion_activa_no_se_edita_ni_se_borra() {
        let p = prueba();
        p.sesion.guardar(&sesion_de(Some(DEMO))).unwrap();

        let al_editar = p.gestionar.guardar(&editar(DEMO)).unwrap_err();
        let al_borrar = p.gestionar.borrar(DEMO).unwrap_err();

        for error in [al_editar, al_borrar] {
            assert!(error.es(ErrorApp::JUEGO_EN_USO), "{error}");
            assert_eq!(
                error.mensaje,
                "Ese juego se está usando ahora. Detenlo antes de editarlo o borrarlo."
            );
        }
        assert_eq!(p.juegos.escrituras(), 0);

        // Los demás juegos y crear siguen funcionando.
        p.gestionar.guardar(&entrada()).unwrap();
        p.gestionar.borrar(RepoJuegosMemoria::ID_SIN_EXE).unwrap();
    }

    #[test]
    fn con_sesion_de_aplicar_o_de_otro_juego_si_se_puede() {
        for sesion in [
            sesion_de(None),
            sesion_de(Some(RepoJuegosMemoria::ID_SIN_EXE)),
        ] {
            let p = prueba();
            p.sesion.guardar(&sesion).unwrap();
            p.gestionar.guardar(&editar(DEMO)).unwrap();
            p.gestionar.borrar(DEMO).unwrap();
        }
        // Una sesión inactiva guardada tampoco bloquea.
        let p = prueba();
        p.sesion.guardar(&Sesion::inactiva()).unwrap();
        p.gestionar.borrar(DEMO).unwrap();
    }

    #[test]
    fn borrar_quita_y_si_no_esta_da_juego_no_existe() {
        let p = prueba();
        p.gestionar.borrar(DEMO).unwrap();
        assert_eq!(ids(&p.juegos), [RepoJuegosMemoria::ID_SIN_EXE]);
        assert!(
            p.gestionar
                .borrar("no-esta")
                .unwrap_err()
                .es(ErrorApp::JUEGO_NO_EXISTE)
        );
        assert_eq!(p.juegos.escrituras(), 1);
    }

    #[test]
    fn games_json_danado_da_datos_invalidos_sin_escribir() {
        let p = prueba();
        p.juegos.forzar_danado(true);
        for error in [
            p.gestionar.guardar(&entrada()).unwrap_err(),
            p.gestionar.guardar(&editar(DEMO)).unwrap_err(),
            p.gestionar.borrar(DEMO).unwrap_err(),
        ] {
            assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
        }
        assert_eq!(p.juegos.escrituras(), 0);
    }

    #[test]
    fn sesion_json_danado_da_datos_invalidos_sin_escribir_games_json() {
        let p = prueba();
        p.sesion.forzar_datos_invalidos(true);
        for error in [
            p.gestionar.guardar(&entrada()).unwrap_err(),
            p.gestionar.guardar(&editar(DEMO)).unwrap_err(),
            p.gestionar.borrar(DEMO).unwrap_err(),
        ] {
            assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
        }
        assert_eq!(p.juegos.escrituras(), 0);
    }

    #[test]
    fn sesion_danada_o_activa_incompleta_da_datos_invalidos_sin_escribir() {
        for forma in 0..2 {
            let p = prueba();
            if forma == 0 {
                p.sesion.forzar_danado(true);
            } else {
                let mut incompleta = sesion_de(Some(RepoJuegosMemoria::ID_SIN_EXE));
                incompleta.monitor_id = None;
                p.sesion.guardar(&incompleta).unwrap();
            }
            for error in [
                p.gestionar.guardar(&entrada()).unwrap_err(),
                p.gestionar.guardar(&editar(DEMO)).unwrap_err(),
                p.gestionar.borrar(DEMO).unwrap_err(),
            ] {
                assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
            }
            assert_eq!(p.juegos.escrituras(), 0);
        }
    }

    #[test]
    fn fallo_al_escribir_da_fallo_guardar_y_la_lista_queda_igual() {
        let p = prueba();
        let antes = p.juegos.listar().unwrap();
        p.juegos.forzar_fallo_guardar(true);
        for error in [
            p.gestionar.guardar(&entrada()).unwrap_err(),
            p.gestionar.guardar(&editar(DEMO)).unwrap_err(),
            p.gestionar.borrar(DEMO).unwrap_err(),
        ] {
            assert!(error.es(ErrorApp::FALLO_GUARDAR), "{error}");
        }
        assert_eq!(p.juegos.listar().unwrap(), antes);
    }

    #[test]
    fn guardar_y_borrar_esperan_el_turno() {
        let p = Arc::new(prueba());
        let (listo_tx, listo) = mpsc::channel();

        let hilo = p.control.con_turno(|_| {
            let otro = p.clone();
            let hilo = thread::spawn(move || {
                let creado = otro.gestionar.guardar(&entrada()).map(|j| j.id);
                let borrado = otro.gestionar.borrar(DEMO);
                listo_tx.send(()).unwrap();
                (creado, borrado)
            });
            assert!(
                listo.recv_timeout(Duration::from_millis(100)).is_err(),
                "con el turno tomado no escribe"
            );
            assert_eq!(p.juegos.escrituras(), 0);
            hilo
        });

        let (creado, borrado) = hilo.join().unwrap();
        assert_eq!(creado.unwrap(), "id-1");
        borrado.unwrap();
        assert_eq!(p.juegos.escrituras(), 2);
    }

    // ---------- Portadas ----------

    const SIN_EXE: &str = RepoJuegosMemoria::ID_SIN_EXE;
    const ANTES: &str = "2026-11-28T14:05:00Z";

    fn portada_guardada(p: &Prueba, id: &str) -> Option<String> {
        p.juegos.buscar(id).unwrap().unwrap().portada
    }

    #[test]
    fn pone_portadas_png_jpg_y_webp_validas() {
        for (ruta, tipo) in [
            (PNG, TipoImagen::Png),
            (JPG, TipoImagen::Jpg),
            (WEBP, TipoImagen::Webp),
        ] {
            let p = prueba();

            let juego = p.gestionar.poner_portada(SIN_EXE, ruta).unwrap();

            let esperada = format!("portadas/{SIN_EXE}.{}", tipo.extension());
            assert_eq!(juego.portada.as_deref(), Some(esperada.as_str()));
            assert_eq!(juego.actualizado, "2026-11-30T10:00:00Z");
            assert_eq!(juego.creado, ANTES);
            assert_eq!(p.juegos.buscar(SIN_EXE).unwrap(), Some(juego));
            assert_eq!(p.portadas.guardadas(), std::slice::from_ref(&esperada));
            assert_eq!(
                p.portadas.guardada(&esperada),
                Some(imagen_de_prueba(tipo, 64))
            );
            assert_eq!(p.juegos.escrituras(), 1);
        }
    }

    #[test]
    fn exactamente_2_mb_sirve() {
        let p = prueba();
        let juego = p.gestionar.poner_portada(SIN_EXE, JUSTA).unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/juego-sin-exe.png"));
        assert_eq!(
            p.portadas
                .guardada("portadas/juego-sin-exe.png")
                .unwrap()
                .len(),
            MAX_PORTADA
        );
    }

    #[test]
    fn imagen_que_miente_vacia_grande_o_que_no_existe_da_imagen_invalida_sin_escribir() {
        let p = prueba();
        for ruta in [MENTIRA, VACIA, GRANDE, FALTA, ""] {
            let error = p.gestionar.poner_portada(SIN_EXE, ruta).unwrap_err();
            assert!(error.es(ErrorApp::IMAGEN_INVALIDA), "{ruta}: {error}");
            assert!(!error.mensaje.contains('\\'), "sin rutas: {error}");
        }
        // La imagen se revisa antes que el juego.
        assert!(
            p.gestionar
                .poner_portada("no-esta", MENTIRA)
                .unwrap_err()
                .es(ErrorApp::IMAGEN_INVALIDA)
        );
        assert_eq!(p.juegos.escrituras(), 0);
        assert!(p.portadas.guardadas().is_empty());
    }

    #[test]
    fn juego_que_no_existe_da_juego_no_existe_sin_escribir() {
        let p = prueba();
        for error in [
            p.gestionar.poner_portada("no-esta", PNG).unwrap_err(),
            p.gestionar.quitar_portada("no-esta").unwrap_err(),
        ] {
            assert!(error.es(ErrorApp::JUEGO_NO_EXISTE), "{error}");
        }
        assert_eq!(p.juegos.escrituras(), 0);
        assert!(p.portadas.guardadas().is_empty());
    }

    #[test]
    fn cambiar_de_png_a_jpg_borra_la_anterior() {
        let p = prueba();
        p.gestionar.poner_portada(SIN_EXE, PNG).unwrap();

        let juego = p.gestionar.poner_portada(SIN_EXE, JPG).unwrap();

        assert_eq!(juego.portada.as_deref(), Some("portadas/juego-sin-exe.jpg"));
        assert_eq!(juego.actualizado, "2026-11-30T10:00:01Z");
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.jpg"]);
    }

    #[test]
    fn cambiar_de_png_a_png_reemplaza_el_archivo() {
        let p = prueba();
        p.gestionar.poner_portada(SIN_EXE, PNG).unwrap();
        p.gestionar.poner_portada(SIN_EXE, JUSTA).unwrap();
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);
        assert_eq!(
            p.portadas
                .guardada("portadas/juego-sin-exe.png")
                .unwrap()
                .len(),
            MAX_PORTADA
        );
    }

    #[test]
    fn quitar_con_portada_deja_null_actualiza_y_borra_el_archivo() {
        let p = prueba();
        p.gestionar.poner_portada(SIN_EXE, WEBP).unwrap();

        let juego = p.gestionar.quitar_portada(SIN_EXE).unwrap();

        assert_eq!(juego.portada, None);
        assert_eq!(juego.actualizado, "2026-11-30T10:00:01Z");
        assert_eq!(p.juegos.buscar(SIN_EXE).unwrap(), Some(juego));
        assert!(p.portadas.guardadas().is_empty());
        assert_eq!(p.juegos.escrituras(), 2);
    }

    #[test]
    fn quitar_sin_portada_no_escribe_y_borra_las_sueltas() {
        let p = prueba();
        p.portadas
            .poner_guardada("portadas/juego-sin-exe.jpg", b"suelta");

        let juego = p.gestionar.quitar_portada(SIN_EXE).unwrap();

        assert_eq!(juego.portada, None);
        assert_eq!(juego.actualizado, ANTES, "no cambia");
        assert_eq!(p.juegos.escrituras(), 0);
        assert!(p.portadas.guardadas().is_empty());
    }

    #[test]
    fn una_portada_escrita_a_mano_se_reemplaza_pero_su_archivo_no_se_borra() {
        let p = prueba();
        // El juego demo trae `portada: "portada.png"`, escrita a mano.
        p.portadas.poner_guardada("portada.png", b"del usuario");

        let juego = p.gestionar.poner_portada(DEMO, PNG).unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/juego-demo.png"));
        p.gestionar.quitar_portada(DEMO).unwrap();

        assert_eq!(p.portadas.guardadas(), ["portada.png"]);
    }

    #[test]
    fn games_json_o_sesion_json_danados_dan_datos_invalidos_sin_escribir() {
        type Danar = fn(&Prueba);
        let casos: [Danar; 3] = [
            |p| p.juegos.forzar_danado(true),
            |p| p.sesion.forzar_danado(true),
            |p| p.sesion.forzar_datos_invalidos(true),
        ];
        for danar in casos {
            let p = prueba();
            p.portadas
                .poner_guardada("portadas/juego-sin-exe.jpg", b"suelta");
            danar(&p);
            for error in [
                p.gestionar.poner_portada(SIN_EXE, PNG).unwrap_err(),
                p.gestionar.quitar_portada(SIN_EXE).unwrap_err(),
            ] {
                assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
            }
            assert_eq!(p.juegos.escrituras(), 0);
            assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.jpg"]);
        }
    }

    #[test]
    fn el_juego_en_uso_si_puede_cambiar_de_portada() {
        let p = prueba();
        let sesion = sesion_de(Some(DEMO));
        p.sesion.guardar(&sesion).unwrap();

        p.gestionar.poner_portada(DEMO, JPG).unwrap();
        assert_eq!(
            portada_guardada(&p, DEMO).as_deref(),
            Some("portadas/juego-demo.jpg")
        );
        p.gestionar.quitar_portada(DEMO).unwrap();
        assert_eq!(portada_guardada(&p, DEMO), None);

        assert_eq!(
            p.sesion.leer().unwrap(),
            Some(sesion),
            "la sesión no cambia"
        );
    }

    #[test]
    fn borrar_el_juego_borra_su_portada() {
        let p = prueba();
        p.gestionar.poner_portada(SIN_EXE, PNG).unwrap();
        p.gestionar.poner_portada(DEMO, JPG).unwrap();
        p.portadas
            .poner_guardada("portadas/juego-sin-exe.webp", b"suelta");

        p.gestionar.borrar(SIN_EXE).unwrap();

        assert_eq!(p.portadas.guardadas(), ["portadas/juego-demo.jpg"]);
    }

    #[test]
    fn un_id_que_no_sirve_como_archivo_no_escribe_ni_borra() {
        let p = prueba();
        let raro = RepoJuegosMemoria::juego("a.b", "Raro", RUTA_NUEVO);
        p.juegos.guardar(&raro).unwrap();
        p.portadas.poner_guardada("portadas/a.b.png", b"no tocar");
        let escrituras = p.juegos.escrituras();

        let error = p.gestionar.poner_portada("a.b", PNG).unwrap_err();
        assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{error}");
        assert!(error.mensaje.contains("«Raro»"), "{error}");
        assert_eq!(p.juegos.escrituras(), escrituras);

        p.gestionar.quitar_portada("a.b").unwrap();
        p.gestionar.borrar("a.b").unwrap();
        assert_eq!(p.juegos.buscar("a.b").unwrap(), None);
        assert_eq!(p.portadas.guardadas(), ["portadas/a.b.png"]);
    }

    #[test]
    fn si_falla_games_json_la_imagen_nueva_no_queda_huerfana() {
        // Primera portada: no queda nada.
        let p = prueba();
        p.juegos.forzar_fallo_guardar(true);
        let error = p.gestionar.poner_portada(SIN_EXE, PNG).unwrap_err();
        assert!(error.es(ErrorApp::FALLO_GUARDAR));
        assert!(p.portadas.guardadas().is_empty());
        assert_eq!(portada_guardada(&p, SIN_EXE), None);

        // De PNG a JPG: queda la PNG, que es la que nombra `games.json`.
        let p = prueba();
        p.gestionar.poner_portada(SIN_EXE, PNG).unwrap();
        p.juegos.forzar_fallo_guardar(true);
        assert!(
            p.gestionar
                .poner_portada(SIN_EXE, JPG)
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);
        assert_eq!(
            portada_guardada(&p, SIN_EXE).as_deref(),
            Some("portadas/juego-sin-exe.png")
        );

        // De PNG a PNG: el archivo ya se reemplazó y `games.json` lo sigue
        // nombrando (no hay ruta sin archivo).
        assert!(
            p.gestionar
                .poner_portada(SIN_EXE, JUSTA)
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);

        // Quitar: no se borra el archivo si no se pudo escribir `games.json`.
        assert!(
            p.gestionar
                .quitar_portada(SIN_EXE)
                .unwrap_err()
                .es(ErrorApp::FALLO_GUARDAR)
        );
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);
    }

    #[test]
    fn si_falla_escribir_la_imagen_no_cambia_games_json() {
        let p = prueba();
        p.portadas.forzar_fallo_guardar(true);
        let error = p.gestionar.poner_portada(SIN_EXE, PNG).unwrap_err();
        assert!(error.es(ErrorApp::FALLO_GUARDAR));
        assert_eq!(p.juegos.escrituras(), 0);
        assert_eq!(portada_guardada(&p, SIN_EXE), None);
    }

    #[test]
    fn poner_portada_espera_el_turno() {
        let p = Arc::new(prueba());
        let (listo_tx, listo) = mpsc::channel();

        let hilo = p.control.con_turno(|_| {
            let otro = p.clone();
            let hilo = thread::spawn(move || {
                let juego = otro.gestionar.poner_portada(SIN_EXE, PNG);
                listo_tx.send(()).unwrap();
                juego
            });
            assert!(
                listo.recv_timeout(Duration::from_millis(100)).is_err(),
                "con el turno tomado no escribe"
            );
            assert!(p.portadas.guardadas().is_empty());
            hilo
        });

        hilo.join().unwrap().unwrap();
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);
    }

    // ---------- Portadas desde Steam ----------

    #[test]
    fn pone_portada_desde_steam_como_la_normal() {
        let p = prueba();
        let juego = p
            .gestionar
            .poner_portada_steam(SIN_EXE, APPID_PORTAL)
            .unwrap();
        assert_eq!(juego.portada.as_deref(), Some("portadas/juego-sin-exe.png"));
        assert_eq!(juego.actualizado, "2026-11-30T10:00:00Z");
        assert_eq!(p.portadas.guardadas(), ["portadas/juego-sin-exe.png"]);
        assert_eq!(
            p.portadas.guardada("portadas/juego-sin-exe.png"),
            Some(RepoPortadasMemoria::PNG_DEMO.to_vec())
        );
    }

    #[test]
    fn portada_steam_appid_invalido_da_datos_invalidos_sin_tocar_nada() {
        let p = prueba();
        // Aun con un id que no existe, el appid se revisa primero.
        for appid in ["", "40a", " 400"] {
            let error = p
                .gestionar
                .poner_portada_steam("no-esta", appid)
                .unwrap_err();
            assert!(error.es(ErrorApp::DATOS_INVALIDOS), "{appid}: {error}");
        }
        assert_eq!(p.juegos.escrituras(), 0);
        assert!(p.portadas.guardadas().is_empty());
    }

    #[test]
    fn portada_steam_sin_imagen_da_imagen_invalida_antes_que_el_juego() {
        let p = prueba();
        // Baldur's Gate 3 no tiene portada en el simulado; con un id que no
        // existe igual gana IMAGEN_INVALIDA (la imagen se revisa antes).
        let error = p
            .gestionar
            .poner_portada_steam("no-esta", APPID_BALDURS)
            .unwrap_err();
        assert!(error.es(ErrorApp::IMAGEN_INVALIDA), "{error}");
        assert_eq!(p.juegos.escrituras(), 0);
        assert!(p.portadas.guardadas().is_empty());
    }

    #[test]
    fn portada_steam_juego_inexistente_da_juego_no_existe() {
        let p = prueba();
        let error = p
            .gestionar
            .poner_portada_steam("no-esta", APPID_PORTAL)
            .unwrap_err();
        assert!(error.es(ErrorApp::JUEGO_NO_EXISTE), "{error}");
        assert!(p.portadas.guardadas().is_empty());
    }

    /// El appid y la imagen se revisan **antes** de tomar el turno: con el
    /// turno tomado por otro hilo, estos errores vuelven enseguida.
    #[test]
    fn portada_steam_revisa_appid_e_imagen_antes_del_turno() {
        let p = Arc::new(prueba());
        p.control.con_turno(|_| {
            // appid inválido: DATOS_INVALIDOS sin esperar el turno.
            let por_appid = p.clone();
            let h1 = thread::spawn(move || por_appid.gestionar.poner_portada_steam(SIN_EXE, "40a"));
            assert!(
                h1.join()
                    .unwrap()
                    .unwrap_err()
                    .es(ErrorApp::DATOS_INVALIDOS)
            );
            // Sin portada en Steam: IMAGEN_INVALIDA sin esperar el turno.
            let por_imagen = p.clone();
            let h2 = thread::spawn(move || {
                por_imagen
                    .gestionar
                    .poner_portada_steam(SIN_EXE, APPID_BALDURS)
            });
            assert!(
                h2.join()
                    .unwrap()
                    .unwrap_err()
                    .es(ErrorApp::IMAGEN_INVALIDA)
            );
            assert!(p.portadas.guardadas().is_empty());
        });
    }

    // ---------- Guardar un juego agregado desde la lista de Steam ----------

    #[test]
    fn guardar_un_juego_de_steam_de_la_lista_no_da_exe_no_existe() {
        let p = prueba();
        // Como lo mandaría React al elegir "Portal" de la lista: la ruta del
        // steam.exe que informa la biblioteca simulada y `-applaunch <appid>`.
        let portal: JuegoEntrada = serde_json::from_value(json!({
            "nombre": "Portal",
            "ruta_exe": RUTA_STEAM_SIMULADO,
            "argumentos": format!("-applaunch {APPID_PORTAL}"),
            "proceso_vigilar": "",
            "perfil": { "monitor_id": "principal", "ancho": 1280, "alto": 720, "hz": 60 }
        }))
        .unwrap();

        let juego = p.gestionar.guardar(&portal).unwrap();
        assert_eq!(juego.ruta_exe, RUTA_STEAM_SIMULADO);
        assert_eq!(juego.argumentos, "-applaunch 400");

        // Un juego cuyo exe no existe sigue dando EXE_NO_EXISTE.
        let sin_exe = JuegoEntrada {
            ruta_exe: RepoJuegosMemoria::RUTA_SIN_EXE.into(),
            ..entrada()
        };
        assert!(
            p.gestionar
                .guardar(&sin_exe)
                .unwrap_err()
                .es(ErrorApp::EXE_NO_EXISTE)
        );
    }
}
