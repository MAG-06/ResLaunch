//! "Iniciar con Windows": tipos y lógica pura, sin tocar el registro.
//!
//! El adaptador (real de Windows o simulado) lee y escribe el registro; aquí
//! solo viven el estado que ve el frontend y las funciones puras que deciden,
//! a partir de lo leído, qué estado corresponde. Nada de esto sabe de WinAPI.

use serde::{Deserialize, Serialize};

use super::ErrorApp;

/// Nombre del valor de inicio, igual en `Run` y en `StartupApproved\Run`.
pub const NOMBRE_ENTRADA: &str = "ResLaunch";

/// Argumento con el que arranca oculto (solo bandeja). La entrada de `Run`
/// tiene que llevarlo para contar como nuestra.
pub const ARG_MINIMIZADO: &str = "--minimized";

/// Máximo que Windows documenta para el comando de `Run`, en **unidades
/// UTF-16**. Si se pasa, no se escribe nada (`FALLO_INICIO`).
const MAX_COMANDO_RUN: usize = 260;

/// Respuesta de `estado_inicio` y `poner_inicio`. Se serializa como
/// `{ "estado": "activado" | "desactivado" | "bloqueado" }` (el contrato).
///
/// - `activado`: la entrada apunta a este `.exe` con `--minimized` y Windows
///   no la tiene apagada.
/// - `desactivado`: no hay entrada nuestra (o apunta a otro `.exe`, o le falta
///   `--minimized`, o el valor no es texto).
/// - `bloqueado`: la entrada es nuestra, pero el usuario la apagó en el
///   Administrador de tareas (`StartupApproved`). La app no lo toca.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoInicio {
    pub estado: String,
}

impl EstadoInicio {
    pub const ACTIVADO: &'static str = "activado";
    pub const DESACTIVADO: &'static str = "desactivado";
    pub const BLOQUEADO: &'static str = "bloqueado";

    pub fn activado() -> Self {
        Self {
            estado: Self::ACTIVADO.to_string(),
        }
    }

    pub fn desactivado() -> Self {
        Self {
            estado: Self::DESACTIVADO.to_string(),
        }
    }

    pub fn bloqueado() -> Self {
        Self {
            estado: Self::BLOQUEADO.to_string(),
        }
    }
}

/// Lo que dice `StartupApproved\Run` sobre nuestra entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aprobacion {
    /// Primer byte par: encendida.
    Habilitada,
    /// Primer byte impar: apagada en el Administrador de tareas.
    Apagada,
    /// Vacía o con un formato que no entendemos: se trata como no apagada.
    Desconocida,
}

impl Aprobacion {
    /// Solo `Apagada` bloquea. Ante la duda (`Desconocida`), no bloquea: así
    /// el interruptor de la app sigue usable.
    pub fn apagada(self) -> bool {
        matches!(self, Aprobacion::Apagada)
    }
}

/// Interpreta los bytes `REG_BINARY` de `StartupApproved\Run`.
///
/// Microsoft no documenta el formato. La regla estable es el **bit 0 del
/// primer byte**: impar = apagada, par = habilitada. No se exigen 12 bytes
/// (con 1 basta). Vacío = desconocido.
pub fn aprobacion_de_bytes(bytes: &[u8]) -> Aprobacion {
    match bytes.first() {
        Some(primero) if primero & 1 == 1 => Aprobacion::Apagada,
        Some(_) => Aprobacion::Habilitada,
        None => Aprobacion::Desconocida,
    }
}

/// El valor que va en `Run`: la ruta entre comillas + ` --minimized`. Las
/// comillas hacen que una ruta con espacios se lea como un solo argumento.
pub fn comando_run(ruta_exe: &str) -> String {
    format!("\"{ruta_exe}\" {ARG_MINIMIZADO}")
}

/// `true` si el comando no pasa de `MAX_COMANDO_RUN` **unidades UTF-16** (el
/// registro de Windows guarda cadenas en UTF-16; el límite se mide ahí, no en
/// bytes ni en caracteres Unicode: un carácter fuera del BMP cuenta como dos).
pub fn comando_run_cabe(comando: &str) -> bool {
    comando.encode_utf16().count() <= MAX_COMANDO_RUN
}

/// Parte un comando de `Run` en (ruta del `.exe`, resto de argumentos).
///
/// Si empieza con comillas, el `.exe` es lo que va hasta la siguiente comilla;
/// si no, es el primer token hasta un espacio.
fn partes_comando(comando: &str) -> (&str, &str) {
    let comando = comando.trim();
    if let Some(resto) = comando.strip_prefix('"') {
        match resto.find('"') {
            Some(fin) => (&resto[..fin], resto[fin + 1..].trim_start()),
            None => (resto, ""),
        }
    } else {
        match comando.find(char::is_whitespace) {
            Some(pos) => (&comando[..pos], comando[pos..].trim_start()),
            None => (comando, ""),
        }
    }
}

