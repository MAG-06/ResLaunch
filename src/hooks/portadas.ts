// Portadas ya leídas, compartidas por toda la app (sin React).
//
// Cada portada puede ser texto grande (una imagen de 2 MB son unos 2,8 MB de
// texto), así que se piden de a una, en fila, y se guardan por juego. Si el
// juego cambia (`actualizado` o `portada`), la que estaba guardada ya no vale
// y se vuelve a pedir.

import { leerPortada } from "../modelo/api";
import type { Juego } from "../modelo/tipos";

/** Cuántas portadas se guardan como máximo (se descarta la usada hace más tiempo). */
const TOPE = 40;

interface Guardada {
  clave: string;
  /** `null` = el juego no tiene una portada que sirva. */
  url: string | null;
}

/** Por `id` de juego. El orden del `Map` es el de uso (la primera es la más vieja). */
const guardadas = new Map<string, Guardada>();
/** Pedidos en curso o en fila, por clave: dos pedidos iguales comparten la respuesta. */
const pendientes = new Map<string, Promise<string | null>>();
/** Fila: cada pedido empieza cuando terminó el anterior. */
let fila: Promise<unknown> = Promise.resolve();

function claveDe(juego: Juego): string {
  return `${juego.id}|${juego.actualizado}|${juego.portada ?? ""}`;
}

function guardar(id: string, clave: string, url: string | null) {
  guardadas.delete(id);
  guardadas.set(id, { clave, url });
  while (guardadas.size > TOPE) {
    const masVieja = guardadas.keys().next().value;
    if (masVieja === undefined) break;
    guardadas.delete(masVieja);
  }
}

/**
 * La portada si ya se conoce: `string` (data URL), `null` (no tiene o no
 * sirve) o `undefined` (todavía no se leyó).
 */
export function portadaConocida(juego: Juego): string | null | undefined {
  if (juego.portada === null) return null;
  const g = guardadas.get(juego.id);
  if (!g || g.clave !== claveDe(juego)) return undefined;
  // Se usó: pasa al final (la más reciente).
  guardadas.delete(juego.id);
  guardadas.set(juego.id, g);
  return g.url;
}

/**
 * Pide la portada (en fila, de a una). Nunca rechaza: si falla, queda como
 * "sin portada" (se ve la inicial).
 */
export function pedirPortada(juego: Juego): Promise<string | null> {
  const conocida = portadaConocida(juego);
  if (conocida !== undefined) return Promise.resolve(conocida);

  const clave = claveDe(juego);
  const enCurso = pendientes.get(clave);
  if (enCurso) return enCurso;

  const pedido = fila
    .then(() => leerPortada(juego.id))
    .catch(() => null)
    .then((url) => {
      guardar(juego.id, clave, url);
      pendientes.delete(clave);
      return url;
    });
  fila = pedido;
  pendientes.set(clave, pedido);
  return pedido;
}
