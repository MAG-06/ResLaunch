// Funciones puras del formulario de un juego (sin invoke ni React).

import { MONITOR_PRINCIPAL, mismoModo } from "./modos";
import type { Juego, JuegoEntrada, Modo } from "./tipos";

/** Lo que el usuario está escribiendo en el editor. */
export interface Borrador {
  nombre: string;
  ruta_exe: string;
  argumentos: string;
  proceso_vigilar: string;
  /** `"principal"` o el id del monitor (`\\.\DISPLAYn`). */
  monitor_id: string;
  /** `null` = usar la preselección del monitor elegido. */
  modo: Modo | null;
}

/** Errores de validación del cliente, por campo. */
export interface ErroresBorrador {
  nombre?: string;
  ruta_exe?: string;
}

export function borradorVacio(): Borrador {
  return {
    nombre: "",
    ruta_exe: "",
    argumentos: "",
    proceso_vigilar: "",
    monitor_id: MONITOR_PRINCIPAL,
    modo: null,
  };
}

export function borradorDe(juego: Juego): Borrador {
  const { monitor_id, ancho, alto, hz } = juego.perfil;
  return {
    nombre: juego.nombre,
    ruta_exe: juego.ruta_exe,
    argumentos: juego.argumentos,
    proceso_vigilar: juego.proceso_vigilar,
    monitor_id,
    modo: { ancho, alto, hz },
  };
}

/** ¿Son iguales? (para saber si hay cambios sin guardar). */
export function mismoBorrador(a: Borrador, b: Borrador): boolean {
  const mismoModoONulo = (a.modo === null && b.modo === null) || mismoModo(a.modo, b.modo);
  return (
    a.nombre === b.nombre &&
    a.ruta_exe === b.ruta_exe &&
    a.argumentos === b.argumentos &&
    a.proceso_vigilar === b.proceso_vigilar &&
    a.monitor_id === b.monitor_id &&
    mismoModoONulo
  );
}

export function validarBorrador(b: Borrador): ErroresBorrador {
  const errores: ErroresBorrador = {};
  if (b.nombre.trim() === "") errores.nombre = "Escribe el nombre del juego.";
  if (b.ruta_exe.trim() === "") errores.ruta_exe = "Elige o escribe el programa.";
  return errores;
}

export function hayErrores(errores: ErroresBorrador): boolean {
  return errores.nombre !== undefined || errores.ruta_exe !== undefined;
}

/**
 * Arma lo que se manda a `guardar_juego`. `id` solo al editar. Los números
 * salen de `modo` (siempre `number`).
 */
export function aEntrada(b: Borrador, modo: Modo, id: string | null): JuegoEntrada {
  return {
    ...(id ? { id } : {}),
    nombre: b.nombre,
    ruta_exe: b.ruta_exe,
    argumentos: b.argumentos,
    proceso_vigilar: b.proceso_vigilar,
    perfil: { monitor_id: b.monitor_id, ancho: modo.ancho, alto: modo.alto, hz: modo.hz },
  };
}
