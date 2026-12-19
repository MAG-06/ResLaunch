//! Decisiones puras del arranque: leer `--minimized` de los argumentos y
//! decidir si la ventana se muestra al arrancar. Sin Windows ni Tauri, para
//! poder probarlas en cualquier plataforma (el `simulado` corre fuera de
//! Windows).

use crate::dominio::ARG_MINIMIZADO;

/// ¿Está `--minimized` entre los argumentos? Cualquier otro argumento se
/// ignora.
pub fn es_minimizado<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|a| a.as_ref() == ARG_MINIMIZADO)
}

/// ¿Arranca oculto (solo en la bandeja)? Por el argumento `--minimized`, o
/// —solo en el paquete— porque Windows lo lanzó como tarea de inicio
/// (`ActivationKind::StartupTask`). El argumento vale en las dos versiones; la
/// activación la lee el adaptador empaquetado (en la versión normal es
/// siempre `false`).
pub fn es_arranque_oculto(minimizado: bool, activacion_oculta: bool) -> bool {
    minimizado || activacion_oculta
}

/// ¿Se muestra la ventana al arrancar? No existe hasta que se crea
/// (`"create": false`). Se crea y se muestra siempre, salvo cuando el arranque es oculto
/// (ver [`es_arranque_oculto`]) **y** la bandeja se creó bien: ahí queda solo
/// en la bandeja. Si la bandeja falló, se muestra igual (red de seguridad:
/// nunca dejar al usuario sin ninguna UI).
pub fn mostrar_al_arrancar(oculto: bool, bandeja_ok: bool) -> bool {
    !oculto || !bandeja_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn es_minimizado_detecta_solo_el_argumento_exacto() {
        assert!(es_minimizado(["--minimized"]));
        assert!(es_minimizado(["C:\\x.exe", "--minimized"]));
        assert!(es_minimizado(["--otra", "--minimized", "cosa"]));
        assert!(!es_minimizado(["--min", "--minimizedo", "minimized"]));
        assert!(!es_minimizado(Vec::<String>::new()));
        assert!(!es_minimizado(["--otra", "cosa"]));
    }

    #[test]
    fn es_arranque_oculto_por_argumento_por_activacion_por_ambas_o_ninguna() {
        // (minimizado, activación) -> ¿oculto?
        assert!(
            !es_arranque_oculto(false, false),
            "ni arg ni activación → no"
        );
        assert!(es_arranque_oculto(true, false), "solo el argumento → sí");
        assert!(es_arranque_oculto(false, true), "solo la activación → sí");
        assert!(es_arranque_oculto(true, true), "los dos → sí");
    }

    #[test]
    fn mostrar_al_arrancar_las_cuatro_combinaciones() {
        // (minimizado, bandeja_ok) -> ¿mostrar?
        assert!(mostrar_al_arrancar(false, true), "normal + bandeja ok → sí");
        assert!(
            mostrar_al_arrancar(false, false),
            "normal + sin bandeja → sí"
        );
        assert!(
            !mostrar_al_arrancar(true, true),
            "minimizado + bandeja ok → no"
        );
        assert!(
            mostrar_al_arrancar(true, false),
            "minimizado + sin bandeja → sí (red de seguridad)"
        );
    }
}
