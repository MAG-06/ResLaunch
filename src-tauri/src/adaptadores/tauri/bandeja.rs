//! Ícono de la bandeja del sistema (feature `tray-icon` de `tauri`).
//!
//! - Está **siempre**, con el ícono de la app.
//! - Clic izquierdo = **Mostrar**. Clic derecho = menú: Mostrar ·
//!   Detener / Restaurar pantalla · separador · Salir.
//! - El ítem del medio cambia de texto y de habilitado según la sesión
//!   ([`crate::dominio::TipoSesion::item_bandeja`]). Se actualiza cuando el
//!   puntero entra o se mueve sobre el ícono (antes de abrir el menú), como
//!   mucho cada [`CADA`]; al hacer clic se vuelve a mirar la sesión.
//! - Las acciones que restauran corren en un hilo de Tauri
//!   (`async_runtime::spawn`), nunca en el de la ventana: restaurar o
//!   esperar el turno la congelaría.
//! - Salir: sin sesión cierra; con sesión muestra la ventana y emite
//!   `salir-solicitado` (React confirma y llama a `salir`).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use ::tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use ::tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use ::tauri::{App, AppHandle, Manager, Runtime};

use crate::comandos::Estado;
use crate::dominio::AccionSalir;

const ID_MOSTRAR: &str = "mostrar";
const ID_SESION: &str = "sesion";
const ID_SALIR: &str = "salir";

/// Cada cuánto, como mucho, se relee la sesión al mover el puntero.
const CADA: Duration = Duration::from_millis(500);

/// Crea el ícono. Devuelve si se pudo: `false` deja a la app sin bandeja (con
/// `--minimized`, quien llama muestra la ventana para no dejar al usuario sin
/// ninguna UI). El detalle del fallo queda en el registro técnico.
pub fn crear<R: Runtime>(app: &App<R>) -> bool {
    match intentar_crear(app) {
        Ok(()) => true,
        Err(error) => {
            registrar!("[bandeja] no se pudo crear el ícono: {error}");
            false
        }
    }
}

fn intentar_crear<R: Runtime>(app: &App<R>) -> ::tauri::Result<()> {
    let mostrar = MenuItem::with_id(app, ID_MOSTRAR, "Mostrar", true, None::<&str>)?;
    let sesion = MenuItem::with_id(app, ID_SESION, "Restaurar", false, None::<&str>)?;
    let separador = PredefinedMenuItem::separator(app)?;
    let salir = MenuItem::with_id(app, ID_SALIR, "Salir", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&mostrar, &sesion, &separador, &salir])?;

    let item = sesion.clone();
    let ultima = Mutex::new(None::<Instant>);
    let mut constructor = TrayIconBuilder::with_id("reslaunch")
        .tooltip("ResLaunch")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, evento| match evento.id().as_ref() {
            ID_MOSTRAR => mostrar_ventana(app),
            ID_SESION => accion_sesion(app),
            ID_SALIR => salir_desde_bandeja(app),
            _ => {}
        })
        .on_tray_icon_event(move |icono, evento| match evento {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => mostrar_ventana(icono.app_handle()),
            TrayIconEvent::Enter { .. } | TrayIconEvent::Move { .. } => {
                let mut ultima = ultima.lock().unwrap_or_else(|e| e.into_inner());
                if ultima.is_none_or(|t| t.elapsed() >= CADA) {
                    *ultima = Some(Instant::now());
                    actualizar_item(&item, icono.app_handle());
                }
            }
            _ => {}
        });
    match app.default_window_icon() {
        Some(icono) => constructor = constructor.icon(icono.clone()),
        None => registrar!("[bandeja] la app no tiene ícono por defecto"),
    }
    constructor.build(app)?;
    actualizar_item(&sesion, app.handle());
    Ok(())
}

/// Texto y habilitado del ítem del medio según la sesión de ahora.
fn actualizar_item<R: Runtime>(item: &MenuItem<R>, app: &AppHandle<R>) {
    let Some(estado) = app.try_state::<Estado>() else {
        return;
    };
    let datos = estado.tipo_sesion().item_bandeja();
    if let Err(error) = item
        .set_text(datos.texto)
        .and_then(|()| item.set_enabled(datos.habilitado))
    {
        registrar!("[bandeja] no se pudo actualizar el menú: {error}");
    }
}

/// Mostrar: desminimizar, mostrar y enfocar la ventana principal.
pub fn mostrar_ventana<R: Runtime>(app: &AppHandle<R>) {
    let Some(ventana) = app.get_webview_window("main") else {
        registrar!("[bandeja] no está la ventana main");
        return;
    };
    let resultado = ventana
        .unminimize()
        .and_then(|()| ventana.show())
        .and_then(|()| ventana.set_focus());
    if let Err(error) = resultado {
        registrar!("[bandeja] no se pudo mostrar la ventana: {error}");
    }
}

/// "Detener" / "Restaurar pantalla", fuera del hilo de la ventana.
fn accion_sesion<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    ::tauri::async_runtime::spawn(async move {
        if let Some(estado) = app.try_state::<Estado>() {
            estado.accion_bandeja();
        }
    });
}

fn salir_desde_bandeja<R: Runtime>(app: &AppHandle<R>) {
    let Some(estado) = app.try_state::<Estado>() else {
        app.exit(0);
        return;
    };
    match estado.pedir_salir() {
        AccionSalir::SalirYa => {
            registrar!("[bandeja] Salir sin sesión: se cierra la app");
            app.exit(0);
        }
        AccionSalir::Preguntar => mostrar_ventana(app),
    }
}
