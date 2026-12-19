//! `Steam` real: lee dónde está Steam en el registro (`HKCU`, solo lectura) y
//! sus archivos con `std::fs`. **Nunca** escribe en la carpeta de Steam.
//!
//! - `SteamPath`: `HKCU\Software\Valve\Steam::SteamPath` (puede venir con `/`).
//! - Bibliotecas: siempre la principal (`<steam>\steamapps`) más las de
//!   `libraryfolders.vdf`. Una biblioteca que no se puede abrir (disco
//!   desconectado) se salta con aviso; solo si falla la **principal** es
//!   `FALLO_STEAM`.
//! - Juegos: `appmanifest_*.acf` instalados, filtrando runtimes y
//!   redistribuibles, sin repetidos y por nombre.
//! - Portadas: `appcache\librarycache\<appid>\…`. Por cada nombre candidato se
//!   mira en `<appid>\` y después en sus carpetas `<hash>`; se devuelve la
//!   primera que sea imagen válida de hasta 2 MB. Respaldo:
//!   `<appid>_header.jpg` suelto (Steam viejos).
//!
//! La parte de registro/WinAPI no tiene tests; la de archivos se prueba con
//! carpetas temporales y archivos de ejemplo.

use std::collections::{BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::PCWSTR;

use super::{a_wide, desde_wide};
use crate::dominio::{
    BibliotecaSteam, ErrorApp, JuegoSteam, MAX_PORTADA, appid_valido, candidatos_portada, es_juego,
    exes_sin_ayudantes, installdir_seguro, leer_manifiesto, revisar_imagen, rutas_de_bibliotecas,
};
use crate::puertos::Steam;

/// Dónde guarda Steam su ruta.
const RUTA_STEAM: &str = r"Software\Valve\Steam";
const VALOR_STEAM_PATH: &str = "SteamPath";

#[derive(Default)]
pub struct SteamWindows;

impl SteamWindows {
    pub fn new() -> Self {
        Self
    }

    /// Carpeta de Steam según el registro, o `None` si no está.
    fn carpeta(&self) -> Option<PathBuf> {
        let valor = leer_steam_path()?;
        let valor = valor.trim();
        if valor.is_empty() {
            None
        } else {
            Some(PathBuf::from(valor))
        }
    }
}

impl Steam for SteamWindows {
    fn biblioteca(&self) -> Result<BibliotecaSteam, ErrorApp> {
        let Some(steam) = self.carpeta() else {
            registrar!("[steam] no hay SteamPath en el registro: sin Steam");
            return Ok(BibliotecaSteam::sin_steam());
        };
        let exe = steam.join("steam.exe");
        if !exe.is_file() {
            registrar!("[steam] SteamPath existe pero no está steam.exe: sin Steam");
            return Ok(BibliotecaSteam::sin_steam());
        }
        let ruta_steam = exe.to_string_lossy().replace('/', "\\");
        let juegos = juegos_en(&steam)?;
        Ok(BibliotecaSteam::ok(ruta_steam, juegos))
    }

    fn portada(&self, appid: &str) -> Option<Vec<u8>> {
        if !appid_valido(appid) {
            return None;
        }
        let cache = self.carpeta()?.join("appcache").join("librarycache");
        portada_en(&cache, appid)
    }

    fn exes_de_juego(&self, carpeta_steam: &str, appid: &str) -> Result<Vec<String>, ErrorApp> {
        if !appid_valido(appid) {
            return Err(ErrorApp::fallo_steam());
        }
        // Bibliotecas donde buscar: las del Steam que se lanza (primero) y,
        // de respaldo, las del Steam del registro.
        let mut raices = vec![PathBuf::from(carpeta_steam)];
        if let Some(registro) = self.carpeta()
            && !raices.contains(&registro)
        {
            raices.push(registro);
        }
        let bibliotecas = steamapps_de(&raices);

        let Some(carpeta) = carpeta_de_appid(&bibliotecas, appid) else {
            registrar!("[steam] no se encontró la carpeta instalada del appid {appid}");
            return Err(ErrorApp::fallo_steam());
        };
        let exes = exes_sin_ayudantes(exes_en_carpeta(&carpeta));
        if exes.is_empty() {
            registrar!("[steam] la carpeta del juego no tiene ningún .exe útil");
            return Err(ErrorApp::fallo_steam());
        }
        Ok(exes)
    }
}

/// Profundidad máxima al recorrer la carpeta del juego.
const MAX_NIVELES: usize = 6;
/// Tiempo máximo del recorrido.
const TOPE_RECORRIDO: Duration = Duration::from_secs(2);

/// Carpetas `steamapps` de cada raíz de Steam más las de su
/// `libraryfolders.vdf`, sin repetidos.
fn steamapps_de(raices: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let agregar = |dir: PathBuf, dirs: &mut Vec<PathBuf>| {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    for raiz in raices {
        let steamapps = raiz.join("steamapps");
        if let Ok(texto) = fs::read_to_string(steamapps.join("libraryfolders.vdf"))
            && let Some(rutas) = rutas_de_bibliotecas(&texto)
        {
            for ruta in rutas {
                agregar(Path::new(&ruta).join("steamapps"), &mut dirs);
            }
        }
        agregar(steamapps, &mut dirs);
    }
    dirs
}

/// Carpeta instalada del `appid`: busca su `appmanifest` en cada biblioteca y
/// arma `<steamapps>\common\<installdir>` si existe.
fn carpeta_de_appid(bibliotecas: &[PathBuf], appid: &str) -> Option<PathBuf> {
    for steamapps in bibliotecas {
        let manifiesto = steamapps.join(format!("appmanifest_{appid}.acf"));
        let Ok(texto) = fs::read_to_string(&manifiesto) else {
            continue;
        };
        let Some(m) = leer_manifiesto(&texto) else {
            continue;
        };
        if m.appid != appid || !installdir_seguro(&m.installdir) {
            continue;
        }
        let carpeta = steamapps.join("common").join(&m.installdir);
        if carpeta.is_dir() {
            return Some(carpeta);
        }
    }
    None
}

/// Nombres de `.exe` de la carpeta del juego, recorriéndola por niveles
/// (lo menos profundo primero) sin seguir enlaces ni junctions, con tope de
/// [`MAX_NIVELES`] niveles y [`TOPE_RECORRIDO`]. Si se corta, lo que alcanzó.
fn exes_en_carpeta(raiz: &Path) -> Vec<String> {
    let inicio = Instant::now();
    let mut exes: Vec<String> = Vec::new();
    // Cola por niveles: (carpeta, profundidad).
    let mut cola: VecDeque<(PathBuf, usize)> = VecDeque::new();
    cola.push_back((raiz.to_path_buf(), 0));
    while let Some((carpeta, nivel)) = cola.pop_front() {
        if inicio.elapsed() > TOPE_RECORRIDO {
            registrar!("[steam] el recorrido de la carpeta del juego se cortó por tiempo");
            break;
        }
        let entradas = match fs::read_dir(&carpeta) {
            Ok(entradas) => entradas,
            Err(error) => {
                registrar!("[steam] no se pudo abrir una carpeta del juego: {error}");
                continue;
            }
        };
        for entrada in entradas.filter_map(Result::ok) {
            // Sin seguir enlaces ni junctions: se usa symlink_metadata.
            let Ok(meta) = entrada.path().symlink_metadata() else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if nivel < MAX_NIVELES {
                    cola.push_back((entrada.path(), nivel + 1));
                }
            } else {
                let nombre = entrada.file_name().to_string_lossy().into_owned();
                if nombre.to_lowercase().ends_with(".exe") {
                    exes.push(nombre);
                }
            }
        }
    }
    exes
}

/// Lee como mucho `MAX_PORTADA + 1` bytes de un archivo.
fn leer_limitado(ruta: &Path) -> std::io::Result<Vec<u8>> {
    let archivo = File::open(ruta)?;
    let mut bytes = Vec::new();
    archivo
        .take(MAX_PORTADA as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Juegos instalados de todas las bibliotecas de `steam` (la carpeta de
/// Steam). `FALLO_STEAM` solo si no se puede listar la biblioteca principal.
fn juegos_en(steam: &Path) -> Result<Vec<JuegoSteam>, ErrorApp> {
    let principal = steam.join("steamapps");
    let mut bibliotecas = vec![principal.clone()];
    match fs::read_to_string(principal.join("libraryfolders.vdf")) {
        Ok(texto) => match rutas_de_bibliotecas(&texto) {
            Some(rutas) => {
                for ruta in rutas {
                    let steamapps = Path::new(&ruta).join("steamapps");
                    if steamapps != principal {
                        bibliotecas.push(steamapps);
                    }
                }
            }
            // Existe pero no se pudo interpretar: la lista saldría incompleta.
            None => {
                registrar!("[steam] libraryfolders.vdf no se pudo interpretar");
                return Err(ErrorApp::fallo_steam());
            }
        },
        // No existe: solo la biblioteca principal. Cualquier otro error de
        // lectura (permisos, E/S) sí es FALLO_STEAM.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            registrar!("[steam] no hay libraryfolders.vdf; solo la biblioteca principal")
        }
        Err(error) => {
            registrar!("[steam] no se pudo leer libraryfolders.vdf: {error}");
            return Err(ErrorApp::fallo_steam());
        }
    }

    let mut juegos: Vec<JuegoSteam> = Vec::new();
    let mut vistos: BTreeSet<String> = BTreeSet::new();
    for (indice, steamapps) in bibliotecas.iter().enumerate() {
        let es_principal = indice == 0;
        let entradas = match fs::read_dir(steamapps) {
            Ok(entradas) => entradas,
            Err(error) => {
                if es_principal {
                    registrar!("[steam] no se pudo listar la biblioteca principal: {error}");
                    return Err(ErrorApp::fallo_steam());
                }
                registrar!("[steam] se salta una biblioteca (¿disco desconectado?): {error}");
                continue;
            }
        };
        for entrada in entradas.filter_map(Result::ok) {
            let nombre = entrada.file_name();
            let nombre = nombre.to_string_lossy();
            if !(nombre.starts_with("appmanifest_") && nombre.ends_with(".acf")) {
                continue;
            }
            let Ok(texto) = fs::read_to_string(entrada.path()) else {
                registrar!("[steam] no se pudo leer un manifiesto; se salta");
                continue;
            };
            let Some(manifiesto) = leer_manifiesto(&texto) else {
                registrar!("[steam] un manifiesto no se pudo entender; se salta");
                continue;
            };
            if !manifiesto.instalado
                || manifiesto.nombre.is_empty()
                || !installdir_seguro(&manifiesto.installdir)
                || !es_juego(&manifiesto.appid, &manifiesto.nombre)
            {
                continue;
            }
            if vistos.insert(manifiesto.appid.clone()) {
                juegos.push(JuegoSteam {
                    appid: manifiesto.appid,
                    nombre: manifiesto.nombre,
                });
            }
        }
    }
    juegos.sort_by(|a, b| {
        a.nombre
            .to_lowercase()
            .cmp(&b.nombre.to_lowercase())
            .then_with(|| a.appid.cmp(&b.appid))
    });
    Ok(juegos)
}

/// Mejor portada de `appid` en la carpeta `librarycache`, o `None`.
fn portada_en(cache: &Path, appid: &str) -> Option<Vec<u8>> {
    let carpeta_appid = cache.join(appid);
    // Dónde buscar cada nombre: la carpeta del appid y, después, sus
    // subcarpetas <hash> en orden.
    let mut lugares = vec![carpeta_appid.clone()];
    if let Ok(entradas) = fs::read_dir(&carpeta_appid) {
        let mut subcarpetas: Vec<PathBuf> = entradas
            .filter_map(Result::ok)
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        subcarpetas.sort();
        lugares.extend(subcarpetas);
    }
    for nombre in candidatos_portada() {
        for lugar in &lugares {
            if let Some(bytes) = imagen_si_sirve(&lugar.join(&nombre)) {
                return Some(bytes);
            }
        }
    }
    // Respaldo para Steam viejos: <appid>_header.jpg suelto.
    imagen_si_sirve(&cache.join(format!("{appid}_header.jpg")))
}

/// Bytes del archivo si es una imagen válida de hasta 2 MB; si no, `None`.
fn imagen_si_sirve(ruta: &Path) -> Option<Vec<u8>> {
    let bytes = leer_limitado(ruta).ok()?;
    revisar_imagen(&bytes).ok()?;
    Some(bytes)
}

/// Lee `HKCU\Software\Valve\Steam::SteamPath` (`REG_SZ`). `None` si no está o
/// no es texto; el detalle va al registro técnico.
fn leer_steam_path() -> Option<String> {
    let ruta = a_wide(RUTA_STEAM);
    let mut hkey = HKEY::default();
    // SAFETY: abre una subclave de HKCU para solo lectura; se cierra con Clave.
    let estado = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(ruta.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
    };
    if estado == ERROR_FILE_NOT_FOUND {
        return None;
    }
    if estado != ERROR_SUCCESS {
        registrar!(
            "[steam] no se pudo abrir Valve\\Steam (código {})",
            estado.0
        );
        return None;
    }
    let clave = Clave(hkey);
    let (tipo, datos) = leer_valor(&clave, VALOR_STEAM_PATH)?;
    if tipo != REG_SZ && tipo != REG_EXPAND_SZ {
        registrar!("[steam] SteamPath no es texto (tipo {})", tipo.0);
        return None;
    }
    Some(bytes_a_texto(&datos))
}

/// Lee un valor del registro: `None` si no existe o falla.
fn leer_valor(clave: &Clave, nombre: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
    let nombre_w = a_wide(nombre);
    let mut tipo = REG_VALUE_TYPE::default();
    let mut tam: u32 = 0;
    // 1.ª llamada: tipo y tamaño.
    // SAFETY: con buffer nulo solo mide; `nombre_w` termina en NUL.
    let estado = unsafe {
        RegQueryValueExW(
            clave.0,
            PCWSTR(nombre_w.as_ptr()),
            None,
            Some(&mut tipo),
            None,
            Some(&mut tam),
        )
    };
    if estado != ERROR_SUCCESS {
        if estado != ERROR_FILE_NOT_FOUND {
            registrar!("[steam] no se pudo medir SteamPath (código {})", estado.0);
        }
        return None;
    }
    let mut datos = vec![0u8; tam as usize];
    // SAFETY: `datos` tiene `tam` bytes; la API escribe hasta ahí.
    let estado = unsafe {
        RegQueryValueExW(
            clave.0,
            PCWSTR(nombre_w.as_ptr()),
            None,
            Some(&mut tipo),
            Some(datos.as_mut_ptr()),
            Some(&mut tam),
        )
    };
    if estado != ERROR_SUCCESS {
        registrar!("[steam] no se pudo leer SteamPath (código {})", estado.0);
        return None;
    }
    datos.truncate(tam as usize);
    Some((tipo, datos))
}

/// Bytes `REG_SZ` (UTF-16LE con NUL) → texto hasta el primer NUL.
fn bytes_a_texto(datos: &[u8]) -> String {
    let (pares, _) = datos.as_chunks::<2>();
    let u16s: Vec<u16> = pares.iter().map(|&p| u16::from_le_bytes(p)).collect();
    desde_wide(&u16s)
}

/// Cierra el `HKEY` al soltarse.
struct Clave(HKEY);

impl Drop for Clave {
    fn drop(&mut self) {
        // SAFETY: `self.0` es un HKEY abierto por nosotros.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Solo la parte de archivos (la de registro/WinAPI no se prueba). Se usan
    //! carpetas temporales con archivos de ejemplo, nunca el Steam real.
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::dominio::{TipoImagen, imagen_de_prueba};

    struct CarpetaTemporal(PathBuf);

    impl CarpetaTemporal {
        fn nueva() -> Self {
            static CONTADOR: AtomicUsize = AtomicUsize::new(0);
            let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
            let ruta = std::env::temp_dir()
                .join(format!("reslaunch-test-steam-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&ruta);
            fs::create_dir_all(&ruta).unwrap();
            Self(ruta)
        }

        fn escribir(&self, relativa: &str, contenido: &[u8]) {
            let ruta = self.0.join(relativa);
            fs::create_dir_all(ruta.parent().unwrap()).unwrap();
            fs::write(&ruta, contenido).unwrap();
        }
    }

    impl Drop for CarpetaTemporal {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn acf(appid: &str, nombre: &str, installdir: &str, flags: &str) -> String {
        format!(
            r#""AppState" {{ "appid" "{appid}" "name" "{nombre}" "installdir" "{installdir}" "StateFlags" "{flags}" }}"#
        )
    }

    #[test]
    fn lista_instalados_filtra_y_ordena_por_nombre() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("Steam");
        let sa = "Steam/steamapps";
        dir.escribir(
            &format!("{sa}/appmanifest_400.acf"),
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        dir.escribir(
            &format!("{sa}/appmanifest_220.acf"),
            acf("220", "Half-Life 2", "Half-Life 2", "4").as_bytes(),
        );
        // No instalado: se salta.
        dir.escribir(
            &format!("{sa}/appmanifest_10.acf"),
            acf("10", "Counter-Strike", "Counter-Strike", "2").as_bytes(),
        );
        // Redistribuible: se salta.
        dir.escribir(
            &format!("{sa}/appmanifest_228980.acf"),
            acf(
                "228980",
                "Steamworks Common Redistributables",
                "Steamworks Shared",
                "4",
            )
            .as_bytes(),
        );
        // installdir inseguro (tramo de salida): se salta.
        dir.escribir(
            &format!("{sa}/appmanifest_999.acf"),
            acf("999", "Raro", "..", "4").as_bytes(),
        );
        // Un archivo que no es manifiesto: se ignora.
        dir.escribir(&format!("{sa}/otro.txt"), b"nada");

        let juegos = juegos_en(&steam).unwrap();
        assert_eq!(
            juegos,
            vec![
                JuegoSteam {
                    appid: "220".into(),
                    nombre: "Half-Life 2".into()
                },
                JuegoSteam {
                    appid: "400".into(),
                    nombre: "Portal".into()
                },
            ]
        );
    }

    #[test]
    fn segunda_biblioteca_y_disco_desconectado() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("Steam");
        let sa = "Steam/steamapps";
        dir.escribir(
            &format!("{sa}/appmanifest_400.acf"),
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        // Biblioteca 2: existe. Biblioteca 3: no existe (disco desconectado).
        let lib2 = dir.0.join("Lib2");
        dir.escribir(
            "Lib2/steamapps/appmanifest_220.acf",
            acf("220", "Half-Life 2", "Half-Life 2", "4").as_bytes(),
        );
        let libraryfolders = format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} "2" {{ "path" "Z:\\NoExiste" }} }}"#,
            steam.to_string_lossy().replace('\\', "\\\\"),
            lib2.to_string_lossy().replace('\\', "\\\\"),
        );
        dir.escribir(
            &format!("{sa}/libraryfolders.vdf"),
            libraryfolders.as_bytes(),
        );

        let juegos = juegos_en(&steam).unwrap();
        // Las dos bibliotecas que existen; la desconectada se saltó sin error.
        assert_eq!(
            juegos.iter().map(|j| j.appid.as_str()).collect::<Vec<_>>(),
            ["220", "400"]
        );
    }

    #[test]
    fn libraryfolders_existe_pero_no_se_interpreta_es_fallo_steam() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("Steam");
        dir.escribir(
            "Steam/steamapps/appmanifest_400.acf",
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        // Existe pero es basura (sin la clave libraryfolders): no "solo la
        // principal", sino FALLO_STEAM (la lista saldría incompleta sin aviso).
        dir.escribir("Steam/steamapps/libraryfolders.vdf", b"esto no es un vdf");
        assert!(juegos_en(&steam).unwrap_err().es(ErrorApp::FALLO_STEAM));
    }

    #[test]
    fn appid_repetido_en_dos_bibliotecas_una_sola_vez() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("Steam");
        dir.escribir(
            "Steam/steamapps/appmanifest_400.acf",
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        let lib2 = dir.0.join("Lib2");
        dir.escribir(
            "Lib2/steamapps/appmanifest_400.acf",
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        let libraryfolders = format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} }}"#,
            steam.to_string_lossy().replace('\\', "\\\\"),
            lib2.to_string_lossy().replace('\\', "\\\\"),
        );
        dir.escribir(
            "Steam/steamapps/libraryfolders.vdf",
            libraryfolders.as_bytes(),
        );

        assert_eq!(juegos_en(&steam).unwrap().len(), 1);
    }

    #[test]
    fn sin_steamapps_principal_es_fallo_steam() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("SteamVacio");
        assert!(juegos_en(&steam).unwrap_err().es(ErrorApp::FALLO_STEAM));
    }

    #[test]
    fn steam_con_steamapps_pero_sin_juegos_es_lista_vacia() {
        let dir = CarpetaTemporal::nueva();
        let steam = dir.0.join("Steam");
        dir.escribir("Steam/steamapps/.marca", b"");
        assert!(juegos_en(&steam).unwrap().is_empty());
    }

    #[test]
    fn portada_prefiere_horizontal_y_usa_las_subcarpetas() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        let png = imagen_de_prueba(TipoImagen::Png, 200);
        let jpg = imagen_de_prueba(TipoImagen::Jpg, 200);
        // library_header está en una subcarpeta <hash>; la vertical, suelta.
        dir.escribir("librarycache/400/abc123/library_header.jpg", &png);
        dir.escribir("librarycache/400/library_600x900.jpg", &jpg);
        // El ícono (nombre de hash) nunca se usa.
        dir.escribir(
            "librarycache/400/0123456789012345678901234567890123456789.jpg",
            &imagen_de_prueba(TipoImagen::Jpg, 50),
        );

        assert_eq!(portada_en(&cache, "400"), Some(png));
    }

    #[test]
    fn portada_cae_a_la_vertical_si_no_hay_horizontal() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        let jpg = imagen_de_prueba(TipoImagen::Jpg, 120);
        dir.escribir("librarycache/400/library_600x900.jpg", &jpg);
        assert_eq!(portada_en(&cache, "400"), Some(jpg));
    }

    #[test]
    fn portada_salta_la_que_no_sirve_y_prueba_la_siguiente() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        // library_header no es imagen; header sí.
        dir.escribir("librarycache/400/library_header.jpg", b"texto, no imagen");
        let png = imagen_de_prueba(TipoImagen::Png, 80);
        dir.escribir("librarycache/400/header.jpg", &png);
        assert_eq!(portada_en(&cache, "400"), Some(png));
    }

    #[test]
    fn portada_demasiado_grande_no_se_usa() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        dir.escribir(
            "librarycache/400/library_header.jpg",
            &imagen_de_prueba(TipoImagen::Jpg, MAX_PORTADA + 1),
        );
        assert_eq!(portada_en(&cache, "400"), None);
    }

    #[test]
    fn portada_respaldo_header_suelto() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        let jpg = imagen_de_prueba(TipoImagen::Jpg, 90);
        dir.escribir("librarycache/400_header.jpg", &jpg);
        assert_eq!(portada_en(&cache, "400"), Some(jpg));
    }

    #[test]
    fn portada_sin_nada_es_none() {
        let dir = CarpetaTemporal::nueva();
        let cache = dir.0.join("librarycache");
        dir.escribir(
            "librarycache/otro/header.jpg",
            &imagen_de_prueba(TipoImagen::Png, 10),
        );
        assert_eq!(portada_en(&cache, "400"), None);
    }

    // ---------- Carpeta del juego (vigilancia por carpeta) ----------

    #[test]
    fn carpeta_de_appid_arma_common_installdir() {
        let dir = CarpetaTemporal::nueva();
        let steamapps = dir.0.join("Steam").join("steamapps");
        dir.escribir(
            "Steam/steamapps/appmanifest_400.acf",
            acf("400", "Portal", "Portal", "4").as_bytes(),
        );
        dir.escribir("Steam/steamapps/common/Portal/.marca", b"");

        assert_eq!(
            carpeta_de_appid(std::slice::from_ref(&steamapps), "400"),
            Some(steamapps.join("common").join("Portal"))
        );
        assert_eq!(carpeta_de_appid(&[steamapps], "999"), None);
    }

    #[test]
    fn carpeta_de_appid_none_si_installdir_inseguro_o_no_existe() {
        let dir = CarpetaTemporal::nueva();
        let steamapps = dir.0.join("steamapps");
        dir.escribir(
            "steamapps/appmanifest_1.acf",
            acf("1", "Malo", "..", "4").as_bytes(),
        );
        dir.escribir(
            "steamapps/appmanifest_2.acf",
            acf("2", "Fantasma", "Fantasma", "4").as_bytes(),
        );
        assert_eq!(
            carpeta_de_appid(std::slice::from_ref(&steamapps), "1"),
            None
        );
        assert_eq!(carpeta_de_appid(&[steamapps], "2"), None);
    }

    #[test]
    fn steamapps_de_incluye_las_bibliotecas_y_la_raiz_sin_repetir() {
        let dir = CarpetaTemporal::nueva();
        let raiz = dir.0.join("Steam");
        let lib2 = dir.0.join("Lib2");
        let libraryfolders = format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} }}"#,
            raiz.to_string_lossy().replace('\\', "\\\\"),
            lib2.to_string_lossy().replace('\\', "\\\\"),
        );
        dir.escribir(
            "Steam/steamapps/libraryfolders.vdf",
            libraryfolders.as_bytes(),
        );

        let dirs = steamapps_de(std::slice::from_ref(&raiz));
        assert!(dirs.contains(&raiz.join("steamapps")));
        assert!(dirs.contains(&lib2.join("steamapps")));
        assert_eq!(
            dirs.iter()
                .filter(|d| **d == raiz.join("steamapps"))
                .count(),
            1
        );
    }

    #[test]
    fn exes_en_carpeta_recorre_y_toma_solo_exe() {
        let dir = CarpetaTemporal::nueva();
        dir.escribir("juego/Portal.exe", b"x");
        dir.escribir("juego/leeme.txt", b"x");
        dir.escribir("juego/bin/helper.exe", b"x");
        dir.escribir("juego/EasyAntiCheat.exe", b"x");

        let mut exes = exes_en_carpeta(&dir.0.join("juego"));
        exes.sort();
        assert_eq!(exes, vec!["EasyAntiCheat.exe", "Portal.exe", "helper.exe"]);
        assert_eq!(exes_sin_ayudantes(exes), vec!["helper.exe", "Portal.exe"]);
    }

    #[test]
    fn exes_en_carpeta_respeta_el_tope_de_niveles() {
        let dir = CarpetaTemporal::nueva();
        // Muy hondo (más allá del tope de niveles): no se alcanza.
        dir.escribir("j/a/b/c/d/e/f/g/h/hondo.exe", b"x");
        dir.escribir("j/cerca.exe", b"x");
        let exes = exes_en_carpeta(&dir.0.join("j"));
        assert!(exes.contains(&"cerca.exe".to_string()));
        assert!(!exes.contains(&"hondo.exe".to_string()), "{exes:?}");
    }
}
