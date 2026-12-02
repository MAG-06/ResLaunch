//! `SelectorArchivos` con el diálogo "Abrir" de Windows (`IFileOpenDialog`).
//!
//! - Corre en un **hilo propio** que inicia COM como STA y lo cierra al
//!   terminar; quien llama espera con `join`. Así no se toca el COM del hilo
//!   de la ventana (WebView2) ni se deja un hilo del runtime marcado como STA.
//! - Con `padre`, el diálogo es modal sobre esa ventana: la deja
//!   deshabilitada mientras está abierto (no se puede hacer clic detrás ni
//!   abrir un segundo diálogo). El dueño vive en otro hilo; Windows une sus
//!   colas de entrada mientras tanto. Sin `padre`, se abre suelto.
//! - Uno a la vez, entre `elegir_exe` y `elegir_imagen`: si ya hay un
//!   diálogo abierto (p. ej. una segunda llamada desde otra ventana que el
//!   modal no bloquea), la nueva devuelve `None`.
//! - Filtro "Programas (*.exe)" o "Imágenes (PNG, JPG, WebP)"; el archivo
//!   tiene que existir. El filtro solo ayuda: quien use la ruta la valida.
//! - Cancelar → `None` sin registro. Cualquier otro fallo → `None` y el
//!   detalle al registro.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FileOpenDialog,
    IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, PCWSTR, w};

use crate::puertos::SelectorArchivos;

/// Qué muestra el diálogo.
struct Filtro {
    nombre: PCWSTR,
    patron: PCWSTR,
    titulo: PCWSTR,
}

// SAFETY: solo apunta a cadenas `w!` estáticas e inmutables; se puede
// leer desde cualquier hilo.
unsafe impl Sync for Filtro {}

static FILTRO_EXE: Filtro = Filtro {
    nombre: w!("Programas (*.exe)"),
    patron: w!("*.exe"),
    titulo: w!("Elegir el ejecutable del juego"),
};

static FILTRO_IMAGEN: Filtro = Filtro {
    nombre: w!("Imágenes (*.png, *.jpg, *.jpeg, *.webp)"),
    patron: w!("*.png;*.jpg;*.jpeg;*.webp"),
    titulo: w!("Elegir la portada del juego"),
};

pub struct SelectorArchivosWindows {
    /// `HWND` de la ventana dueña como número (`HWND` no es `Send`).
    padre: Option<isize>,
    abierto: UnoALaVez,
}

impl SelectorArchivosWindows {
    /// `padre`: el `HWND` de la ventana principal (como `isize`), o `None`
    /// para abrir el diálogo sin dueño.
    pub fn new(padre: Option<isize>) -> Self {
        Self {
            padre,
            abierto: UnoALaVez::default(),
        }
    }
}

impl SelectorArchivos for SelectorArchivosWindows {
    fn elegir_exe(&self) -> Option<String> {
        self.elegir(&FILTRO_EXE)
    }

    fn elegir_imagen(&self) -> Option<String> {
        self.elegir(&FILTRO_IMAGEN)
    }
}

impl SelectorArchivosWindows {
    fn elegir(&self, filtro: &'static Filtro) -> Option<String> {
        let Some(_abierto) = self.abierto.tomar() else {
            registrar!("[selector] ya hay un diálogo abierto; se ignora la llamada");
            return None;
        };
        let padre = self.padre;
        let hilo = thread::Builder::new()
            .name("reslaunch-dialogo".into())
            .spawn(move || abrir_dialogo(padre, filtro));
        let hilo = match hilo {
            Ok(hilo) => hilo,
            Err(error) => {
                registrar!("[selector] no se pudo crear el hilo del diálogo: {error}");
                return None;
            }
        };
        match hilo.join() {
            Ok(Ok(ruta)) => ruta,
            Ok(Err(error)) => {
                registrar!("[selector] falló el diálogo: {error}");
                None
            }
            Err(_) => {
                registrar!("[selector] el hilo del diálogo entró en pánico");
                None
            }
        }
    }
}

