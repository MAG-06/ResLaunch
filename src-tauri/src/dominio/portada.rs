//! Portada de un juego: reglas puras (sin disco).
//!
//! - El tipo sale de los **primeros bytes**, nunca de la extensión: PNG,
//!   JPG o WebP. Máximo [`MAX_PORTADA`] bytes.
//! - En `games.json` se guarda la ruta **relativa** `portadas/<id>.<ext>`,
//!   con la extensión del tipo real.
//! - Una ruta absoluta o con `..` cuenta como "sin portada".
//! - Se manda al frontend como data URL (`data:image/png;base64,…`).

use std::fmt;

/// Tamaño máximo de una portada: 2 MiB.
pub const MAX_PORTADA: usize = 2 * 1024 * 1024;

/// Carpeta de las portadas, al lado de `games.json`.
pub const CARPETA_PORTADAS: &str = "portadas";

/// Tipos de imagen que se aceptan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoImagen {
    Png,
    Jpg,
    Webp,
}

impl TipoImagen {
    pub const TODOS: [TipoImagen; 3] = [TipoImagen::Png, TipoImagen::Jpg, TipoImagen::Webp];

    /// Extensión del archivo guardado (sin punto).
    pub fn extension(self) -> &'static str {
        match self {
            TipoImagen::Png => "png",
            TipoImagen::Jpg => "jpg",
            TipoImagen::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            TipoImagen::Png => "image/png",
            TipoImagen::Jpg => "image/jpeg",
            TipoImagen::Webp => "image/webp",
        }
    }
}

/// Por qué una imagen no sirve (solo para el registro técnico; al
/// frontend siempre le llega `IMAGEN_INVALIDA`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoImagen {
    Vacia,
    Grande,
    TipoDesconocido,
}

impl fmt::Display for MotivoImagen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MotivoImagen::Vacia => "el archivo está vacío",
            MotivoImagen::Grande => "pasa de 2 MB",
            MotivoImagen::TipoDesconocido => "no es PNG, JPG ni WebP",
        })
    }
}

const FIRMA_PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const FIRMA_JPG: [u8; 3] = [0xFF, 0xD8, 0xFF];

/// Tipo por los primeros bytes, o `None` si no es ninguno de los tres.
/// WebP = `RIFF` + 4 bytes de tamaño + `WEBP`.
pub fn detectar_tipo(bytes: &[u8]) -> Option<TipoImagen> {
    if bytes.starts_with(&FIRMA_PNG) {
        Some(TipoImagen::Png)
    } else if bytes.starts_with(&FIRMA_JPG) {
        Some(TipoImagen::Jpg)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(TipoImagen::Webp)
    } else {
        None
    }
}

/// Revisa tamaño y tipo.
pub fn revisar_imagen(bytes: &[u8]) -> Result<TipoImagen, MotivoImagen> {
    if bytes.is_empty() {
        return Err(MotivoImagen::Vacia);
    }
    if bytes.len() > MAX_PORTADA {
        return Err(MotivoImagen::Grande);
    }
    detectar_tipo(bytes).ok_or(MotivoImagen::TipoDesconocido)
}

/// Bytes que empiezan como `tipo` y completan `largo` (para los tests).
#[cfg(test)]
pub fn imagen_de_prueba(tipo: TipoImagen, largo: usize) -> Vec<u8> {
    let mut bytes = match tipo {
        TipoImagen::Png => FIRMA_PNG.to_vec(),
        TipoImagen::Jpg => FIRMA_JPG.to_vec(),
        TipoImagen::Webp => b"RIFF\x10\x00\x00\x00WEBPVP8 ".to_vec(),
    };
    bytes.resize(largo.max(bytes.len()), 0x42);
    bytes
}

/// `true` si `ruta` es relativa y no sale de la carpeta de datos: no vacía,
/// sin raíz (`\`, `/`, `\\servidor`, `\\?\`), sin unidad ni `:` (tampoco
/// flujos alternativos) y sin tramos `..`. Acepta `\` y `/`, y da lo mismo
/// en cualquier sistema.
pub fn ruta_relativa_segura(ruta: &str) -> bool {
    !ruta.is_empty()
        && !ruta.starts_with(['\\', '/'])
        && !ruta.contains(':')
        && !ruta.split(['\\', '/']).any(|tramo| tramo.trim() == "..")
}

