// Tipos del contrato con el backend. Las respuestas y los payloads de Rust llegan en snake_case.

export interface Modo {
  ancho: number;
  alto: number;
  hz: number;
}

export interface Monitor {
  id: string;
  nombre: string;
  principal: boolean;
  modo_actual: Modo;
}

/** En la sesión inactiva, todo lo que no es `activa` llega en `null`. */
export interface Sesion {
  activa: boolean;
  juego_id: string | null;
  monitor_id: string | null;
  modo_original: Modo | null;
  modo_aplicado: Modo | null;
  /** ISO 8601 (UTC). */
  iniciada: string | null;
}

/**
 * Error del backend. React decide por `codigo` y muestra `mensaje`;
 * nunca lee `mensaje` para decidir. `codigo` es `string` porque la
 * lista de códigos no está cerrada.
 */
export interface ErrorApp {
  codigo: string;
  mensaje: string;
}

/** Códigos conocidos (pueden llegar otros). */
export const CODIGOS = {
  MONITOR_NO_EXISTE: "MONITOR_NO_EXISTE",
  MODO_NO_SOPORTADO: "MODO_NO_SOPORTADO",
  FALLO_APLICAR_MODO: "FALLO_APLICAR_MODO",
  SESION_ACTIVA: "SESION_ACTIVA",
  FALLO_RESTAURAR: "FALLO_RESTAURAR",
  DATOS_INVALIDOS: "DATOS_INVALIDOS",
  FALLO_GUARDAR: "FALLO_GUARDAR",
  JUEGO_NO_EXISTE: "JUEGO_NO_EXISTE",
  EXE_NO_EXISTE: "EXE_NO_EXISTE",
  FALLO_ABRIR_JUEGO: "FALLO_ABRIR_JUEGO",
  PROCESO_NO_DETECTADO: "PROCESO_NO_DETECTADO",
  /** Editar o borrar el juego de la sesión activa. */
  JUEGO_EN_USO: "JUEGO_EN_USO",
  /** Lo pone el front cuando el error no tiene la forma `{codigo, mensaje}`. */
  DESCONOCIDO: "DESCONOCIDO",
} as const;

/**
 * Estados de la sesión en la UI. "jugando" = hay una sesión activa (de juego o
 * de "Aplicar"); dentro de una de juego, `detectado` dice si el juego ya apareció.
 */
export type EstadoSesion = "idle" | "aplicando" | "jugando" | "restaurando" | "error";

/** Modo que un juego pide en un monitor. */
export interface Perfil {
  monitor_id: string;
  ancho: number;
  alto: number;
  hz: number;
}

export interface Juego {
  id: string;
  nombre: string;
  ruta_exe: string;
  argumentos: string;
  proceso_vigilar: string;
  portada: string | null;
  perfil: Perfil;
  /** ISO 8601 (UTC). */
  creado: string;
  /** ISO 8601 (UTC). */
  actualizado: string;
}

/**
 * Lo que se manda a `guardar_juego`. Sin `id` (o `null` / `""`) = crear.
 * El backend pone `id`, `creado` y `actualizado`, e ignora `portada`.
 * Los números tienen que ir como números: con otro tipo, Tauri rechaza.
 */
export interface JuegoEntrada {
  id?: string | null;
  nombre: string;
  ruta_exe: string;
  argumentos: string;
  proceso_vigilar: string;
  perfil: Perfil;
}

// ---------- Payloads de eventos ----------

/** `sesion-iniciada` */
export interface SesionIniciada {
  juego_id: string;
  monitor_id: string;
  modo_aplicado: Modo;
}

/** `juego-detectado` */
export interface JuegoDetectado {
  juego_id: string;
  pid: number;
}

/** `juego-cerrado` */
export interface JuegoCerrado {
  juego_id: string;
}

/**
 * `modo-restaurado`. `motivo`: `juego_cerrado`, `detener`, `arranque` o
 * `error`. Es `string` porque la lista no es cerrada.
 */
export interface ModoRestaurado {
  motivo: string;
  modo: Modo;
}

/** Un manejador por evento del contrato. El payload de `error` ya llega normalizado. */
export interface Manejadores {
  sesionIniciada: (p: SesionIniciada) => void;
  juegoDetectado: (p: JuegoDetectado) => void;
  juegoCerrado: (p: JuegoCerrado) => void;
  modoRestaurado: (p: ModoRestaurado) => void;
  error: (p: ErrorApp) => void;
}
