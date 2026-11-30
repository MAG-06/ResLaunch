// Funciones puras para errores (sin invoke ni React).

import { CODIGOS, type ErrorApp } from "./tipos";

export const MENSAJE_DESCONOCIDO = "Ocurrió un error inesperado. Inténtalo de nuevo.";

export function esErrorApp(valor: unknown): valor is ErrorApp {
  if (typeof valor !== "object" || valor === null) return false;
  const v = valor as Record<string, unknown>;
  return (
    typeof v.codigo === "string" &&
    v.codigo.length > 0 &&
    typeof v.mensaje === "string" &&
    v.mensaje.length > 0
  );
}

/**
 * Convierte cualquier cosa que lance `invoke` (o el propio front) en un
 * `ErrorApp`. Si no tiene la forma `{codigo, mensaje}`, devuelve
 * `DESCONOCIDO` con un mensaje genérico (nunca el detalle crudo).
 */
export function normalizarError(error: unknown): ErrorApp {
  if (esErrorApp(error)) {
    return { codigo: error.codigo, mensaje: error.mensaje };
  }
  console.error("[api] error con forma inesperada:", error);
  return { codigo: CODIGOS.DESCONOCIDO, mensaje: MENSAJE_DESCONOCIDO };
}