/// Normaliza una ruta de `.exe` para compararla: quita el prefijo extendido
/// `\\?\` y pasa a minúsculas. No exige que el archivo exista.
fn ruta_normalizada(ruta: &str) -> String {
    ruta.strip_prefix(r"\\?\").unwrap_or(ruta).to_lowercase()
}

/// Compara dos rutas de `.exe` sin distinguir mayúsculas y sin el prefijo
/// `\\?\`.
fn misma_ruta(a: &str, b: &str) -> bool {
    ruta_normalizada(a) == ruta_normalizada(b)
}

/// ¿El comando de `Run` apunta a `ruta_exe` (este `.exe`) y lleva
/// `--minimized`? Si apunta a otro `.exe`, o le falta el argumento, no es
/// nuestra.
pub fn es_nuestra_entrada(comando: &str, ruta_exe: &str) -> bool {
    let (exe, args) = partes_comando(comando);
    misma_ruta(exe, ruta_exe) && args.split_whitespace().any(|t| t == ARG_MINIMIZADO)
}

/// Estado de la tarea de inicio del **paquete** (WinRT `StartupTaskState`),
/// ya traducido al dominio. El adaptador empaquetado mapea el valor WinRT a
/// esto; un valor que no reconoce lo pasa como `None` (→ `FALLO_INICIO`).
///
/// Es el otro camino para "iniciar con Windows": la versión normal usa `Run`
/// (ver [`derivar_estado`]); la empaquetada usa la tarea de inicio y **nunca**
/// toca `Run` ni `StartupApproved`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoTarea {
    /// Encendida por el usuario.
    Habilitada,
    /// Encendida y forzada por política (no se puede apagar).
    HabilitadaPorPolitica,
    /// Apagada (se puede volver a encender).
    Deshabilitada,
    /// Apagada por el usuario en el Administrador de tareas.
    DeshabilitadaPorUsuario,
    /// Apagada por política (no se puede encender).
    DeshabilitadaPorPolitica,
}

/// Traduce el estado de la tarea de inicio al estado del contrato
/// (`activado` / `desactivado` / `bloqueado`). `None` = el adaptador leyó un
/// valor WinRT que no reconoce → `FALLO_INICIO` (ya lo registró el adaptador,
/// que tiene el valor crudo).
///
/// - `Habilitada` / `HabilitadaPorPolitica` → `activado`.
/// - `Deshabilitada` → `desactivado` (el interruptor la puede volver a
///   encender).
/// - `DeshabilitadaPorUsuario` / `DeshabilitadaPorPolitica` → `bloqueado`
///   (la app no la puede encender; el usuario o la política mandan).
pub fn estado_inicio_de_tarea(tarea: Option<EstadoTarea>) -> Result<EstadoInicio, ErrorApp> {
    match tarea {
        Some(EstadoTarea::Habilitada | EstadoTarea::HabilitadaPorPolitica) => {
            Ok(EstadoInicio::activado())
        }
        Some(EstadoTarea::Deshabilitada) => Ok(EstadoInicio::desactivado()),
        Some(EstadoTarea::DeshabilitadaPorUsuario | EstadoTarea::DeshabilitadaPorPolitica) => {
            Ok(EstadoInicio::bloqueado())
        }
        None => Err(ErrorApp::fallo_inicio()),
    }
}

