//! Copia inicial de datos de la versión **normal** al paquete, la primera vez
//! que ResLaunch corre empaquetada.
//!
//! Reglas:
//! - Se copia si `LocalState\games.json` **no** existe, **o** si hay una marca
//!   `copia-pendiente` y el `games.json` del destino es válido y tiene **cero**
//!   juegos. Con juegos o dañado no se toca nada, aunque haya marca; si ya
//!   tiene juegos, se borra la marca.
//! - `games.json` se valida con las reglas de hoy (JSON, `version_esquema` 1 y
//!   [`validar_juegos`]) y, si pasa, se copia **byte por byte**.
//! - De `portadas\` se copia solo la que nombra un juego válido, con la ruta
//!   armada por su `id`, respetando las reglas de hoy (tipo real por los bytes
//!   y máximo 2 MB; ver [`revisar_imagen`]). Nada más de esa carpeta, y sin
//!   seguir enlaces.
//! - Una portada que falle no frena a las demás ni a `games.json`.
//! - **Nunca** se copia `sesion.json`; los originales solo se abren para leer.
//!
//! Orden: tras validar el origen se crea la marca `copia-pendiente`; después
//! las portadas; de último `games.json` (escritura atómica) y, si queda
//! escrito, se borra la marca. Así, si un corte pasa entre medio, o si la
//! escritura final falla y la app crea luego un `games.json` vacío, la marca
//! hace que el próximo arranque reintente (la app sola, leyendo la biblioteca,
//! crea el `games.json` vacío; la marca distingue "copia a medias" de "el
//! usuario vació su biblioteca"). Si la marca no se puede crear o borrar: log
//! y seguir.
//!
//! Aquí NO se usa `RepoJuegosJson` ni para el destino ni para el origen: leer
//! con el repo crearía un `games.json` vacío. Se comprueba a mano y se lee el
//! origen con `std::fs` (sin efectos, sin tocar los originales).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::adaptadores::json::escribir_atomico;
use crate::dominio::{
    CARPETA_PORTADAS, Juego, MAX_PORTADA, TipoImagen, id_sirve_para_archivo, revisar_imagen,
    validar_juegos,
};

/// Qué hizo (o no) la copia inicial. Para el registro y para los tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copia {
    /// Ya había `games.json` en el destino: no se toca nada.
    YaHabia,
    /// No había `games.json` de origen que copiar.
    SinOrigen,
    /// El `games.json` de origen no es válido: no se copia nada.
    OrigenInvalido,
    /// Copia hecha, con cuántas portadas se copiaron.
    Hecha { portadas: usize },
    /// Se intentó, pero no se pudo escribir `games.json` en el destino.
    FalloGames,
}

/// Nombre de la marca de "copia a medias" en la carpeta de datos del paquete.
const MARCA_PENDIENTE: &str = "copia-pendiente";

/// Estado del `games.json` del destino, para decidir si copiar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDestino {
    /// No existe el archivo.
    NoExiste,
    /// Existe, es válido y tiene 0 juegos.
    Vacio,
    /// Existe, es válido y tiene al menos 1 juego.
    ConJuegos,
    /// Existe pero no se puede leer o no es válido.
    Danado,
}

/// Qué hacer con el destino según su estado y si hay marca `copia-pendiente`.
/// Función **pura** (sin disco): el núcleo de la decisión, con tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    /// Copiar del origen.
    Copiar,
    /// No copiar y, si hay marca, borrarla (ya hay juegos).
    NoCopiarYLimpiarMarca,
    /// No copiar ni tocar nada (incluida la marca).
    NoCopiar,
}

/// Decide a partir del estado del destino y de si existe la marca.
pub fn decidir(estado: EstadoDestino, hay_marca: bool) -> Accion {
    match estado {
        EstadoDestino::NoExiste => Accion::Copiar,
        // Vacío: copiar solo si una copia anterior quedó a medias (marca).
        EstadoDestino::Vacio if hay_marca => Accion::Copiar,
        EstadoDestino::Vacio => Accion::NoCopiar,
        // Ya hay biblioteca: nunca copiar; la marca sobrante se limpia.
        EstadoDestino::ConJuegos => Accion::NoCopiarYLimpiarMarca,
        // Dañado: no tocar nada (ni la marca).
        EstadoDestino::Danado => Accion::NoCopiar,
    }
}

