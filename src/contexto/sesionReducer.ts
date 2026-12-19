// Reducer puro de la sesión (sin invoke ni React): se puede probar solo.
//
// La verdad la tiene Rust: `sesion` siempre es la última `Sesion` leída o
// devuelta por un comando. Los eventos solo agregan lo que `Sesion` no dice
// (si el juego ya apareció) y avisan que hay que volver a leer. Así la barra
// también cambia cuando la sesión empieza sin pasar por la UI.

import { CODIGOS, type ErrorApp, type EstadoSesion, type Modo, type Sesion } from "../modelo/tipos";

/**
 * Juego de la sesión activa. `detectado`: `false` esperando el juego,
 * `true` el juego apareció (llegó `juego-detectado` o la sesión ya tiene `pid`).
 */
export interface JuegoEnCurso {
  id: string;
  detectado: boolean;
}

/** La última vez que se restauró la pantalla (solo para mostrar). */
export interface Restauracion {
  /** `motivo` de `modo-restaurado` (ver `MOTIVOS`; pueden llegar otros). */
  motivo: string;
  /** La sesión que terminó era de un juego (no de "Aplicar"). */
  deJuego: boolean;
}

/** Error de JUGAR: se muestra en la tarjeta de ese juego, no en la barra. */
export interface ErrorJugar {
  juegoId: string;
  error: ErrorApp;
}

