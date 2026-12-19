//! Puertos: lo que los casos de uso necesitan del mundo exterior.
//! Los adaptadores (WinAPI, JSON, Tauri, simulado) los implementan.

use std::sync::mpsc::SyncSender;

use crate::dominio::{
    BibliotecaSteam, ErrorApp, EstadoInicio, Evento, Juego, LecturaSesion, Modo, Monitor, Sesion,
    TipoImagen, Ventana,
};

/// Acceso a las pantallas del sistema.
///
/// `monitor_id` es el `id` de [`Monitor`] (el `DeviceName` en Windows).
pub trait Pantalla {
    /// Monitores activos en el escritorio, ya numerados con
    /// [`crate::dominio::numerar_monitores`] (el principal primero).
    /// Si no hay, lista vacía.
    fn monitores(&self) -> Vec<Monitor>;

    /// Modos que admite el monitor, tal cual los da el sistema (pueden venir
    /// repetidos y desordenados; el caso de uso limpia la lista).
    /// Error: `MONITOR_NO_EXISTE`.
    fn modos(&self, monitor_id: &str) -> Result<Vec<Modo>, ErrorApp>;

    /// Modo que tiene el monitor ahora. Error: `MONITOR_NO_EXISTE`.
    fn modo_actual(&self, monitor_id: &str) -> Result<Modo, ErrorApp>;

    /// Cambia el modo de forma temporal (nunca en el registro).
    /// Errores: `MODO_NO_SOPORTADO` o `FALLO_APLICAR_MODO`.
    fn aplicar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp>;

    /// Vuelve a `modo` (el original) y, si falla, al modo del registro.
    /// Error: `FALLO_RESTAURAR`.
    fn restaurar(&self, monitor_id: &str, modo: &Modo) -> Result<(), ErrorApp>;

    /// Vuelve **solo** al modo guardado en el registro (sin escribirlo).
    /// Se usa cuando el monitor de la sesión ya no existe y se cae al
    /// principal. Error: `FALLO_RESTAURAR`.
    fn volver_al_registro(&self, monitor_id: &str) -> Result<(), ErrorApp>;
}

/// Dónde se guarda la sesión activa (en la app real, `sesion.json`).
pub trait RepoSesion {
    /// Qué hay guardado: nada, una sesión o algo dañado (JSON roto, otra
    /// forma o una sesión activa sin `monitor_id` o sin `modo_original`).
    /// Error: `DATOS_INVALIDOS` si no se puede ni abrir (eso no es "dañado").
    fn revisar(&self) -> Result<LecturaSesion, ErrorApp>;

    /// `Ok(None)` si no hay sesión guardada. Error: `DATOS_INVALIDOS` (dañado
    /// o no se puede abrir).
    fn leer(&self) -> Result<Option<Sesion>, ErrorApp> {
        match self.revisar()? {
            LecturaSesion::Nada => Ok(None),
            LecturaSesion::Sesion(sesion) => Ok(Some(sesion)),
            LecturaSesion::Danada => Err(ErrorApp::datos_invalidos()),
        }
    }

    /// Guarda una copia de lo dañado (`.dañado`, solo si no existe o es
    /// distinta) y lo borra. Si la copia falla, se borra igual (queda en el
    /// registro técnico). Si no hay nada, no es error. Error: `FALLO_GUARDAR`.
    fn apartar_danado(&self) -> Result<(), ErrorApp>;

    /// Guarda (reemplaza) la sesión. Errores: `FALLO_GUARDAR`, o
    /// `DATOS_INVALIDOS` si lo guardado está dañado (no se sobrescribe).
    fn guardar(&self, sesion: &Sesion) -> Result<(), ErrorApp>;

    /// Borra la sesión. Si no había, no es error. Error: `FALLO_GUARDAR`.
    fn borrar(&self) -> Result<(), ErrorApp>;
}

/// Atajo de teclado global de emergencia (`Ctrl+Alt+Shift+R`).
pub trait Atajo {
    /// Registra la combinación; en cada pulsación manda `()` por `aviso` sin
    /// bloquear (si ya hay una pendiente, se descarta). Devuelve si quedó
    /// registrada (`false` si otra app la usa: la app sigue sin atajo). No
    /// falla; el detalle va al registro técnico.
    fn iniciar(&self, aviso: SyncSender<()>) -> bool;

