// Funciones puras sobre modos (sin invoke ni React).

import type { Modo, Monitor } from "./tipos";

const OBJETIVO = { ancho: 1440, alto: 1080 } as const;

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