export interface EstadoReducer {
  /** `null` mientras carga o si no se pudo leer. */
  sesion: Sesion | null;
  estado: EstadoSesion;
  juego: JuegoEnCurso | null;
  /** Último error (de un comando o de un evento). Se limpia al empezar otra acción. */
  error: ErrorApp | null;
  /** Último fallo de JUGAR. Se limpia al empezar otra acción. */
  errorJugar: ErrorJugar | null;
  /** Último `modo-restaurado`. Se limpia al empezar otra acción. */
  ultimaRestauracion: Restauracion | null;
  /**
   * `estado_sesion` respondió `DATOS_INVALIDOS`: los datos de la sesión están
   * dañados. La salida es Restaurar; mientras tanto no se puede jugar ni probar.
   */
  sesionIlegible: boolean;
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
  | { tipo: "jugar-fallo"; juegoId: string; error: ErrorApp }
  | { tipo: "sesion-leida"; sesion: Sesion }
  | { tipo: "lectura-fallo"; error: ErrorApp }
  | { tipo: "sesion-iniciada"; juegoId: string }
  | { tipo: "juego-detectado"; juegoId: string }
  | { tipo: "juego-cerrado"; juegoId: string }
  | { tipo: "modo-restaurado"; motivo: string }
  // Restauración guardada en el buzón (tomar_avisos): trae `deJuego` ya
  // resuelto por Rust, porque al montar la sesión ya está restaurada y no se
  // puede deducir del estado.
  | { tipo: "restauracion-aviso"; restauracion: Restauracion }
  | { tipo: "error-evento"; error: ErrorApp; enCurso: boolean };

export const INICIAL: EstadoReducer = {
  sesion: null,
  estado: "idle",
  juego: null,
  error: null,
  errorJugar: null,
  ultimaRestauracion: null,
  sesionIlegible: false,
  marcaPantalla: 0,
};

function esTransitorio(estado: EstadoSesion): boolean {
  return estado === "aplicando" || estado === "restaurando";
}

/**
 * Juego que corresponde a `sesion`. Con `pid`, el juego ya apareció. Sin
 * `pid`, si es el mismo juego que ya se conocía se conserva `detectado`
 * (p. ej. `juego-detectado` llegó antes que la respuesta de `jugar`); si no,
 * todavía se lo está esperando.
 */
function juegoPara(sesion: Sesion, anterior: JuegoEnCurso | null): JuegoEnCurso | null {
  if (!sesion.activa || sesion.juego_id === null) return null;
  if (sesion.pid !== null) return { id: sesion.juego_id, detectado: true };
  if (anterior && anterior.id === sesion.juego_id) return anterior;
  return { id: sesion.juego_id, detectado: false };
}

/**
 * ¿La sesión empezó o terminó respecto de la anterior? Entonces el modo del
 * monitor cambió y conviene volver a leerlo (una segunda vez si ya se leyó
 * con el evento: Windows puede tardar en informar el modo nuevo).
 */
function cambioActiva(anterior: Sesion | null, nueva: Sesion): boolean {
  return anterior !== null && anterior.activa !== nueva.activa;
}

function mismoModoONulo(a: Modo | null, b: Modo | null): boolean {
  if (a === null || b === null) return a === b;
  return a.ancho === b.ancho && a.alto === b.alto && a.hz === b.hz;
}

/** ¿Dicen lo mismo las dos lecturas de `estado_sesion`? */
function mismaSesion(a: Sesion | null, b: Sesion): boolean {
  return (
    a !== null &&
    a.activa === b.activa &&
    a.juego_id === b.juego_id &&
    a.monitor_id === b.monitor_id &&
    a.iniciada === b.iniciada &&
    a.pid === b.pid &&
    mismoModoONulo(a.modo_original, b.modo_original) &&
    mismoModoONulo(a.modo_aplicado, b.modo_aplicado)
  );
}

function mismoJuego(a: JuegoEnCurso | null, b: JuegoEnCurso | null): boolean {
  if (a === null || b === null) return a === b;
  return a.id === b.id && a.detectado === b.detectado;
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
function sinErrorViejo(
  s: EstadoReducer,
): Pick<EstadoReducer, "estado" | "error" | "errorJugar"> {
  if (esTransitorio(s.estado)) return { estado: s.estado, error: s.error, errorJugar: s.errorJugar };
  const estado = s.estado === "error" ? (s.sesion ? estadoDe(s.sesion) : "idle") : s.estado;
  return { estado, error: null, errorJugar: null };
}

export function reducir(s: EstadoReducer, a: Accion): EstadoReducer {
  switch (a.tipo) {
    case "inicio":
      return {
        ...s,
        estado: a.transitorio,
        error: null,
        errorJugar: null,
        ultimaRestauracion: null,
      };

    case "accion-ok":
      return {
        ...s,
        sesion: a.sesion,
        estado: estadoDe(a.sesion),
        juego: juegoPara(a.sesion, s.juego),
        sesionIlegible: false,
        marcaPantalla: s.marcaPantalla + 1,
      };

    case "accion-fallo":
      return { ...s, estado: "error", error: a.error, marcaPantalla: s.marcaPantalla + 1 };

    // La barra no muestra el error: vuelve al estado que diga la sesión.
    case "jugar-fallo":
      return {
        ...s,
        estado: s.sesion ? estadoDe(s.sesion) : "idle",
        errorJugar: { juegoId: a.juegoId, error: a.error },
        marcaPantalla: s.marcaPantalla + 1,
      };

    case "sesion-leida": {
      // Una acción en curso o un error visible no se pisan con una lectura.
      const estado =
        esTransitorio(s.estado) || s.estado === "error" ? s.estado : estadoDe(a.sesion);
      const juego = juegoPara(a.sesion, s.juego);
      const marcaPantalla = cambioActiva(s.sesion, a.sesion)
        ? s.marcaPantalla + 1
        : s.marcaPantalla;
      // Nada cambió (p. ej. la relectura al enfocar la ventana): el mismo
      // estado, así React no vuelve a dibujar nada.
      if (
        mismaSesion(s.sesion, a.sesion) &&
        estado === s.estado &&
        mismoJuego(juego, s.juego) &&
        !s.sesionIlegible &&
        marcaPantalla === s.marcaPantalla
      ) {
        return s;
      }
      return { ...s, sesion: a.sesion, estado, juego, sesionIlegible: false, marcaPantalla };
    }

    case "lectura-fallo":
      return {
        ...s,
        sesion: null,
        estado: "error",
        error: a.error,
        juego: null,
        sesionIlegible: a.error.codigo === CODIGOS.DATOS_INVALIDOS,
      };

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
      return {
        ...s,
        juego: null,
        ultimaRestauracion: {
          motivo: a.motivo,
          // Se mira antes de releer: la sesión que había es la que terminó.
          deJuego: s.juego !== null || esSesionDeJuego(s.sesion),
        },
        marcaPantalla: s.marcaPantalla + 1,
      };

    case "error-evento":
      return {
        ...s,
        error: a.error,
        // Si hay una acción en curso, su resultado decide el estado.
        estado: a.enCurso ? s.estado : "error",
        marcaPantalla: s.marcaPantalla + 1,
      };

    // Igual que `modo-restaurado` pero con `deJuego` ya resuelto (no se calcula
    // del estado). No toca `estado`: si ya había un error guardado junto con la
    // restauración, se conserva.
    case "restauracion-aviso":
      return {
        ...s,
        juego: null,
        ultimaRestauracion: a.restauracion,
        marcaPantalla: s.marcaPantalla + 1,
      };
  }
}

/** ¿Hay una sesión de juego activa? (no una de "Aplicar"). */
export function esSesionDeJuego(sesion: Sesion | null): boolean {
  return sesion?.activa === true && sesion.juego_id !== null;
}

/**
 * ¿Detener tiene que pedir confirmación? Solo si el juego ya apareció
 * (puede estar en pantalla completa). Esperando el juego, no.
 */
export function detenerPideConfirmacion(sesion: Sesion | null, juego: JuegoEnCurso | null): boolean {
  if (!esSesionDeJuego(sesion)) return false;
  return juego?.detectado === true;
}
