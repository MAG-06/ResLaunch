// Funciones puras sobre modos (sin invoke ni React).

import type { Modo } from "./tipos";

export const OBJETIVO = { ancho: 1440, alto: 1080 } as const;

export function mismoModo(a: Modo | null | undefined, b: Modo | null | undefined): boolean {
  return !!a && !!b && a.ancho === b.ancho && a.alto === b.alto && a.hz === b.hz;
}

/** Clave estable para `<option value>` y comparaciones: "1440x1080@60". */
export function claveModo(modo: Modo): string {
  return `${modo.ancho}x${modo.alto}@${modo.hz}`;
}

/** "1440x1080 @ 60 Hz". */
export function formatearModo(modo: Modo): string {
  return `${modo.ancho}x${modo.alto} @ ${modo.hz} Hz`;
}

export function buscarPorClave(modos: Modo[], clave: string | null): Modo | null {
  if (clave === null) return null;
  return modos.find((m) => claveModo(m) === clave) ?? null;
}

/** Modos de 1440x1080 (de cualquier Hz). */
export function modosObjetivo(modos: Modo[]): Modo[] {
  return modos.filter((m) => m.ancho === OBJETIVO.ancho && m.alto === OBJETIVO.alto);
}

/**
 * Modo preseleccionado:
 * 1. 1440x1080 con el Hz actual del monitor, si existe.
 * 2. Si no, 1440x1080 con el Hz más alto disponible.
 * 3. Si no hay 1440x1080: el modo actual si está en la lista; si no, el primero.
 * 4. Lista vacía → `null`.
 */
export function elegirPreseleccion(modos: Modo[], actual: Modo | null | undefined): Modo | null {
  const objetivo = modosObjetivo(modos);
  if (objetivo.length > 0) {
    const conHzActual = actual ? objetivo.find((m) => m.hz === actual.hz) : undefined;
    if (conHzActual) return conHzActual;
    return objetivo.reduce((mejor, m) => (m.hz > mejor.hz ? m : mejor));
  }
  return modos.find((m) => mismoModo(m, actual)) ?? modos[0] ?? null;
}

/** "1440x1080 @ 144" (perfil de un juego). */
export function formatearPerfil(perfil: Modo): string {
  return `${perfil.ancho}x${perfil.alto} @ ${perfil.hz}`;
}