/// Nombres que Windows reserva para dispositivos (también con extensión).
const RESERVADOS: [&str; 4] = ["con", "prn", "aux", "nul"];

/// `true` si `id` sirve como nombre de archivo: 1 a 128 caracteres de
/// `A-Z a-z 0-9 - _` y que no sea un nombre reservado de Windows (`con`,
/// `com1`, `lpt1`…). Los UUID y los `id` escritos a mano tipo `charmap`
/// pasan.
pub fn id_sirve_para_archivo(id: &str) -> bool {
    let caracteres_validos = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !caracteres_validos {
        return false;
    }
    let minuscula = id.to_ascii_lowercase();
    let es_puerto = minuscula.len() == 4
        && (minuscula.starts_with("com") || minuscula.starts_with("lpt"))
        && minuscula.as_bytes()[3].is_ascii_digit();
    !RESERVADOS.contains(&minuscula.as_str()) && !es_puerto
}

/// `"portadas/<id>.<ext>"`, lo que se guarda en `games.json`.
pub fn ruta_portada(id: &str, tipo: TipoImagen) -> String {
    format!("{CARPETA_PORTADAS}/{id}.{}", tipo.extension())
}

/// Si `ruta` es una de las que arma [`ruta_portada`] para ese `id` (con `/`
/// o `\`), su tipo. Para todo lo demás (escrita a mano, absoluta, de otro
/// juego), `None`.
pub fn tipo_de_ruta_propia(id: &str, ruta: Option<&str>) -> Option<TipoImagen> {
    let ruta = ruta?.replace('\\', "/");
    TipoImagen::TODOS
        .into_iter()
        .find(|&tipo| ruta == ruta_portada(id, tipo))
}

