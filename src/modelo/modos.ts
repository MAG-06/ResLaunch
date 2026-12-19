// Funciones puras sobre modos (sin invoke ni React).

import type { Modo, Monitor } from "./tipos";

export function mismoModo(a: Modo | null | undefined, b: Modo | null | undefined): boolean {
  return !!a && !!b && a.ancho === b.ancho && a.alto === b.alto && a.hz === b.hz;
}

/** Clave estable para `<option value>` y comparaciones: "1440x1080@60". */
export function claveModo(modo: Modo): string {
  return `${modo.ancho}x${modo.alto}@${modo.hz}`;
}

/** "1440x1080 @ 60Hz". */
export function formatearModo(modo: Modo): string {
  return `${modo.ancho}x${modo.alto} @ ${modo.hz}Hz`;
}

/** "1440x1080@60" (barra de sesión y ventana angosta). */
export function formatearModoCorto(modo: Modo): string {
  return `${modo.ancho}x${modo.alto}@${modo.hz}`;
}

export function buscarPorClave(modos: Modo[], clave: string | null): Modo | null {
  if (clave === null) return null;
  return modos.find((m) => claveModo(m) === clave) ?? null;
}

/** "1440x1080 @ 144Hz" (perfil de un juego). */
export function formatearPerfil(perfil: Modo): string {
  return formatearModo(perfil);
}

/** Valor de `perfil.monitor_id` que significa "el monitor principal". */
export const MONITOR_PRINCIPAL = "principal";

/**
 * Monitor real de un `monitor_id`: `"principal"` → el marcado como principal
 * (o el primero); otro → el de ese `id`. `null` si no está conectado.
 */
export function resolverMonitor(monitores: Monitor[], monitorId: string): Monitor | null {
  if (monitorId === MONITOR_PRINCIPAL) {
    return monitores.find((m) => m.principal) ?? monitores[0] ?? null;
  }
  return monitores.find((m) => m.id === monitorId) ?? null;
}

/** `\\.\DISPLAY2` → `DISPLAY2`. */
function idCorto(id: string): string {
  return id.startsWith("\\\\.\\") ? id.slice(4) : id;
}

/**
 * Texto del monitor de un perfil en la tarjeta: "principal", "DISPLAY2" o
 * "no conectado". Sin la lista todavía, el id corto.
 */
export function nombreMonitorPerfil(
  monitores: Monitor[],
  monitorId: string,
  cargado: boolean,
): string {
  if (monitorId === MONITOR_PRINCIPAL) return "principal";
  if (monitores.some((m) => m.id === monitorId) || !cargado) return idCorto(monitorId);
  return "no conectado";
}

/**
 * Texto de un monitor en el selector del editor:
 * `\\.\DISPLAY1 · Principal (AOC 24G2)`; sin paréntesis si no hay modelo.
 */
export function etiquetaMonitor(monitor: Monitor): string {
  const rol = monitor.principal ? "Principal" : "Secundario";
  return monitor.modelo ? `${monitor.id} · ${rol} (${monitor.modelo})` : `${monitor.id} · ${rol}`;
}

/** Nombre del archivo de una ruta de Windows: `C:\Juegos\demo.exe` → `demo.exe`. */
export function nombreExe(ruta: string): string {
  const limpia = ruta.trim();
  const corte = Math.max(limpia.lastIndexOf("\\"), limpia.lastIndexOf("/"));
  return limpia.slice(corte + 1);
}

// ---------- NOOB: NORMAL y ESTIRADA 4:3 ----------

/** Ancho 4:3 para un alto dado: 1080 → 1440, 1200 → 1600. */
export function anchoEstirado43(alto: number): number {
  return Math.round((alto * 4) / 3);
}

/** NORMAL: el modo actual del monitor (no estira nada). */
export function modoNormal(monitor: Monitor): Modo {
  return monitor.modo_actual;
}

/**
 * ESTIRADA 4:3: el modo 4:3 con el mismo **alto** que el actual
 * (`round(alto*4/3) x alto`) y el Hz más alto que **no pase** el actual. Si ese
 * modo no existe en la lista del monitor, `null` (hay que crearlo en la GPU).
 */
export function modoEstirado43(modos: Modo[], actual: Modo): Modo | null {
  const ancho = anchoEstirado43(actual.alto);
  const candidatos = modos.filter((m) => m.ancho === ancho && m.alto === actual.alto);
  if (candidatos.length === 0) return null;
  const noMayores = candidatos.filter((m) => m.hz <= actual.hz);
  if (noMayores.length > 0) return noMayores.reduce((mejor, m) => (m.hz > mejor.hz ? m : mejor));
  // Todos pasan el Hz actual (raro): el más bajo.
  return candidatos.reduce((mejor, m) => (m.hz < mejor.hz ? m : mejor));
}

/**
 * Qué preset representa un modo guardado, para marcar el toggle. NORMAL gana
 * los empates (monitor que ya es 4:3 y los dos modos coinciden → NORMAL).
 * `null` = no es ni NORMAL ni ESTIRADA (ajuste de PRO, o sin monitor/modo).
 */
export function presetDe(
  modo: Modo | null,
  monitor: Monitor | null,
  modos: Modo[],
): "normal" | "estirada" | null {
  if (modo === null || monitor === null) return null;
  if (mismoModo(modo, modoNormal(monitor))) return "normal";
  const estirada = modoEstirado43(modos, monitor.modo_actual);
  if (estirada && mismoModo(modo, estirada)) return "estirada";
  return null;
}

/**
 * Preselección de NOOB para un juego nuevo: ESTIRADA 4:3 si el monitor la
 * ofrece; si no, NORMAL (el modo actual). Nunca es `null` si hay monitor, así
 * un juego nuevo nunca cae en "ajustes de PRO". Depende del monitor: al
 * cambiarlo (con el toggle sin tocar) se recalcula con el nuevo.
 */
export function preseleccionNoob(modos: Modo[], monitor: Monitor | null): Modo | null {
  if (monitor === null) return null;
  return modoEstirado43(modos, monitor.modo_actual) ?? modoNormal(monitor);
}