    /// Quita el atajo y para su hilo. Sin atajo, no hace nada. No falla.
    fn detener(&self);
}

/// Avisos al frontend. No falla: si no se puede emitir, el adaptador lo
/// deja en stderr (el frontend igual puede leer `estado_sesion`).
pub trait Notificador {
    fn emitir(&self, evento: Evento);
}

/// Lista de juegos (en la app real, `games.json`).
///
/// `guardar` y `borrar` leen lo que hay antes de escribir: si está dañado (o
/// un juego no es válido) devuelven `DATOS_INVALIDOS` y no escriben nada.
pub trait RepoJuegos {
    /// Todos los juegos, ya validados. Error: `DATOS_INVALIDOS`.
    fn listar(&self) -> Result<Vec<Juego>, ErrorApp>;

    /// El juego con ese `id`, o `Ok(None)`. Error: `DATOS_INVALIDOS`.
    fn buscar(&self, id: &str) -> Result<Option<Juego>, ErrorApp> {
        Ok(self.listar()?.into_iter().find(|j| j.id == id))
    }

    /// Reemplaza el juego con el mismo `id` (en su posición) o, si no está,
    /// lo agrega al final. Errores: `DATOS_INVALIDOS`, `FALLO_GUARDAR`.
    fn guardar(&self, juego: &Juego) -> Result<(), ErrorApp>;

    /// Quita el juego con ese `id`.
    /// Errores: `JUEGO_NO_EXISTE`, `DATOS_INVALIDOS`, `FALLO_GUARDAR`.
    fn borrar(&self, id: &str) -> Result<(), ErrorApp>;
}

/// Diálogo para elegir archivos. No falla: si el diálogo no se puede abrir,
/// devuelve `None` y el detalle va al registro técnico. Uno a la vez: si ya
/// hay uno abierto (de cualquier tipo), devuelve `None`.
pub trait SelectorArchivos {
    /// Ruta completa del `.exe` elegido, o `None` si se cancela.
    fn elegir_exe(&self) -> Option<String>;

    /// Ruta completa de la imagen elegida (el filtro muestra PNG, JPG y
    /// WebP), o `None` si se cancela. Que sea una imagen válida lo revisa
    /// quien la use.
    fn elegir_imagen(&self) -> Option<String>;
}

/// Archivos de portada (en la app real, `<datos>/portadas/<id>.<ext>`).
///
/// Solo lee y escribe bytes: validar tipo y tamaño es cosa del caso de uso.
/// Las lecturas traen como mucho [`crate::dominio::MAX_PORTADA`] + 1 bytes, lo justo para
/// saber que un archivo se pasa sin cargarlo entero.
pub trait RepoPortadas {
    /// Bytes del archivo que eligió el usuario (ruta completa).
    /// Error: `IMAGEN_INVALIDA` si no existe o no se puede leer.
    fn leer_origen(&self, ruta: &str) -> Result<Vec<u8>, ErrorApp>;

    /// Escribe `bytes` en `portadas/<id>.<ext>` de forma atómica (si ya
    /// estaba, lo reemplaza). `id` tiene que cumplir
    /// [`crate::dominio::id_sirve_para_archivo`]. Error: `FALLO_GUARDAR`.
    fn guardar(&self, id: &str, tipo: TipoImagen, bytes: &[u8]) -> Result<(), ErrorApp>;

    /// Bytes de `ruta_relativa` dentro de la carpeta de datos, o `None` si
    /// no está, no se puede leer o la ruta no es segura
    /// ([`crate::dominio::ruta_relativa_segura`]).
    fn leer(&self, ruta_relativa: &str) -> Option<Vec<u8>>;

    /// Borra `portadas/<id>.png`, `.jpg` y `.webp`, menos la de `conservar`.
    /// No falla: lo que no se pueda borrar va al registro técnico.
    fn borrar(&self, id: &str, conservar: Option<TipoImagen>);
}

/// Abre el exe del juego (o su launcher). Es genérico: nada especial para
/// Steam ni para otro launcher.
pub trait Lanzador {
    /// ¿Existe `ruta_exe` como archivo? (para `EXE_NO_EXISTE`)
    fn existe(&self, ruta_exe: &str) -> bool;

