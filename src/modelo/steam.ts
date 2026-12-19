// Funciones puras de Steam en el front (sin invoke ni React).

import { nombreExe } from "./modos";

/**
 * El `appid` de un `-applaunch <appid>` en la línea de argumentos, o `null`.
 * Toma solo dígitos y no importan las mayúsculas ni lo que haya alrededor.
 */
export function appidDe(argumentos: string): string | null {
  const m = /(?:^|\s)-applaunch\s+(\d+)/i.exec(argumentos);
  return m ? m[1] : null;
}

/**
 * ¿El borrador apunta a un juego de Steam? Es `steam.exe` por nombre de archivo
 * (igual que Rust) y sus argumentos traen `-applaunch <appid>`.
 */
export function esJuegoSteam(rutaExe: string, argumentos: string): boolean {
  return nombreExe(rutaExe).toLowerCase() === "steam.exe" && appidDe(argumentos) !== null;
}

/**
 * El nombre tras elegir un juego de Steam: se llena solo si estaba vacío o si
 * todavía era el de otro juego de la lista elegido antes (`ultimoSteam`). Nunca
 * pisa un nombre escrito a mano.
 */
export function nombreTrasElegirSteam(
  actual: string,
  ultimoSteam: string | null,
  nuevo: string,
): string {
  if (actual.trim() === "" || (ultimoSteam !== null && actual === ultimoSteam)) return nuevo;
  return actual;
}

/** Launchers conocidos: nombre de archivo del `.exe` (en minúsculas) → su nombre. */
const LAUNCHERS: Record<string, string> = {
  "steam.exe": "Steam",
  "epicgameslauncher.exe": "Epic Games",
  "riotclientservices.exe": "Riot Client",
  "battle.net.exe": "Battle.net",
  "galaxyclient.exe": "GOG Galaxy",
  "upc.exe": "Ubisoft Connect",
  "ubisoftconnect.exe": "Ubisoft Connect",
  "eadesktop.exe": "EA app",
};

/** El launcher conocido de un `ruta_exe` (por nombre de archivo), o `null`. */
export function launcherConocido(rutaExe: string): string | null {
  return LAUNCHERS[nombreExe(rutaExe).toLowerCase()] ?? null;
}

/** ¿El programa es el cliente de Riot? (para el aviso del tiempo de JUGAR). */
export function esRiot(rutaExe: string): boolean {
  return nombreExe(rutaExe).toLowerCase() === "riotclientservices.exe";
}

/**
 * Qué decir bajo "Proceso a vigilar" cuando está vacío, según el programa:
 * - `steam`: con Steam se detecta solo (dejar vacío).
 * - `launcher`: un launcher conocido que no es Steam (conviene el .exe o DETECTAR).
 * - `directo`: un exe normal (vacío = se vigila ese exe).
 * - `null`: todavía no hay programa.
 */
export type AyudaProceso =
  | { tipo: "steam" }
  | { tipo: "launcher"; launcher: string }
  | { tipo: "directo"; exe: string }
  | null;

export function ayudaProceso(rutaExe: string, argumentos: string): AyudaProceso {
  if (rutaExe.trim() === "") return null;
  if (esJuegoSteam(rutaExe, argumentos)) return { tipo: "steam" };
  const launcher = launcherConocido(rutaExe);
  if (launcher !== null) return { tipo: "launcher", launcher };
  return { tipo: "directo", exe: nombreExe(rutaExe) };
}