/// Deriva el estado a partir de si la entrada es nuestra y si está apagada.
pub fn derivar_estado(es_nuestra: bool, apagada: bool) -> EstadoInicio {
    if !es_nuestra {
        EstadoInicio::desactivado()
    } else if apagada {
        EstadoInicio::bloqueado()
    } else {
        EstadoInicio::activado()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializa_como_el_contrato() {
        for (estado, texto) in [
            (EstadoInicio::activado(), "activado"),
            (EstadoInicio::desactivado(), "desactivado"),
            (EstadoInicio::bloqueado(), "bloqueado"),
        ] {
            assert_eq!(
                serde_json::to_value(&estado).unwrap(),
                serde_json::json!({ "estado": texto })
            );
        }
    }

    #[test]
    fn comando_run_pone_comillas_y_el_argumento() {
        assert_eq!(
            comando_run(r"C:\Program Files\Res Launch\reslaunch.exe"),
            r#""C:\Program Files\Res Launch\reslaunch.exe" --minimized"#
        );
    }

    #[test]
    fn el_comando_de_260_cabe_y_el_de_261_no() {
        // El comando es: comillas + ruta + comilla + espacio + "--minimized".
        // Para una ruta de N: total = N + 14 unidades UTF-16.
        let ruta_246 = "c".repeat(246);
        let de_260 = comando_run(&ruta_246);
        assert_eq!(de_260.encode_utf16().count(), 260);
        assert!(comando_run_cabe(&de_260));

        let ruta_247 = "c".repeat(247);
        let de_261 = comando_run(&ruta_247);
        assert_eq!(de_261.encode_utf16().count(), 261);
        assert!(!comando_run_cabe(&de_261));
    }

    #[test]
    fn el_limite_se_mide_en_unidades_utf16_no_en_caracteres() {
        // Un emoji fuera del BMP es 1 carácter pero 2 unidades UTF-16. Con 124
        // emojis: comando = 124*2 + 14 = 262 unidades (no cabe), aunque solo
        // sean 124 + 14 = 138 caracteres.
        let ruta = "😀".repeat(124);
        let comando = comando_run(&ruta);
        assert_eq!(comando.chars().count(), 138);
        assert_eq!(comando.encode_utf16().count(), 262);
        assert!(!comando_run_cabe(&comando), "se mide en UTF-16");
    }

    #[test]
    fn misma_ruta_ignora_mayusculas_y_el_prefijo_extendido() {
        assert!(misma_ruta(
            r"C:\Juegos\ResLaunch.exe",
            r"c:\juegos\reslaunch.EXE"
        ));
        assert!(misma_ruta(
            r"\\?\C:\Juegos\ResLaunch.exe",
            r"C:\Juegos\ResLaunch.exe"
        ));
        assert!(!misma_ruta(r"C:\a\ResLaunch.exe", r"C:\b\ResLaunch.exe"));
    }

    #[test]
    fn partes_comando_con_comillas_y_sin_comillas() {
        assert_eq!(
            partes_comando(r#""C:\Res Launch\app.exe" --minimized"#),
            (r"C:\Res Launch\app.exe", "--minimized")
        );
        assert_eq!(
            partes_comando(r"C:\app.exe --minimized"),
            (r"C:\app.exe", "--minimized")
        );
        assert_eq!(partes_comando(r"C:\app.exe"), (r"C:\app.exe", ""));
        // Comillas sin cerrar: todo el resto es el exe, sin argumentos.
        assert_eq!(partes_comando(r#""C:\app.exe"#), (r"C:\app.exe", ""));
    }

    #[test]
    fn es_nuestra_entrada_exige_este_exe_y_el_argumento() {
        let exe = r"C:\Juegos\ResLaunch.exe";

        // Este exe con --minimized (con comillas y mayúsculas distintas).
        assert!(es_nuestra_entrada(
            r#""c:\juegos\reslaunch.exe" --minimized"#,
            exe
        ));
        // Este exe pero sin --minimized → no es nuestra.
        assert!(!es_nuestra_entrada(r#""C:\Juegos\ResLaunch.exe""#, exe));
        // Otro exe, aunque lleve --minimized → no es nuestra.
        assert!(!es_nuestra_entrada(
            r#""C:\Otro\ResLaunch.exe" --minimized"#,
            exe
        ));
        // Un argumento que solo empieza por --minimized no cuenta.
        assert!(!es_nuestra_entrada(
            r#""C:\Juegos\ResLaunch.exe" --minimizedo"#,
            exe
        ));
    }

    #[test]
    fn aprobacion_mira_el_bit_0_del_primer_byte() {
        // Habilitada: par.
        assert_eq!(aprobacion_de_bytes(&[0x02]), Aprobacion::Habilitada);
        assert_eq!(
            aprobacion_de_bytes(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Aprobacion::Habilitada
        );
        // Apagada: impar, aun con menos de 12 bytes.
        assert_eq!(aprobacion_de_bytes(&[0x03]), Aprobacion::Apagada);
        assert_eq!(aprobacion_de_bytes(&[0x07, 0x00]), Aprobacion::Apagada);
        // Vacía: desconocida.
        assert_eq!(aprobacion_de_bytes(&[]), Aprobacion::Desconocida);

        assert!(Aprobacion::Apagada.apagada());
        assert!(!Aprobacion::Habilitada.apagada());
        assert!(
            !Aprobacion::Desconocida.apagada(),
            "ante la duda, no bloquea"
        );
    }

    #[test]
    fn derivar_los_tres_estados() {
        assert_eq!(derivar_estado(false, false), EstadoInicio::desactivado());
        assert_eq!(derivar_estado(false, true), EstadoInicio::desactivado());
        assert_eq!(derivar_estado(true, false), EstadoInicio::activado());
        assert_eq!(derivar_estado(true, true), EstadoInicio::bloqueado());
    }

    #[test]
    fn estado_de_tarea_cubre_los_cinco_estados_y_el_desconocido() {
        use EstadoTarea::*;
        assert_eq!(
            estado_inicio_de_tarea(Some(Habilitada)),
            Ok(EstadoInicio::activado())
        );
        assert_eq!(
            estado_inicio_de_tarea(Some(HabilitadaPorPolitica)),
            Ok(EstadoInicio::activado())
        );
        assert_eq!(
            estado_inicio_de_tarea(Some(Deshabilitada)),
            Ok(EstadoInicio::desactivado())
        );
        assert_eq!(
            estado_inicio_de_tarea(Some(DeshabilitadaPorUsuario)),
            Ok(EstadoInicio::bloqueado())
        );
        assert_eq!(
            estado_inicio_de_tarea(Some(DeshabilitadaPorPolitica)),
            Ok(EstadoInicio::bloqueado())
        );
        // Un valor WinRT que no reconocemos → FALLO_INICIO.
        assert_eq!(estado_inicio_de_tarea(None), Err(ErrorApp::fallo_inicio()));
    }
}