    /// Abre `ruta_exe` con `argumentos` tal cual y **no** espera a que
    /// termine; no se queda con el proceso ni lo cierra.
    /// Error: `FALLO_ABRIR_JUEGO`.
    fn lanzar(&self, ruta_exe: &str, argumentos: &str) -> Result<(), ErrorApp>;
}

/// "Iniciar con Windows": la entrada en `HKCU\...\Run` (solo `HKCU`, nunca
/// `HKLM` ni admin). Lee también `StartupApproved\Run` para saber si el
/// usuario la apagó en el Administrador de tareas, pero **nunca la escribe**.
///
/// "La clave o el valor no existe" no es error (es `desactivado`); cualquier
/// otro fallo de lectura o escritura es `FALLO_INICIO`.
pub trait Inicio {
    /// Estado actual (`activado` / `desactivado` / `bloqueado`).
    /// Error: `FALLO_INICIO`.
    fn estado(&self) -> Result<EstadoInicio, ErrorApp>;

    /// `activo = true`: escribe (o reemplaza) la entrada de `Run` apuntando a
    /// este `.exe` con `--minimized`; si el comando pasa de 260 caracteres, no
    /// escribe nada y da `FALLO_INICIO`. `activo = false`: borra la entrada
    /// (borrar sin entrada no es error). Nunca toca `StartupApproved`.
    /// Error: `FALLO_INICIO`.
    fn poner(&self, activo: bool) -> Result<(), ErrorApp>;
}

/// Lee la instalación de Steam. **Solo lee**: nunca escribe en la carpeta de
/// Steam ni toca el registro más allá de leer dónde está Steam.
pub trait Steam {
    /// Todas las bibliotecas, solo juegos instalados, sin repetidos y por
    /// nombre. Sin Steam (o con `SteamPath` pero sin `steam.exe`): estado
    /// `sin_steam`, `ruta_steam` `null` y lista vacía, sin error. Con Steam y
    /// sin juegos: estado `ok` y lista vacía. Si no se puede listar la
    /// biblioteca principal: `FALLO_STEAM`.
    fn biblioteca(&self) -> Result<BibliotecaSteam, ErrorApp>;

    /// Bytes de la mejor portada de `appid` (como mucho
    /// [`crate::dominio::MAX_PORTADA`] + 1), ya elegida entre las variantes y
    /// comprobada como imagen válida. `None` si no hay ninguna que sirva. No
    /// escribe nada en la carpeta de Steam.
    fn portada(&self, appid: &str) -> Option<Vec<u8>>;

    /// Nombres de `.exe` de la carpeta del juego `appid`, para vigilarlo sin
    /// que el usuario escriba el proceso. `carpeta_steam` es la carpeta del
    /// `steam.exe` que se va a lanzar (la busca ahí primero; el registro es el
    /// respaldo). Ya vienen sin ayudantes (instaladores, reportes de error,
    /// anti-cheat). Error: `FALLO_STEAM` si no se encuentra la carpeta o no
    /// queda ningún `.exe` útil (p. ej. el juego ya no está instalado).
    fn exes_de_juego(&self, carpeta_steam: &str, appid: &str) -> Result<Vec<String>, ErrorApp>;
}

/// Lista las ventanas abiertas, para el botón "Detectar".
pub trait Ventanas {
    /// Ventanas visibles con título, sin ResLaunch, ordenadas por título y sin
    /// repetidas. No falla: si algo rompe, lista vacía (o parcial) y el detalle
    /// al registro técnico. Nunca escribe los títulos en el registro.
    fn listar(&self) -> Vec<Ventana>;
}

/// Controla la ventana principal y su WebView: la crea cuando hace falta y la
/// destruye cuando sobra (en la bandeja no hay ventana ni WebView).
///
/// Todas las órdenes que crean o destruyen **encolan y vuelven enseguida**: el
/// WebView2 se arma en un hilo aparte (crearlo desde un comando síncrono o un
/// manejador de eventos se traba en Windows) y las órdenes se serializan para
/// que nunca haya dos ventanas a la vez. Ninguna toma el turno de
/// `ControlSesion`.
pub trait ControlVentana {
    /// Crea la ventana si no hay, o la muestra y enfoca si ya está (clic de la
    /// bandeja, ítem "Mostrar", 2.ª copia). Cancela una espera de "ocultar al
    /// perder el foco" y una destrucción aplazada por un diálogo.
    fn crear_o_mostrar(&self);

