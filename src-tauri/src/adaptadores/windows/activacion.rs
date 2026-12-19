//! Lectura de la activación del arranque (WinRT), solo útil en el **paquete**:
//! ¿Windows lanzó la app como tarea de inicio (`ActivationKind::StartupTask`)?
//!
//! Se lee una sola vez al arrancar, en un hilo MTA (ver
//! [`super::paquete::en_mta`]), porque el hilo principal queda en STA para
//! Tauri. Sin datos de activación o ante cualquier error WinRT: **no** es
//! arranque oculto (la ventana se muestra), y queda en el registro.
//!
//! Solo se llama estando empaquetada; `lib.rs` corta antes en la versión
//! normal. No se prueba con tests (llama a WinRT); la decisión de combinar esto
//! con `--minimized` es pura y vive en `arranque::es_arranque_oculto`.

use super::paquete::en_mta;

/// ¿La app se activó como tarea de inicio del paquete? `false` ante cualquier
/// duda (sin datos de activación, error WinRT o fallo del hilo): se registra y
/// la ventana se muestra.
pub fn activacion_oculta() -> bool {
    use windows::ApplicationModel::Activation::ActivationKind;

    // En el hilo MTA solo se obtiene el código de activación (un entero, que es
    // `Send`); la comparación y el registro quedan aquí.
    let codigo = en_mta(|| {
        use windows::ApplicationModel::AppInstance;
        match AppInstance::GetActivatedEventArgs() {
            Ok(args) => args.Kind().ok().map(|kind| kind.0),
            Err(_) => None,
        }
    });

    match codigo {
        Some(Some(codigo)) => {
            let oculta = codigo == ActivationKind::StartupTask.0;
            registrar!(
                "[activacion] tipo de activación {codigo}; arranque oculto: {}",
                if oculta { "sí" } else { "no" }
            );
            oculta
        }
        Some(None) => {
            registrar!("[activacion] sin datos de activación: la ventana se muestra");
            false
        }
        None => {
            registrar!("[activacion] el hilo WinRT falló: la ventana se muestra");
            false
        }
    }
}
