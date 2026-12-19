// ÚNICO lugar del front que llama a `invoke` y a `listen`.
// Argumentos en camelCase (Tauri los pasa a snake_case en Rust);
// respuestas y payloads en snake_case. Todo error sale normalizado a `ErrorApp`.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { normalizarError } from "./errores";
import type {
  Avisos,
  BibliotecaSteam,
  EstadoAtajo,
  EstadoInicio,
  Juego,
  JuegoCerrado,
  JuegoEntrada,
  JuegoDetectado,
  Manejadores,
  Modo,
  ModoRestaurado,
  Monitor,
  Sesion,
  SesionIniciada,
  Ventana,
} from "./tipos";

async function llamar<T>(comando: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(comando, args);
  } catch (error) {
    throw normalizarError(error);
  }
}

// ---------- Comandos ----------

export function listarMonitores(): Promise<Monitor[]> {
  return llamar<Monitor[]>("listar_monitores");
}

export function listarModos(monitorId: string): Promise<Modo[]> {
  return llamar<Modo[]>("listar_modos", { monitorId });
}

export function aplicarModo(monitorId: string, modo: Modo): Promise<Sesion> {
  return llamar<Sesion>("aplicar_modo", { monitorId, modo });
}

export function restaurar(): Promise<Sesion> {
  return llamar<Sesion>("restaurar");
}

export function estadoSesion(): Promise<Sesion> {
  return llamar<Sesion>("estado_sesion");
}

/**
 * Avisos que se guardaron mientras no había ventana (última restauración,
 * último error y si quedó un "Salir" pendiente). React los pide al montar,
 * después de suscribirse a los eventos. Entrega una sola vez y, desde esta
 * llamada, Rust considera que React escucha. Nunca da error de negocio.
 */
export function tomarAvisos(): Promise<Avisos> {
  return llamar<Avisos>("tomar_avisos");
}

/** ¿Está activo el atajo de emergencia? (no da errores). */
export function estadoAtajo(): Promise<EstadoAtajo> {
  return llamar<EstadoAtajo>("estado_atajo");
}

/**
 * Cierra la app. Al cerrarse se restaura la pantalla si había una sesión
 * (el juego no se cierra).
 */
export function salir(): Promise<null> {
  return llamar<null>("salir");
}

/** Estado del arranque con Windows. Error: `FALLO_INICIO`. */
export function estadoInicio(): Promise<EstadoInicio> {
  return llamar<EstadoInicio>("estado_inicio");
}

/**
 * Prende (`true`) o apaga (`false`) el arranque con Windows y devuelve el
 * estado releído. Prender puede responder `bloqueado` (no es error). Error: `FALLO_INICIO`.
 */
export function ponerInicio(activo: boolean): Promise<EstadoInicio> {
  return llamar<EstadoInicio>("poner_inicio", { activo });
}

export function listarJuegos(): Promise<Juego[]> {
  return llamar<Juego[]>("listar_juegos");
}

/**
 * Crea (sin `id`) o edita un juego. Devuelve el juego como quedó guardado.
 * `juego` va en snake_case, igual que llega de `listar_juegos`.
 */
export function guardarJuego(juego: JuegoEntrada): Promise<Juego> {
  return llamar<Juego>("guardar_juego", { juego });
}

/** Quita el juego de la lista y su portada (no toca el juego en el disco). */
export function borrarJuego(id: string): Promise<null> {
  return llamar<null>("borrar_juego", { id });
}

/**
 * Abre el diálogo de Windows para elegir un `.exe`. `null` = se canceló o ya
 * había un diálogo abierto: no hay que cambiar nada.
 */
export function elegirExe(): Promise<string | null> {
  return llamar<string | null>("elegir_exe");
}

/**
 * Abre el diálogo de Windows para elegir una imagen (PNG, JPG o WebP).
 * `null` = se canceló o ya había un diálogo abierto.
 */
export function elegirImagen(): Promise<string | null> {
  return llamar<string | null>("elegir_imagen");
}

