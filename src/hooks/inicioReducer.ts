// Transiciones puras de la pantalla Ajustes (arranque con Windows). Sin React
// ni invoke: el hook `useInicio` maneja los turnos y las llamadas; aquí solo
// vive la máquina de estados, para que las reglas se lean de corrido.
//
// Reglas (del pedido):
// - Nada optimista: el switch refleja SOLO lo que respondió Rust.
// - Primera carga y REINTENTAR esperan sin switch (vista "cargando", marcador
//   "…"), nunca mostrando OFF.
// - Relectura por foco en silencio: no cambia la vista mientras va en vuelo; el
//   switch conserva el último estado. Al volver: bien → se actualiza;
//   mal → vista "error-lectura" (no se deja el estado viejo como si fuera real).
// - Dos errores separados (lectura y cambio). El error de cambio NO lo borra la
//   relectura que sigue a un cambio fallido; se borra en el siguiente intento de
//   cambio o en la siguiente relectura por foco que salga bien.

import type { ErrorApp } from "../modelo/tipos";

/** El estado real del arranque que responde Rust. */
export type ValorInicio = "activado" | "desactivado" | "bloqueado";

/** Qué se dibuja donde va el switch. */
export type VistaInicio = "cargando" | "listo" | "error-lectura";

export interface EstadoInicioUI {
  /** Último estado confiable que respondió Rust; `null` si todavía no hay uno. */
  valor: ValorInicio | null;
  vista: VistaInicio;
  /** Hay un `poner_inicio` en curso: el switch se ve pero ignora los clics. */
  guardando: boolean;
  /** Error de la última lectura que falló (se muestra en la vista "error-lectura"). */
  errorLectura: ErrorApp | null;
  /** Error del último cambio que falló (se muestra junto al switch). */
  errorCambio: ErrorApp | null;
}

export const INICIAL_INICIO: EstadoInicioUI = {
  valor: null,
  vista: "cargando",
  guardando: false,
  errorLectura: null,
  errorCambio: null,
};

export type AccionInicio =
  // Lectura inicial o REINTENTAR: a esperar sin switch.
  | { tipo: "cargar" }
  | { tipo: "cargar-ok"; valor: ValorInicio }
  | { tipo: "cargar-fallo"; error: ErrorApp }
  // Relectura por foco (en silencio).
  | { tipo: "foco-ok"; valor: ValorInicio }
  | { tipo: "foco-fallo"; error: ErrorApp }
  // Cambio con el switch.
  | { tipo: "guardar" }
  | { tipo: "guardar-ok"; valor: ValorInicio }
  | { tipo: "guardar-fallo"; error: ErrorApp }
  // Relectura automática del estado real tras un cambio que falló.
  | { tipo: "post-cambio-ok"; valor: ValorInicio }
  | { tipo: "post-cambio-fallo"; error: ErrorApp };

export function reducirInicio(estado: EstadoInicioUI, accion: AccionInicio): EstadoInicioUI {
  switch (accion.tipo) {
    // ---- Lectura inicial / REINTENTAR ----
    case "cargar":
      // A "…": no se muestra el estado viejo como si fuera real.
      return { ...estado, vista: "cargando", errorLectura: null };
    case "cargar-ok":
      return { ...estado, valor: accion.valor, vista: "listo", errorLectura: null };
    case "cargar-fallo":
      return { ...estado, vista: "error-lectura", errorLectura: accion.error };

    // ---- Relectura por foco ----
    case "foco-ok":
      // Una relectura por foco que sale bien sí borra el error de cambio.
      return {
        ...estado,
        valor: accion.valor,
        vista: "listo",
        errorLectura: null,
        errorCambio: null,
      };
    case "foco-fallo":
      // No se deja el estado viejo: pasa a la vista de error con REINTENTAR.
      return { ...estado, vista: "error-lectura", errorLectura: accion.error };

    // ---- Cambio con el switch ----
    case "guardar":
      // Nuevo intento: borra el error de cambio anterior.
      return { ...estado, guardando: true, errorCambio: null };
    case "guardar-ok":
      // La respuesta de `poner_inicio` ya es el estado releído.
      return {
        ...estado,
        valor: accion.valor,
        guardando: false,
        vista: "listo",
        errorLectura: null,
      };
    case "guardar-fallo":
      return { ...estado, guardando: false, errorCambio: accion.error };

    // ---- Relectura tras un cambio fallido (no toca el error de cambio) ----
    case "post-cambio-ok":
      return { ...estado, valor: accion.valor, vista: "listo", errorLectura: null };
    case "post-cambio-fallo":
      // Falló el cambio y también la relectura: gana el error de lectura.
      return { ...estado, vista: "error-lectura", errorLectura: accion.error };
  }
}

/** ¿El switch se ve encendido? Solo "activado"; "desactivado" y "bloqueado" van en OFF. */
export function inicioEncendido(valor: ValorInicio | null): boolean {
  return valor === "activado";
}
