mod repo_juegos;
mod repo_portadas;
mod repo_sesion;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub use repo_juegos::RepoJuegosJson;
pub use repo_portadas::RepoPortadasDisco;
pub use repo_sesion::RepoSesionJson;

/// `<ruta>.tmp`, en la misma carpeta (así el renombrado es atómico).
pub(super) fn ruta_temporal(ruta: &Path) -> PathBuf {
    let mut nombre = OsString::from(ruta.as_os_str());
    nombre.push(".tmp");
    PathBuf::from(nombre)
}

/// Escritura atómica: crea la carpeta si falta, escribe `<ruta>.tmp`, lo
/// sincroniza a disco y lo renombra encima de `ruta`. Si algo falla, borra
/// el temporal y `ruta` queda como estaba.
pub(super) fn escribir_atomico(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    if let Some(carpeta) = ruta.parent()
        && !carpeta.as_os_str().is_empty()
    {
        fs::create_dir_all(carpeta)?;
    }
    let temporal = ruta_temporal(ruta);
    let resultado =
        escribir_y_sincronizar(&temporal, contenido).and_then(|()| fs::rename(&temporal, ruta));
    if resultado.is_err() {
        let _ = fs::remove_file(&temporal);
    }
    resultado
}

fn escribir_y_sincronizar(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    let mut archivo = File::create(ruta)?;
    archivo.write_all(contenido)?;
    archivo.sync_all()
}

/// `<ruta>.dañado`, en la misma carpeta.
pub(super) fn ruta_danada(ruta: &Path) -> PathBuf {
    let mut nombre = OsString::from(ruta.as_os_str());
    nombre.push(".dañado");
    PathBuf::from(nombre)
}

/// Copia `bytes` a `<ruta>.dañado` solo si no existe o es distinta.
/// `Ok(true)` si se escribió, `Ok(false)` si ya estaba igual.
pub(super) fn copiar_danado(ruta: &Path, bytes: &[u8]) -> io::Result<bool> {
    let copia = ruta_danada(ruta);
    if fs::read(&copia).is_ok_and(|actual| actual == bytes) {
        return Ok(false);
    }
    fs::write(&copia, bytes)?;
    Ok(true)
}

/// Quita el BOM UTF-8 del principio, si lo hay (lo agregan algunos
/// editores y PowerShell).
pub(super) fn sin_bom(texto: &str) -> &str {
    texto.strip_prefix('\u{feff}').unwrap_or(texto)
}