    /// Como [`Self::crear_o_mostrar`], pero en el arranque: si no se puede
    /// crear la ventana y tampoco hay bandeja, la app se cierra (no quedar viva
    /// sin ninguna interfaz).
    fn crear_al_arrancar(&self);

    /// La X de la ventana. Devuelve `true` si hay que cerrar la app (la X sin
    /// sesión de juego); `false` si la ventana se mantuvo o se mandó a la
    /// bandeja (con sesión de juego: a la bandeja si hay, si no se mantiene).
    fn cerrar(&self, es_sesion_juego: bool) -> bool;

    /// Al detectar el juego (se llama con el turno tomado, una vez por
    /// partida): si la ventana no tiene el foco, la destruye; si lo tiene,
    /// espera a que lo pierda. Sin bandeja, no hace nada.
    fn al_detectar_juego(&self);

    /// Aviso del foco de la ventana (`true` lo ganó, `false` lo perdió).
    /// `es_juego` dice si la sesión de ahora es de un juego. Al perder el foco,
    /// si había una espera pendiente y sigue habiendo juego, la destruye (si la
    /// sesión ya terminó, la deja abierta mostrando la restauración).
    fn foco(&self, tiene: bool, es_juego: bool);

    /// Empezó una sesión de juego (`jugar`): apaga una espera de ocultar que
    /// hubiera quedado de la partida anterior.
    fn sesion_iniciada(&self);

    /// Terminó la sesión de juego (se cerró, `detener`, atajo…): apaga la
    /// espera de ocultar, para que no quede armada para la próxima partida.
    fn sesion_terminada(&self);

    /// `HWND` actual de la ventana `main` (como `isize`), para que el diálogo
    /// de archivos sea modal sobre ella. `None` si no hay ventana.
    fn hwnd(&self) -> Option<isize>;

    /// El selector avisa que abrió (`true`) o cerró (`false`) un diálogo:
    /// mientras hay uno abierto, la ventana no se destruye.
    fn dialogo(&self, abierto: bool);

    /// Fija si la bandeja se creó (se llama una vez al arrancar). Mientras sea
    /// `false`, la ventana no se destruye nunca (ni con la X, ni al detectar el
    /// juego).
    fn marcar_bandeja(&self, ok: bool);
}

/// Mira los procesos del sistema. Solo mira: no abre, no lee ni cierra nada.
/// Los nombres se comparan sin importar mayúsculas
/// ([`crate::dominio::mismo_proceso`]).
pub trait Vigilante {
    /// Busca el primer proceso con ese nombre. Igual que en [`Self::foto`],
    /// `None` **nunca** significa "no está": significa que no se pudo leer la
    /// lista de procesos (una foto parcial o vacía cuenta como fallo). Así el
    /// camino por nombre distingue "no está" de "no se pudo leer".
    /// - `None` → la lista falló (no se sabe).
    /// - `Some(None)` → se leyó bien y el proceso no está.
    /// - `Some(Some(pid))` → se leyó bien y está con ese `pid`.
    fn buscar(&self, nombre: &str) -> Option<Option<u32>>;

    /// ¿Sigue vivo `pid` con ese `nombre`? (si el pid se reutilizó para otro
    /// proceso, no cuenta). Como en [`Self::buscar`], un fallo de la lista se
    /// distingue de "murió".
    /// - `None` → la lista falló (no se sabe).
    /// - `Some(false)` → se leyó bien y el proceso murió.
    /// - `Some(true)` → se leyó bien y sigue vivo.
    fn sigue_vivo(&self, pid: u32, nombre: &str) -> Option<bool>;

    /// Solo para el registro técnico (stderr) cuando `nombre` no apareció:
    /// p. ej. cuántos procesos había y cuáles se parecen. No cambia nada.
    fn diagnostico(&self, _nombre: &str) -> String {
        String::new()
    }

    /// Foto de procesos `(pid, nombre.exe)`, para la vigilancia por carpeta.
    /// `None` si la foto falló (**nunca** una lista vacía por un fallo: durante
    /// el juego eso se toma como "sigue abierto"). Sin implementación por
    /// defecto a propósito, para que ningún adaptador esconda el error.
    fn foto(&self) -> Option<Vec<(u32, String)>>;
}