/// Copia los datos de `origen` a `destino` si hace falta (ver reglas arriba).
/// `origen` y `destino` son las carpetas de datos (las que tienen
/// `games.json` y `portadas\`).
pub fn copiar_si_hace_falta(origen: &Path, destino: &Path) -> Copia {
    let destino_games = destino.join("games.json");
    let marca = destino.join(MARCA_PENDIENTE);

    match decidir(estado_destino(&destino_games), marca.exists()) {
        Accion::Copiar => {}
        Accion::NoCopiarYLimpiarMarca => {
            borrar_marca(&marca);
            return Copia::YaHabia;
        }
        Accion::NoCopiar => return Copia::YaHabia,
    }

    let origen_games = origen.join("games.json");
    let bytes = match std::fs::read(&origen_games) {
        Ok(bytes) => bytes,
        Err(_) => return Copia::SinOrigen,
    };

    let juegos = match interpretar(&bytes) {
        Some(juegos) => juegos,
        None => return Copia::OrigenInvalido,
    };

    // Marca de "copia a medias" antes de tocar nada.
    crear_marca(&marca);
    // Primero las portadas…
    let portadas = copiar_portadas(&juegos, origen, destino);
    // …y de último `games.json`, byte por byte y de forma atómica.
    match escribir_atomico(&destino_games, &bytes) {
        Ok(()) => {
            borrar_marca(&marca);
            Copia::Hecha { portadas }
        }
        // La marca queda: el próximo arranque reintenta.
        Err(_) => Copia::FalloGames,
    }
}

/// Lee el `games.json` del destino y lo clasifica, sin efectos.
fn estado_destino(destino_games: &Path) -> EstadoDestino {
    match std::fs::read(destino_games) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => EstadoDestino::NoExiste,
        // No se puede ni abrir: tratarlo como dañado (no tocar).
        Err(_) => EstadoDestino::Danado,
        Ok(bytes) => match interpretar(&bytes) {
            Some(juegos) if juegos.is_empty() => EstadoDestino::Vacio,
            Some(_) => EstadoDestino::ConJuegos,
            None => EstadoDestino::Danado,
        },
    }
}

/// Crea la marca (vacía). Si falla, solo se registra.
fn crear_marca(marca: &Path) {
    if let Err(error) = std::fs::write(marca, []) {
        registrar!("[copia] no se pudo crear la marca copia-pendiente: {error}");
    }
}

/// Borra la marca. Si no estaba, no es error; otro fallo se registra.
fn borrar_marca(marca: &Path) {
    match std::fs::remove_file(marca) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => registrar!("[copia] no se pudo borrar la marca copia-pendiente: {error}"),
    }
}

/// Valida el `games.json` de origen **sin efectos** (no crea ni copia nada) y
/// devuelve sus juegos, o `None` si no sirve. Reglas de hoy: UTF-8 (con BOM
/// opcional), `version_esquema` 1 y [`validar_juegos`].
fn interpretar(bytes: &[u8]) -> Option<Vec<Juego>> {
    let texto = std::str::from_utf8(bytes).ok()?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let valor: serde_json::Value = serde_json::from_str(texto).ok()?;
    if valor.get("version_esquema").and_then(|v| v.as_u64()) != Some(1) {
        return None;
    }
    let juegos: Vec<Juego> = serde_json::from_value(valor.get("juegos")?.clone()).ok()?;
    validar_juegos(&juegos).ok()?;
    Some(juegos)
}

