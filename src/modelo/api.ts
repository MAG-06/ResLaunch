// ÚNICO lugar del front que llama a `invoke` y a `listen`.
// Argumentos en camelCase (Tauri los pasa a snake_case en Rust);
// respuestas y payloads en snake_case. Todo error sale normalizado a `ErrorApp`.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { normalizarError } from "./errores";
import type {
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

/** Quita el juego de la lista (no toca el juego en el disco). */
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
 * Se suscribe a los 5 eventos del contrato. Devuelve la función que quita
 * todo. Si un `listen` falla, quita los que sí se registraron y rechaza.
 */
export async function escuchar(m: Manejadores): Promise<() => void> {
  const pedidos: Promise<UnlistenFn>[] = [
    listen<SesionIniciada>("sesion-iniciada", (e) => m.sesionIniciada(e.payload)),
    listen<JuegoDetectado>("juego-detectado", (e) => m.juegoDetectado(e.payload)),
    listen<JuegoCerrado>("juego-cerrado", (e) => m.juegoCerrado(e.payload)),
    listen<ModoRestaurado>("modo-restaurado", (e) => m.modoRestaurado(e.payload)),
    listen<unknown>("error", (e) => m.error(normalizarError(e.payload))),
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

// ---------- Cierre de la ventana ----------

/**
 * Pide `confirmar()` antes de cerrar la ventana. Mientras esté puesto, Rust
 * no cierra la ventana solo: espera a que se llame a `destroy()`.
 *
 * Regla: **nunca** puede quedar una ventana que no se cierra. Si `confirmar`
 * lanza o `destroy` falla, se quita el listener (así el próximo cierre ya no
 * pasa por aquí) y se intenta `destroy()` igual.
 *
 * Devuelve la función que quita el listener.
 */
export async function pedirConfirmacionAlCerrar(
  confirmar: () => Promise<boolean>,
): Promise<() => void> {
  const ventana = getCurrentWindow();
  let quitar: UnlistenFn | null = null;
  const soltar = () => {
    quitar?.();
    quitar = null;
  };
  const cerrar = async () => {
    soltar();
    try {
      await ventana.destroy();
    } catch (error) {
      // Sin listener, el siguiente clic en la X cierra como siempre.
      console.error("[ventana] no se pudo cerrar:", error);
    }
  };

  quitar = await ventana.onCloseRequested(async (evento) => {
    evento.preventDefault();
    try {
      if (await confirmar()) await cerrar();
    } catch (error) {
      console.error("[ventana] falló la confirmación al cerrar:", error);
      await cerrar();
    }
  });
  return soltar;
}
