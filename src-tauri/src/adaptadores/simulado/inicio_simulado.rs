//! `InicioWindows` en memoria: imita el registro real sin tocar Windows.
//!
//! Guarda las dos "claves" que importan —la entrada de `Run` y la de
//! `StartupApproved\Run`— y aplica las mismas funciones puras del dominio que
//! el adaptador real. Así los tests cubren toda la lógica de decisión sin
//! llamar a la WinAPI. Se le puede forzar fallo de lectura y de escritura, y
//! fijar la ruta de "este `.exe`".

use std::sync::Mutex;

use super::bloquear;
use crate::dominio::{
    Aprobacion, ErrorApp, EstadoInicio, aprobacion_de_bytes, comando_run, comando_run_cabe,
    derivar_estado, es_nuestra_entrada,
};
use crate::puertos::Inicio;

/// Qué hay en el valor `ResLaunch` de `Run`.
#[derive(Clone, Default)]
enum EntradaRun {
    /// No existe la entrada.
    #[default]
    Ausente,
    /// Un comando de texto (`REG_SZ`), como lo escribiría Windows.
    Texto(String),
    /// Existe pero no es texto (p. ej. `REG_DWORD`): cuenta como no nuestra.
    NoTexto,
}

/// Qué hay en el valor `ResLaunch` de `StartupApproved\Run`.
#[derive(Clone, Default)]
enum EntradaAprobacion {
    /// No existe: Windows la trata como habilitada.
    #[default]
    Ausente,
    /// `REG_BINARY` con estos bytes.
    Binaria(Vec<u8>),
    /// Existe pero no es binaria: formato desconocido.
    NoBinaria,
}

struct Estado {
    exe: String,
    run: EntradaRun,
    aprobacion: EntradaAprobacion,
    fallo_lectura: bool,
    fallo_escritura: bool,
}

impl Default for Estado {
    fn default() -> Self {
        Self {
            exe: RUTA_EXE_DEMO.to_string(),
            run: EntradaRun::default(),
            aprobacion: EntradaAprobacion::default(),
            fallo_lectura: false,
            fallo_escritura: false,
        }
    }
}

/// Ruta de "este `.exe`" por defecto (con espacios, para ejercitar las
/// comillas). Los tests pueden cambiarla con [`InicioSimulado::con_exe`].
pub const RUTA_EXE_DEMO: &str = r"C:\Program Files\ResLaunch\reslaunch.exe";

/// `InicioWindows` falso. Por defecto: entrada ausente → `desactivado`.
#[derive(Default)]
pub struct InicioSimulado {
    estado: Mutex<Estado>,
}

impl InicioSimulado {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fija la ruta de "este `.exe`".
    pub fn con_exe(self, ruta: &str) -> Self {
        bloquear(&self.estado).exe = ruta.to_string();
        self
    }

    /// Pone un comando de texto en `Run` (como si otra fuente lo escribiera).
    pub fn poner_run_texto(&self, comando: &str) {
        bloquear(&self.estado).run = EntradaRun::Texto(comando.to_string());
    }

    /// Pone en `Run` un valor que no es texto.
    pub fn poner_run_no_texto(&self) {
        bloquear(&self.estado).run = EntradaRun::NoTexto;
    }

    /// Pone los bytes de `StartupApproved\Run`.
    pub fn poner_aprobacion(&self, bytes: &[u8]) {
        bloquear(&self.estado).aprobacion = EntradaAprobacion::Binaria(bytes.to_vec());
    }

    /// Pone en `StartupApproved\Run` un valor que no es binario.
    pub fn poner_aprobacion_no_binaria(&self) {
        bloquear(&self.estado).aprobacion = EntradaAprobacion::NoBinaria;
    }

    /// Con `true`, `estado` da `FALLO_INICIO` (fallo de lectura real).
    pub fn forzar_fallo_lectura(&self, fallar: bool) {
        bloquear(&self.estado).fallo_lectura = fallar;
    }

    /// Con `true`, `poner` da `FALLO_INICIO` (fallo de escritura real).
    pub fn forzar_fallo_escritura(&self, fallar: bool) {
        bloquear(&self.estado).fallo_escritura = fallar;
    }

    /// El comando que hay ahora en `Run`, o `None` si no es texto o no está.
    /// Para que los tests comprueben que `poner` nunca tocó `StartupApproved`.
    pub fn run_texto(&self) -> Option<String> {
        match &bloquear(&self.estado).run {
            EntradaRun::Texto(comando) => Some(comando.clone()),
            _ => None,
        }
    }

    /// Los bytes de `StartupApproved\Run`, o `None`. Para comprobar que
    /// `poner` no los cambió.
    pub fn aprobacion_bytes(&self) -> Option<Vec<u8>> {
        match &bloquear(&self.estado).aprobacion {
            EntradaAprobacion::Binaria(bytes) => Some(bytes.clone()),
            _ => None,
        }
    }
}

impl Inicio for InicioSimulado {
    fn estado(&self) -> Result<EstadoInicio, ErrorApp> {
        let estado = bloquear(&self.estado);
        if estado.fallo_lectura {
            registrar!("[inicio] (simulado) fallo de lectura forzado");
            return Err(ErrorApp::fallo_inicio());
        }

        let es_nuestra = match &estado.run {
            EntradaRun::Ausente => false,
            EntradaRun::NoTexto => {
                registrar!("[inicio] (simulado) la entrada de Run no es texto");
                false
            }
            EntradaRun::Texto(comando) => es_nuestra_entrada(comando, &estado.exe),
        };

        let aprobacion = match &estado.aprobacion {
            EntradaAprobacion::Ausente => Aprobacion::Habilitada,
            EntradaAprobacion::NoBinaria => Aprobacion::Desconocida,
            EntradaAprobacion::Binaria(bytes) => aprobacion_de_bytes(bytes),
        };
        if aprobacion == Aprobacion::Desconocida {
            registrar!(
                "[inicio] (simulado) StartupApproved con formato desconocido: no se bloquea"
            );
        }

        Ok(derivar_estado(es_nuestra, aprobacion.apagada()))
    }

    fn poner(&self, activo: bool) -> Result<(), ErrorApp> {
        let mut estado = bloquear(&self.estado);
        if estado.fallo_escritura {
            registrar!("[inicio] (simulado) fallo de escritura forzado");
            return Err(ErrorApp::fallo_inicio());
        }

        if activo {
            let comando = comando_run(&estado.exe);
            if !comando_run_cabe(&comando) {
                registrar!(
                    "[inicio] (simulado) el comando pasa de 260 caracteres ({}): no se escribe",
                    comando.chars().count()
                );
                return Err(ErrorApp::fallo_inicio());
            }
            estado.run = EntradaRun::Texto(comando);
        } else {
            // Borrar sin entrada no es error.
            estado.run = EntradaRun::Ausente;
        }
        Ok(())
    }
}