/// Copia la portada de cada juego (si existe y sirve) y devuelve cuántas.
fn copiar_portadas(juegos: &[Juego], origen: &Path, destino: &Path) -> usize {
    let mut copiadas = 0;
    for juego in juegos {
        if !id_sirve_para_archivo(&juego.id) {
            registrar!("[copia] portada omitida: un id no sirve como nombre de archivo");
            continue;
        }
        for tipo in TipoImagen::TODOS {
            let src =
                origen
                    .join(CARPETA_PORTADAS)
                    .join(format!("{}.{}", juego.id, tipo.extension()));
            // Sin seguir enlaces: si es un symlink, se salta.
            match std::fs::symlink_metadata(&src) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    registrar!("[copia] portada omitida: es un enlace");
                    continue;
                }
                Ok(_) => {}
                // No está (lo normal, cada juego tiene a lo sumo una): nada.
                Err(_) => continue,
            }
            let bytes = match leer_limitado(&src) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            };
            let tipo_real = match revisar_imagen(&bytes) {
                Ok(tipo) => tipo,
                Err(motivo) => {
                    registrar!("[copia] portada inválida ({motivo}): se salta");
                    continue;
                }
            };
            let dest = destino.join(CARPETA_PORTADAS).join(format!(
                "{}.{}",
                juego.id,
                tipo_real.extension()
            ));
            match escribir_atomico(&dest, &bytes) {
                Ok(()) => copiadas += 1,
                Err(_) => registrar!("[copia] no se pudo escribir una portada: se salta"),
            }
        }
    }
    copiadas
}

