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

/// ¿Se muestra la ventana al arrancar? La ventana nace oculta
/// (`"visible": false`). Se muestra siempre, salvo cuando se pidió
/// `--minimized` **y** la bandeja se creó bien: ahí queda solo en la bandeja.
/// Si la bandeja falló, se muestra igual (red de seguridad: nunca dejar al
/// usuario sin ninguna UI).
pub fn mostrar_al_arrancar(minimizado: bool, bandeja_ok: bool) -> bool {
    !minimizado || !bandeja_ok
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
