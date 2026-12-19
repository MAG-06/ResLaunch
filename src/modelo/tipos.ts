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
  /** Nombre del monitor según el EDID (p. ej. "AOC 24G2"), o `null` si no lo trae. Clonados: "A / B". */
  modelo: string | null;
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
  /**
   * Proceso del juego: `null` hasta que se detecta (y siempre en una sesión
   * de "Aplicar"). Si el juego se relanza, cambia.
   */
  pid: number | null;
}

/** Lo que responde `estado_atajo`. */
export interface EstadoAtajo {
  registrado: boolean;
  /** Para mostrar, p. ej. `"Ctrl+Alt+Shift+R"`. */
  combinacion: string;
}

/**
 * Lo que responden `estado_inicio` y `poner_inicio` (arranque con Windows).
 * `bloqueado` = la entrada existe pero Windows la tiene apagada (el usuario la
 * desactivó en el Administrador de tareas); la app no puede volver a prenderla.
 */
export interface EstadoInicio {
  estado: "activado" | "desactivado" | "bloqueado";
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
  /** No se pudo leer Steam, o el juego de Steam ya no está instalado. */
  FALLO_STEAM: "FALLO_STEAM",
  /** Editar o borrar el juego de la sesión activa. */
  JUEGO_EN_USO: "JUEGO_EN_USO",
  /** La imagen elegida para la portada no es PNG, JPG ni WebP, o pesa más de 2 MB. */
  IMAGEN_INVALIDA: "IMAGEN_INVALIDA",
  /** Falló leer o cambiar el arranque con Windows. */
  FALLO_INICIO: "FALLO_INICIO",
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
 * El backend pone `id`, `creado` y `actualizado`, e ignora `portada`
 * (la portada se pone y se quita aparte).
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

// ---------- Steam ----------

/** Un juego instalado de Steam. `appid` es el id de la app (solo dígitos). */
export interface JuegoSteam {
  appid: string;
  nombre: string;
}

/**
 * Respuesta de `listar_juegos_steam`. `sin_steam` (sin error) = no se encontró
 * Steam; entonces `ruta_steam` es `null` y `juegos` está vacío. `ok` con
 * `juegos` vacío = Steam está pero no hay juegos instalados.
 */
export interface BibliotecaSteam {
  estado: "ok" | "sin_steam";
  ruta_steam: string | null;
  juegos: JuegoSteam[];
}

// ---------- Ventanas (DETECTAR) ----------

/**
 * Una ventana abierta, para ayudar a elegir el proceso a vigilar. El `titulo`
 * puede traer datos personales: se muestra y se descarta, nunca se guarda ni
 * se registra.
 */
export interface Ventana {
  titulo: string;
  proceso: string;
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

/** Motivos conocidos de `modo-restaurado` (pueden llegar otros). */
export const MOTIVOS = {
  JUEGO_CERRADO: "juego_cerrado",
  DETENER: "detener",
  ARRANQUE: "arranque",
  ERROR: "error",
  /** El atajo de emergencia. */
  ATAJO: "atajo",
  /** "Restaurar pantalla" desde la bandeja. */
  RESTAURAR: "restaurar",
  /** Los datos de la sesión estaban dañados: se volvió al modo de Windows. */
  SESION_DANADA: "sesion_danada",
} as const;

/** `modo-restaurado`. `motivo` es `string` porque la lista no es cerrada (ver `MOTIVOS`). */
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
  /** "Salir" desde la bandeja con una sesión activa: hay que confirmar y llamar a `salir`. */
  salirSolicitado: () => void;
}

// ---------- Avisos (tomar_avisos) ----------

/**
 * La última restauración que se guardó mientras no había ventana. `de_juego`
 * va en snake_case (llega de Rust) y dice si la sesión que terminó era de un
 * juego (`true`) o de "Aplicar" (`false`).
 */
export interface RestauracionAviso {
  motivo: string;
  modo: Modo;
  de_juego: boolean;
}

/**
 * Lo que devuelve `tomar_avisos`: lo que pasó mientras React no escuchaba
 * (la ventana estaba destruida). Se pide una vez al montar, después de
 * suscribirse. `salir` = quedó un "Salir" pendiente desde la bandeja.
 */
export interface Avisos {
  salir: boolean;
  restauracion: RestauracionAviso | null;
  error: ErrorApp | null;
}