/**
 * Copia la imagen como portada del juego y devuelve el juego actualizado.
 * Se revisa la imagen primero: si no sirve, `IMAGEN_INVALIDA` (aunque el
 * juego tampoco exista).
 */
export function ponerPortada(id: string, ruta: string): Promise<Juego> {
  return llamar<Juego>("poner_portada", { id, ruta });
}

/** Quita la portada del juego (sin portada no es error). */
export function quitarPortada(id: string): Promise<Juego> {
  return llamar<Juego>("quitar_portada", { id });
}

/**
 * La portada como `data:image/...;base64,…`, o `null` si no tiene o el
 * archivo no sirve. Puede ser texto grande: pedir de a una.
 */
export function leerPortada(id: string): Promise<string | null> {
  return llamar<string | null>("leer_portada", { id });
}

// ---------- Steam ----------

/**
 * Juegos instalados de Steam. No falla con `sin_steam` (es un estado, no un
 * error). Error: `FALLO_STEAM` si Steam está pero no se puede leer su biblioteca.
 */
export function listarJuegosSteam(): Promise<BibliotecaSteam> {
  return llamar<BibliotecaSteam>("listar_juegos_steam");
}

/**
 * La portada de un juego de Steam como `data:image/...;base64,…`, o `null` si
 * no tiene una que sirva. Puede ser texto grande: pedir de a una.
 * Error: `DATOS_INVALIDOS` si `appid` no son solo dígitos.
 */
export function leerPortadaSteam(appid: string): Promise<string | null> {
  return llamar<string | null>("leer_portada_steam", { appid });
}

/**
 * Copia la portada de Steam del juego y devuelve el juego actualizado. Se
 * revisa primero el `appid`, después la imagen: errores `DATOS_INVALIDOS`
 * (appid), `IMAGEN_INVALIDA`, `JUEGO_NO_EXISTE`, `FALLO_GUARDAR`.
 */
export function ponerPortadaSteam(id: string, appid: string): Promise<Juego> {
  return llamar<Juego>("poner_portada_steam", { id, appid });
}

/**
 * Ventanas abiertas (título y proceso), para DETECTAR el proceso a vigilar. No
 * da errores: si algo sale mal, devuelve `[]`. Los títulos pueden traer datos
 * personales; no se guardan ni se registran en ningún lado.
 */
export function listarVentanas(): Promise<Ventana[]> {
  return llamar<Ventana[]>("listar_ventanas");
}

/** Aplica el perfil del juego, lo abre y empieza a vigilarlo. */
export function jugar(id: string): Promise<Sesion> {
  return llamar<Sesion>("jugar", { id });
}

/** Corta la vigilancia y restaura. Devuelve la sesión inactiva. */
export function detener(): Promise<Sesion> {
  return llamar<Sesion>("detener");
}

// ---------- Eventos ----------

/**
 * Se suscribe a los 6 eventos del contrato. Devuelve la función que quita
 * todo. Si un `listen` falla, quita los que sí se registraron y rechaza.
 */
export async function escuchar(m: Manejadores): Promise<() => void> {
  const pedidos: Promise<UnlistenFn>[] = [
    listen<SesionIniciada>("sesion-iniciada", (e) => m.sesionIniciada(e.payload)),
    listen<JuegoDetectado>("juego-detectado", (e) => m.juegoDetectado(e.payload)),
    listen<JuegoCerrado>("juego-cerrado", (e) => m.juegoCerrado(e.payload)),
    listen<ModoRestaurado>("modo-restaurado", (e) => m.modoRestaurado(e.payload)),
    listen<unknown>("error", (e) => m.error(normalizarError(e.payload))),
    listen<unknown>("salir-solicitado", () => m.salirSolicitado()),
  ];
  const resultados = await Promise.allSettled(pedidos);
  const quitar = resultados.flatMap((r) => (r.status === "fulfilled" ? [r.value] : []));
  const fallo = resultados.find((r) => r.status === "rejected");
  if (fallo) {
    quitar.forEach((f) => f());
    throw normalizarError(fallo.reason);
  }
  return () => quitar.forEach((f) => f());
}