/// `data:<mime>;base64,<bytes>`.
pub fn data_url(tipo: TipoImagen, bytes: &[u8]) -> String {
    format!("data:{};base64,{}", tipo.mime(), base64(bytes))
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 estándar (RFC 4648, con `=` de relleno).
pub fn base64(bytes: &[u8]) -> String {
    let mut texto = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for grupo in bytes.chunks(3) {
        let b = [
            grupo[0],
            grupo.get(1).copied().unwrap_or(0),
            grupo.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= grupo.len() {
                let indice = (n >> (18 - 6 * i)) & 0x3F;
                texto.push(char::from(ALFABETO[indice as usize]));
            } else {
                texto.push('=');
            }
        }
    }
    texto
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imagen(tipo: TipoImagen, largo: usize) -> Vec<u8> {
        imagen_de_prueba(tipo, largo)
    }

    #[test]
    fn detecta_png_jpg_y_webp_por_los_bytes() {
        for tipo in TipoImagen::TODOS {
            assert_eq!(detectar_tipo(&imagen(tipo, 100)), Some(tipo));
            assert_eq!(revisar_imagen(&imagen(tipo, 100)), Ok(tipo));
        }
        // Lo justo: la firma sola.
        assert_eq!(detectar_tipo(&FIRMA_PNG), Some(TipoImagen::Png));
        assert_eq!(detectar_tipo(&FIRMA_JPG), Some(TipoImagen::Jpg));
        assert_eq!(detectar_tipo(b"RIFF\0\0\0\0WEBP"), Some(TipoImagen::Webp));
    }

    #[test]
    fn texto_vacio_y_firmas_incompletas_no_son_imagen() {
        assert_eq!(revisar_imagen(b""), Err(MotivoImagen::Vacia));
        assert_eq!(
            revisar_imagen(b"hola, soy un .png de mentira"),
            Err(MotivoImagen::TipoDesconocido)
        );
        for bytes in [
            &FIRMA_PNG[..7],
            &FIRMA_JPG[..2],
            b"RIFF\0\0\0\0WEB",
            b"RIFF\0\0\0\0WAVEfmt ",
            b"GIF89a......",
        ] {
            assert_eq!(detectar_tipo(bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn exactamente_2_mb_sirve_y_un_byte_mas_no() {
        assert_eq!(MAX_PORTADA, 2_097_152);
        assert_eq!(
            revisar_imagen(&imagen(TipoImagen::Png, MAX_PORTADA)),
            Ok(TipoImagen::Png)
        );
        assert_eq!(
            revisar_imagen(&imagen(TipoImagen::Png, MAX_PORTADA + 1)),
            Err(MotivoImagen::Grande)
        );
    }

    #[test]
    fn ruta_relativa_sin_salir_de_la_carpeta() {
        for buena in [
            "portadas/abc.png",
            r"portadas\abc.jpg",
            "abc.webp",
            "portadas/..abc.png",
            "portadas/a..b.png",
        ] {
            assert!(ruta_relativa_segura(buena), "{buena}");
        }
        for mala in [
            "",
            r"C:\Imagenes\x.png",
            "C:x.png",
            "c:/x.png",
            r"\x.png",
            "/x.png",
            r"\\servidor\carpeta\x.png",
            r"\\?\C:\x.png",
            "../x.png",
            r"portadas\..\..\x.png",
            "portadas/../x.png",
            "portadas/ .. /x.png",
            "..",
            "portadas/x.png:oculto",
        ] {
            assert!(!ruta_relativa_segura(mala), "{mala}");
        }
    }

    #[test]
    fn ids_que_sirven_para_nombre_de_archivo() {
        for bueno in [
            "charmap",
            "juego-demo",
            "mi_juego_2",
            "0f8fad5b-d9cb-469f-a165-70867728950e",
            "com",
            "com10",
            "console",
        ] {
            assert!(id_sirve_para_archivo(bueno), "{bueno}");
        }
        for malo in [
            "",
            "..",
            r"..\x",
            "a/b",
            "a:b",
            "con",
            "CON",
            "nul",
            "Com1",
            "lpt9",
            "con espacio",
            "ñandu",
            "a.b",
            &"x".repeat(129),
        ] {
            assert!(!id_sirve_para_archivo(malo), "{malo}");
        }
    }

    #[test]
    fn ruta_portada_y_su_tipo() {
        assert_eq!(ruta_portada("abc", TipoImagen::Png), "portadas/abc.png");
        assert_eq!(ruta_portada("abc", TipoImagen::Jpg), "portadas/abc.jpg");
        assert_eq!(ruta_portada("abc", TipoImagen::Webp), "portadas/abc.webp");
        assert_eq!(
            tipo_de_ruta_propia("abc", Some("portadas/abc.jpg")),
            Some(TipoImagen::Jpg)
        );
        assert_eq!(
            tipo_de_ruta_propia("abc", Some(r"portadas\abc.webp")),
            Some(TipoImagen::Webp)
        );
        for otra in [
            None,
            Some("portadas/otro.png"),
            Some(r"C:\abc.png"),
            Some("abc.png"),
            Some("portadas/abc.gif"),
        ] {
            assert_eq!(tipo_de_ruta_propia("abc", otra), None, "{otra:?}");
        }
    }

    #[test]
    fn base64_con_los_vectores_del_rfc_4648() {
        let casos = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (entrada, esperado) in casos {
            assert_eq!(base64(entrada.as_bytes()), esperado, "{entrada}");
        }
        // `+` y `/`.
        assert_eq!(base64(&[0xFB, 0xFF]), "+/8=");
    }

    #[test]
    fn base64_de_los_256_bytes() {
        let todos: Vec<u8> = (0..=255).collect();
        assert_eq!(
            base64(&todos),
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+P0BBQkNERUZHSElKS0xNTk9QUVJTVFVWV1hZWltcXV5fYGFiY2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6e3x9fn+AgYKDhIWGh4iJiouMjY6PkJGSk5SVlpeYmZqbnJ2en6ChoqOkpaanqKmqq6ytrq+wsbKztLW2t7i5uru8vb6/wMHCw8TFxsfIycrLzM3Oz9DR0tPU1dbX2Nna29zd3t/g4eLj5OXm5+jp6uvs7e7v8PHy8/T19vf4+fr7/P3+/w=="
        );
    }

    #[test]
    fn data_url_con_el_mime_del_tipo_real() {
        assert_eq!(
            data_url(TipoImagen::Png, b"foo"),
            "data:image/png;base64,Zm9v"
        );
        assert_eq!(
            data_url(TipoImagen::Jpg, b"f"),
            "data:image/jpeg;base64,Zg=="
        );
        assert_eq!(data_url(TipoImagen::Webp, b""), "data:image/webp;base64,");
    }
}
