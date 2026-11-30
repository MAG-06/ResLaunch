//! Registro técnico a stderr que **nunca bloquea** a quien escribe.
//!
//! Si la consola de Windows está en modo "Seleccionar" (QuickEdit), escribir
//! en stderr se queda esperando hasta que se suelte la selección. Con
//! `eprintln!` directo, eso podía trabar el turno de `ControlSesion` (y con él
//! `detener`, la vigilancia o restaurar).
//!
//! Por eso todo el backend usa `registrar!(...)`: la línea va a una cola
//! acotada (`sync_channel` + `try_send`) y la escribe un hilo aparte. Si la
//! cola se llena (consola trabada mucho tiempo), las líneas nuevas se
//! descartan, se cuentan y se avisa cuando se vuelve a escribir. Las líneas
//! salen en el mismo orden en que se registraron.
//!
//! Solo afecta a stderr: los eventos del contrato van por Tauri y no cambian.

use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread;

/// Cuántas líneas pueden esperar en la cola.
#[cfg_attr(test, allow(dead_code))]
const CAPACIDAD: usize = 1024;

/// `registrar!("[modulo] texto {x}")`: como `eprintln!`, pero sin bloquear.
macro_rules! registrar {
    ($($arg:tt)*) => {
        $crate::registro::registrar(format!($($arg)*))
    };
}

/// Cola + hilo escritor.
pub struct Registro {
    cola: SyncSender<String>,
    perdidas: Arc<AtomicU64>,
}

impl Registro {
    /// Arranca el hilo que escribe en `salida`.
    pub fn nuevo<W: Write + Send + 'static>(capacidad: usize, mut salida: W) -> Self {
        let (cola, recibir) = mpsc::sync_channel::<String>(capacidad);
        let perdidas = Arc::new(AtomicU64::new(0));
        let perdidas_hilo = perdidas.clone();
        let creado = thread::Builder::new()
            .name("reslaunch-registro".into())
            .spawn(move || {
                for linea in recibir {
                    let n = perdidas_hilo.swap(0, Ordering::Relaxed);
                    if n > 0 {
                        let _ = writeln!(
                            salida,
                            "[registro] se perdieron {n} líneas (consola trabada)"
                        );
                    }
                    let _ = writeln!(salida, "{linea}");
                    let _ = salida.flush();
                }
            });
        if let Err(error) = creado {
            // Sin hilo, las líneas se van a perder (la cola se llena y se
            // descarta). Nunca se bloquea.
            let _ = writeln!(io::stderr(), "[registro] no se pudo crear el hilo: {error}");
        }
        Self { cola, perdidas }
    }

    /// Encola la línea. Nunca espera: si la cola está llena, se descarta.
    pub fn escribir(&self, linea: String) {
        match self.cola.try_send(linea) {
            Ok(()) => {}
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                self.perdidas.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Registro global a stderr (se crea con la primera línea).
#[cfg(not(test))]
pub fn registrar(linea: String) {
    use std::sync::OnceLock;

    static GLOBAL: OnceLock<Registro> = OnceLock::new();
    GLOBAL
        .get_or_init(|| Registro::nuevo(CAPACIDAD, io::stderr()))
        .escribir(linea);
}

/// En los tests: se guarda en memoria (para poder revisarlo) y se escribe
/// con `eprintln!` para que el harness lo capture como siempre.
#[cfg(test)]
pub fn registrar(linea: String) {
    eprintln!("{linea}");
    pruebas::lineas()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(linea);
}

#[cfg(test)]
pub mod pruebas {
    use std::sync::{Mutex, OnceLock};

    pub(super) fn lineas() -> &'static Mutex<Vec<String>> {
        static LINEAS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
        LINEAS.get_or_init(Mutex::default)
    }

    /// Líneas registradas (por cualquier test) que contienen `texto`. Los
    /// tests usan un texto propio (p. ej. un nombre de proceso único).
    pub fn que_contienen(texto: &str) -> Vec<String> {
        lineas()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|l| l.contains(texto))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;

    /// Salida que se queda trabada (como la consola en "Seleccionar") hasta
    /// que se le manda una señal, y guarda lo que se escribió.
    struct SalidaTrabada {
        soltar: Receiver<()>,
        suelta: bool,
        escrito: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for SalidaTrabada {
        fn write(&mut self, datos: &[u8]) -> io::Result<usize> {
            if !self.suelta {
                let _ = self.soltar.recv();
                self.suelta = true;
            }
            self.escrito.lock().unwrap().extend_from_slice(datos);
            Ok(datos.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn trabada() -> (Sender<()>, Arc<Mutex<Vec<u8>>>, SalidaTrabada) {
        let (soltar_tx, soltar) = channel();
        let escrito = Arc::new(Mutex::new(Vec::new()));
        let salida = SalidaTrabada {
            soltar,
            suelta: false,
            escrito: escrito.clone(),
        };
        (soltar_tx, escrito, salida)
    }

    fn esperar_texto(escrito: &Mutex<Vec<u8>>, texto: &str) -> String {
        let limite = Instant::now() + Duration::from_secs(5);
        loop {
            let actual = String::from_utf8(escrito.lock().unwrap().clone()).unwrap();
            if actual.contains(texto) || Instant::now() > limite {
                return actual;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn con_la_salida_trabada_escribir_no_bloquea_y_descarta_lo_que_no_entra() {
        let (soltar, escrito, salida) = trabada();
        let registro = Registro::nuevo(4, salida);

        let inicio = Instant::now();
        for n in 0..100 {
            registro.escribir(format!("linea {n}"));
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(1),
            "100 líneas con la consola trabada no esperan"
        );

        soltar.send(()).unwrap();
        let texto = esperar_texto(&escrito, "se perdieron");
        assert!(texto.contains("se perdieron"), "{texto}");
        // Ya se liberó lugar en la cola: lo nuevo entra.
        registro.escribir("despues".into());
        let texto = esperar_texto(&escrito, "despues");

        assert!(texto.contains("linea 0\n"), "{texto}");
        assert!(texto.ends_with("despues\n"), "{texto}");
        // Las que entraron salen en orden.
        let numeros: Vec<u32> = texto
            .lines()
            .filter_map(|l| l.strip_prefix("linea "))
            .map(|n| n.parse().unwrap())
            .collect();
        assert!(numeros.windows(2).all(|par| par[0] < par[1]), "{numeros:?}");
    }

    #[test]
    fn sin_trabas_escribe_todo_en_orden() {
        let (soltar, escrito, salida) = trabada();
        soltar.send(()).unwrap();
        let registro = Registro::nuevo(64, salida);
        for n in 0..10 {
            registro.escribir(format!("l{n}"));
        }
        let texto = esperar_texto(&escrito, "l9");
        assert_eq!(
            texto,
            (0..10).map(|n| format!("l{n}\n")).collect::<String>()
        );
    }
}