/// Lee como mucho `MAX_PORTADA + 1` bytes (como el repo de portadas): así una
/// imagen que se pasa de 2 MB no se carga entera (y `revisar_imagen` la
/// descarta por tamaño).
fn leer_limitado(ruta: &Path) -> std::io::Result<Vec<u8>> {
    let archivo = File::open(ruta)?;
    let mut bytes = Vec::new();
    archivo
        .take(MAX_PORTADA as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::dominio::imagen_de_prueba;

    /// Carpeta temporal propia de cada test (dentro de `std::env::temp_dir()`,
    /// nunca `%APPDATA%`). Se borra al terminar.
    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta = std::env::temp_dir()
                .join(format!("reslaunch-test-copia-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&ruta);
            fs::create_dir_all(&ruta).unwrap();
            Self(ruta)
        }

        fn carpeta(&self, nombre: &str) -> PathBuf {
            let ruta = self.0.join(nombre);
            fs::create_dir_all(&ruta).unwrap();
            ruta
        }
    }

    impl Drop for CarpetaTemporal {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// `games.json` válido con los `id` dados (cada juego mínimo pero válido).
    fn games_json(ids: &[&str]) -> String {
        let juegos: Vec<String> = ids
            .iter()
            .map(|id| {
                format!(
                    r#"{{ "id": "{id}", "nombre": "Juego {id}", "ruta_exe": "C:\\x.exe",
                       "perfil": {{ "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 60 }} }}"#
                )
            })
            .collect();
        format!(
            "{{ \"version_esquema\": 1, \"juegos\": [ {} ] }}",
            juegos.join(", ")
        )
    }

    /// Escribe `portadas/<id>.<ext>` en `carpeta` con una imagen de ese tipo.
    fn poner_portada(carpeta: &Path, id: &str, tipo: TipoImagen, largo: usize) {
        let dir = carpeta.join(CARPETA_PORTADAS);
        fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join(format!("{id}.{}", tipo.extension()));
        fs::write(ruta, imagen_de_prueba(tipo, largo)).unwrap();
    }

    fn portadas_en(carpeta: &Path) -> Vec<String> {
        let mut nombres: Vec<String> = fs::read_dir(carpeta.join(CARPETA_PORTADAS))
            .map(|lista| {
                lista
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        nombres.sort();
        nombres
    }

    #[test]
    fn si_el_destino_ya_tiene_games_no_hace_nada() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        fs::write(destino.join("games.json"), games_json(&["ya"])).unwrap();

        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::YaHabia);
        // El destino no se tocó.
        assert_eq!(
            fs::read_to_string(destino.join("games.json")).unwrap(),
            games_json(&["ya"])
        );
    }

    #[test]
    fn sin_origen_no_copia() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen"); // sin games.json
        let destino = dir.carpeta("destino");
        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::SinOrigen);
        assert!(!destino.join("games.json").exists());
    }

    #[test]
    fn origen_danado_no_copia_nada() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        poner_portada(&origen, "a", TipoImagen::Png, 50);
        for roto in [
            "esto no es json".to_string(),
            r#"{ "version_esquema": 2, "juegos": [] }"#.to_string(),
            r#"{ "juegos": [] }"#.to_string(),
            // Un juego inválido (hz 0).
            r#"{ "version_esquema": 1, "juegos": [ { "id": "a", "nombre": "A", "ruta_exe": "C:\\x.exe", "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 0 } } ] }"#.to_string(),
        ] {
            fs::write(origen.join("games.json"), &roto).unwrap();
            assert_eq!(
                copiar_si_hace_falta(&origen, &destino),
                Copia::OrigenInvalido,
                "{roto}"
            );
            assert!(!destino.join("games.json").exists());
            assert!(!destino.join(CARPETA_PORTADAS).exists(), "sin portadas");
        }
    }

    #[test]
    fn copia_completa_games_byte_por_byte_y_portadas() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        let contenido = games_json(&["a", "b"]);
        fs::write(origen.join("games.json"), &contenido).unwrap();
        poner_portada(&origen, "a", TipoImagen::Png, 100);
        poner_portada(&origen, "b", TipoImagen::Jpg, 100);

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 2 }
        );
        // games.json idéntico byte a byte.
        assert_eq!(
            fs::read(destino.join("games.json")).unwrap(),
            contenido.as_bytes()
        );
        assert_eq!(portadas_en(&destino), ["a.png", "b.jpg"]);
        // La marca se borró al terminar.
        assert!(!destino.join(MARCA_PENDIENTE).exists());
    }

    #[test]
    fn corte_antes_de_games_se_reintenta() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        poner_portada(&origen, "a", TipoImagen::Png, 100);

        // 1.ª vez: copia completa.
        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 1 }
        );
        // Simula un corte: se perdió games.json pero quedaron portadas.
        fs::remove_file(destino.join("games.json")).unwrap();
        assert_eq!(portadas_en(&destino), ["a.png"], "la portada sigue");

        // 2.ª vez: como no hay games.json, reintenta (no dice YaHabia).
        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 1 }
        );
        assert!(destino.join("games.json").exists());
    }

    #[test]
    fn una_portada_mala_no_frena_a_las_buenas_ni_a_games() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(
            origen.join("games.json"),
            games_json(&["buena", "mala", "grande"]),
        )
        .unwrap();
        poner_portada(&origen, "buena", TipoImagen::Png, 100);
        // "mala": bytes que no son imagen.
        let dir_p = origen.join(CARPETA_PORTADAS);
        fs::write(dir_p.join("mala.png"), b"no soy una imagen").unwrap();
        // "grande": pasa de 2 MB.
        poner_portada(&origen, "grande", TipoImagen::Jpg, MAX_PORTADA + 1);

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 1 }
        );
        assert_eq!(portadas_en(&destino), ["buena.png"]);
        assert!(destino.join("games.json").exists());
    }

    #[test]
    fn un_juego_sin_portada_copia_cero_y_hace_games() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 0 }
        );
        assert!(destino.join("games.json").exists());
    }

    #[test]
    fn id_que_no_sirve_para_archivo_salta_su_portada_pero_copia_games() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        // "juego.raro" es un juego válido pero su id no sirve como archivo.
        fs::write(origen.join("games.json"), games_json(&["juego.raro"])).unwrap();
        let dir_p = origen.join(CARPETA_PORTADAS);
        fs::create_dir_all(&dir_p).unwrap();
        fs::write(
            dir_p.join("juego.raro.png"),
            imagen_de_prueba(TipoImagen::Png, 50),
        )
        .unwrap();

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 0 }
        );
        assert!(destino.join("games.json").exists());
        assert!(!destino.join(CARPETA_PORTADAS).exists());
    }

    #[test]
    fn segunda_vez_sin_cambios_no_vuelve_a_copiar() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        poner_portada(&origen, "a", TipoImagen::Png, 100);

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 1 }
        );
        let games_antes = fs::read(destino.join("games.json")).unwrap();

        // 2.ª vez: ya hay games.json → no hace nada.
        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::YaHabia);
        assert_eq!(fs::read(destino.join("games.json")).unwrap(), games_antes);
    }

    #[test]
    fn los_originales_quedan_identicos_al_final() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        let contenido = games_json(&["a"]);
        fs::write(origen.join("games.json"), &contenido).unwrap();
        poner_portada(&origen, "a", TipoImagen::Png, 100);
        let portada_antes = fs::read(origen.join(CARPETA_PORTADAS).join("a.png")).unwrap();

        copiar_si_hace_falta(&origen, &destino);

        // Origen intacto: mismo games.json, misma portada, sin .tmp ni .dañado.
        assert_eq!(
            fs::read_to_string(origen.join("games.json")).unwrap(),
            contenido
        );
        assert_eq!(portadas_en(&origen), ["a.png"]);
        assert_eq!(
            fs::read(origen.join(CARPETA_PORTADAS).join("a.png")).unwrap(),
            portada_antes
        );
        assert!(!origen.join("games.json.dañado").exists());
        assert!(!origen.join("sesion.json").exists(), "nunca se crea sesión");
    }

    // ---------- La marca `copia-pendiente` ----------

    #[test]
    fn decidir_cubre_todos_los_casos() {
        use Accion::*;
        use EstadoDestino::*;
        // No existe: siempre copia.
        assert_eq!(decidir(NoExiste, false), Copiar);
        assert_eq!(decidir(NoExiste, true), Copiar);
        // Vacío: solo con marca.
        assert_eq!(decidir(Vacio, true), Copiar);
        assert_eq!(decidir(Vacio, false), NoCopiar);
        // Con juegos: nunca copia; limpia la marca si está.
        assert_eq!(decidir(ConJuegos, true), NoCopiarYLimpiarMarca);
        assert_eq!(decidir(ConJuegos, false), NoCopiarYLimpiarMarca);
        // Dañado: no toca nada, haya marca o no.
        assert_eq!(decidir(Danado, true), NoCopiar);
        assert_eq!(decidir(Danado, false), NoCopiar);
    }

    #[test]
    fn fallo_al_final_y_games_vacio_creado_por_la_app_se_reintenta() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        poner_portada(&origen, "a", TipoImagen::Png, 100);
        // Estado tras un fallo al final: quedó la marca y la app, al leer la
        // biblioteca, creó un games.json vacío.
        fs::write(destino.join(MARCA_PENDIENTE), []).unwrap();
        fs::write(destino.join("games.json"), games_json(&[])).unwrap();

        assert_eq!(
            copiar_si_hace_falta(&origen, &destino),
            Copia::Hecha { portadas: 1 }
        );
        // Quedó la biblioteca real y la marca se borró.
        assert_eq!(
            fs::read(destino.join("games.json")).unwrap(),
            games_json(&["a"]).as_bytes()
        );
        assert!(!destino.join(MARCA_PENDIENTE).exists());
    }

    #[test]
    fn biblioteca_vacia_sin_marca_no_copia() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        // El usuario vació su biblioteca: games.json vacío y sin marca.
        let vacio = games_json(&[]);
        fs::write(destino.join("games.json"), &vacio).unwrap();

        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::YaHabia);
        assert_eq!(
            fs::read_to_string(destino.join("games.json")).unwrap(),
            vacio
        );
    }

    #[test]
    fn con_marca_y_con_juegos_no_toca_y_borra_la_marca() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        let destino_games = games_json(&["ya"]);
        fs::write(destino.join("games.json"), &destino_games).unwrap();
        fs::write(destino.join(MARCA_PENDIENTE), []).unwrap();

        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::YaHabia);
        // No se tocó la biblioteca y la marca sobrante se limpió.
        assert_eq!(
            fs::read_to_string(destino.join("games.json")).unwrap(),
            destino_games
        );
        assert!(!destino.join(MARCA_PENDIENTE).exists());
    }

    #[test]
    fn con_marca_y_danado_no_toca_nada() {
        let dir = CarpetaTemporal::nueva();
        let origen = dir.carpeta("origen");
        let destino = dir.carpeta("destino");
        fs::write(origen.join("games.json"), games_json(&["a"])).unwrap();
        let roto = "esto no es json";
        fs::write(destino.join("games.json"), roto).unwrap();
        fs::write(destino.join(MARCA_PENDIENTE), []).unwrap();

        assert_eq!(copiar_si_hace_falta(&origen, &destino), Copia::YaHabia);
        // Ni el games.json dañado ni la marca se tocan.
        assert_eq!(
            fs::read_to_string(destino.join("games.json")).unwrap(),
            roto
        );
        assert!(destino.join(MARCA_PENDIENTE).exists(), "la marca queda");
    }
}
