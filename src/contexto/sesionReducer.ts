// Reducer puro de la sesión (sin invoke ni React): se puede probar solo.
//
// La verdad la tiene Rust: `sesion` siempre es la última `Sesion` leída o
// devuelta por un comando. Los eventos solo agregan lo que `Sesion` no dice
// (si el juego ya apareció) y avisan que hay que volver a leer. Así la barra
// también cambia cuando la sesión empieza sin pasar por la UI.

import type { ErrorApp, EstadoSesion, Sesion } from "../modelo/tipos";

/**
 * Juego de la sesión activa. `detectado`:
 * - `false`: esperando el juego (todavía no llegó `juego-detectado`);
 * - `true`: el juego apareció;
 * - `null`: no se sabe (React se montó con la sesión de juego ya empezada).
 */
export interface JuegoEnCurso {
  id: string;
  detectado: boolean | null;
}

export interface EstadoReducer {
  /** `null` mientras carga o si no se pudo leer. */
  sesion: Sesion | null;
  estado: EstadoSesion;
  juego: JuegoEnCurso | null;
  /** Último error (de un comando o de un evento). Se limpia al empezar otra acción. */
  error: ErrorApp | null;
  /** Último `motivo` de `modo-restaurado` (solo para mostrar). */
  ultimoMotivo: string | null;
  /**
   * Sube cada vez que el modo del monitor pudo cambiar. La vista vuelve a
   * leer el modo actual cuando cambia.
   */
  marcaPantalla: number;
}

export type Accion =
  | { tipo: "inicio"; transitorio: EstadoSesion }
  | { tipo: "accion-ok"; sesion: Sesion }
  | { tipo: "accion-fallo"; error: ErrorApp }
  | { tipo: "sesion-leida"; sesion: Sesion }
  | { tipo: "lectura-fallo"; error: ErrorApp }
  | { tipo: "sesion-iniciada"; juegoId: string }
  | { tipo: "juego-detectado"; juegoId: string }
  | { tipo: "juego-cerrado"; juegoId: string }
  | { tipo: "modo-restaurado"; motivo: string }
  | { tipo: "error-evento"; error: ErrorApp; enCurso: boolean };

export const INICIAL: EstadoReducer = {
  sesion: null,
  estado: "idle",
  juego: null,
  error: null,
  ultimoMotivo: null,
  marcaPantalla: 0,
};

function esTransitorio(estado: EstadoSesion): boolean {
  return estado === "aplicando" || estado === "restaurando";
}

/**
 * Juego que corresponde a `sesion`. Si es el mismo que ya se conocía, se
 * conserva `detectado` (p. ej. `juego-detectado` llegó antes que la
 * respuesta de `jugar`); si no, se usa `siNuevo`.
 */
function juegoPara(
  sesion: Sesion,
  anterior: JuegoEnCurso | null,
  siNuevo: boolean | null,
): JuegoEnCurso | null {
  if (!sesion.activa || sesion.juego_id === null) return null;
  if (anterior && anterior.id === sesion.juego_id) return anterior;
  return { id: sesion.juego_id, detectado: siNuevo };
}

function estadoDe(sesion: Sesion): EstadoSesion {
  return sesion.activa ? "jugando" : "idle";
}

/**
 * Empezó una sesión de juego (aunque `jugar` no haya salido de la UI): un
 * error anterior ya no vale, y el estado lo vuelve a poner la próxima lectura
 * de `estado_sesion`. Con una acción en curso no se toca nada: decide su
 * respuesta.
 */
function sinErrorViejo(s: EstadoReducer): Pick<EstadoReducer, "estado" | "error"> {
  if (esTransitorio(s.estado)) return { estado: s.estado, error: s.error };
  const estado = s.estado === "error" ? (s.sesion ? estadoDe(s.sesion) : "idle") : s.estado;
  return { estado, error: null };
}

export function reducir(s: EstadoReducer, a: Accion): EstadoReducer {
  switch (a.tipo) {
    case "inicio":
      return { ...s, estado: a.transitorio, error: null, ultimoMotivo: null };

    case "accion-ok":
      return {
        ...s,
        sesion: a.sesion,
        estado: estadoDe(a.sesion),
        // Respuesta de `jugar`: el juego se acaba de abrir, todavía no apareció.
        juego: juegoPara(a.sesion, s.juego, false),
        marcaPantalla: s.marcaPantalla + 1,
      };

    case "accion-fallo":
      return { ...s, estado: "error", error: a.error, marcaPantalla: s.marcaPantalla + 1 };

    case "sesion-leida":
      return {
        ...s,
        sesion: a.sesion,
        // Una acción en curso o un error visible no se pisan con una lectura.
        estado: esTransitorio(s.estado) || s.estado === "error" ? s.estado : estadoDe(a.sesion),
        juego: juegoPara(a.sesion, s.juego, null),
      };

    case "lectura-fallo":
      return { ...s, sesion: null, estado: "error", error: a.error, juego: null };

    case "sesion-iniciada":
      return {
        ...s,
        ...sinErrorViejo(s),
        juego: s.juego?.id === a.juegoId ? s.juego : { id: a.juegoId, detectado: false },
        marcaPantalla: s.marcaPantalla + 1,
      };

    case "juego-detectado":
      return { ...s, ...sinErrorViejo(s), juego: { id: a.juegoId, detectado: true } };

    case "juego-cerrado":
      return s.juego?.id === a.juegoId ? { ...s, juego: { ...s.juego, detectado: false } } : s;

    case "modo-restaurado":
      return { ...s, juego: null, ultimoMotivo: a.motivo, marcaPantalla: s.marcaPantalla + 1 };

    case "error-evento":
      return {
        ...s,
        error: a.error,
        // Si hay una acción en curso, su resultado decide el estado.
        estado: a.enCurso ? s.estado : "error",
        marcaPantalla: s.marcaPantalla + 1,
      };
  }
}

/** ¿Hay una sesión de juego activa? (no una de "Aplicar"). */
export function esSesionDeJuego(sesion: Sesion | null): boolean {
  return sesion?.activa === true && sesion.juego_id !== null;
}

/**
 * ¿Detener tiene que pedir confirmación? Sí si el juego ya apareció o si no
 * se sabe (por las dudas). No si todavía se está esperando el juego.
 */
export function detenerPideConfirmacion(sesion: Sesion | null, juego: JuegoEnCurso | null): boolean {
  if (!esSesionDeJuego(sesion)) return false;
  return juego?.detectado !== false;
}