/// Inicia COM (STA) en este hilo, muestra el diálogo y cierra COM.
fn abrir_dialogo(padre: Option<isize>, filtro: &Filtro) -> windows::core::Result<Option<String>> {
    // SAFETY: este hilo es nuestro y todavía no usó COM. Se cierra con
    // `CoUninitialize` solo si se pudo iniciar, y todos los objetos COM se
    // sueltan dentro de `mostrar`, antes de cerrarlo.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let resultado = mostrar(padre, filtro);
        CoUninitialize();
        resultado
    }
}

/// # Safety
/// COM tiene que estar iniciado como STA en el hilo que llama.
unsafe fn mostrar(padre: Option<isize>, filtro: &Filtro) -> windows::core::Result<Option<String>> {
    // SAFETY: llamadas COM normales sobre objetos que se crean aquí; las
    // cadenas `w!` son estáticas y el filtro vive hasta después de `Show`.
    unsafe {
        let dialogo: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let filtros = [COMDLG_FILTERSPEC {
            pszName: filtro.nombre,
            pszSpec: filtro.patron,
        }];
        dialogo.SetFileTypes(&filtros)?;
        dialogo.SetFileTypeIndex(1)?;
        dialogo.SetTitle(filtro.titulo)?;
        let opciones = dialogo.GetOptions()?;
        dialogo.SetOptions(
            opciones
                | FOS_FILEMUSTEXIST
                | FOS_PATHMUSTEXIST
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR,
        )?;

        let dueno = padre.map(|valor| HWND(valor as *mut c_void));
        if let Err(error) = dialogo.Show(dueno) {
            if es_cancelado(error.code()) {
                return Ok(None);
            }
            return Err(error);
        }

        let elegido = dialogo.GetResult()?;
        let texto = elegido.GetDisplayName(SIGDN_FILESYSPATH)?;
        let ruta = texto.to_string();
        CoTaskMemFree(Some(texto.0 as *const c_void));
        match ruta {
            Ok(ruta) => Ok(ruta_elegida(ruta)),
            Err(error) => {
                registrar!("[selector] la ruta elegida no es UTF-16 válido: {error}");
                Ok(None)
            }
        }
    }
}

/// Marca de "hay un diálogo abierto". Se suelta sola al salir.
#[derive(Default)]
struct UnoALaVez(AtomicBool);

struct Soltar<'a>(&'a AtomicBool);

impl UnoALaVez {
    /// `None` si ya estaba tomada.
    fn tomar(&self) -> Option<Soltar<'_>> {
        (!self.0.swap(true, Ordering::AcqRel)).then_some(Soltar(&self.0))
    }
}

impl Drop for Soltar<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// `true` si el `HRESULT` es "el usuario canceló".
fn es_cancelado(codigo: HRESULT) -> bool {
    codigo == HRESULT::from_win32(ERROR_CANCELLED.0)
}

/// Ruta sin espacios de más, o `None` si quedó vacía.
fn ruta_elegida(ruta: String) -> Option<String> {
    let ruta = ruta.trim();
    (!ruta.is_empty()).then(|| ruta.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelar_se_reconoce_por_su_codigo() {
        assert!(es_cancelado(HRESULT(0x8007_04C7u32 as i32)));
        assert!(!es_cancelado(HRESULT(0x8000_4005u32 as i32)));
    }

    #[test]
    fn solo_un_dialogo_a_la_vez() {
        let abierto = UnoALaVez::default();
        let primero = abierto.tomar();
        assert!(primero.is_some());
        assert!(abierto.tomar().is_none(), "el segundo no entra");
        drop(primero);
        assert!(abierto.tomar().is_some(), "al cerrar se libera");
    }

    #[test]
    fn el_filtro_de_imagen_tiene_las_cuatro_extensiones() {
        // SAFETY: `w!` da cadenas estáticas terminadas en NUL.
        let patron = unsafe { FILTRO_IMAGEN.patron.to_string() }.unwrap();
        assert_eq!(patron, "*.png;*.jpg;*.jpeg;*.webp");
        let exe = unsafe { FILTRO_EXE.patron.to_string() }.unwrap();
        assert_eq!(exe, "*.exe");
    }

    #[test]
    fn ruta_vacia_es_none() {
        assert_eq!(ruta_elegida("  ".into()), None);
        assert_eq!(
            ruta_elegida(r"C:\Juegos\demo.exe".into()).as_deref(),
            Some(r"C:\Juegos\demo.exe")
        );
    }
}
