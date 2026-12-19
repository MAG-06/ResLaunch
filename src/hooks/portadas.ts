// Portadas ya leídas, compartidas por toda la app (sin React).
//
// Cada portada puede ser texto grande (una imagen de 2 MB son unos 2,8 MB de
// texto), así que se piden de a una, en fila. Al llegar se decodifica una vez
// y se guardan dos miniaturas (la de la tarjeta y la del editor) con el mismo
// recorte que `object-fit: cover`; la original se descarta. Si el juego
// cambia (`actualizado` o `portada`), lo guardado ya no vale y se vuelve a pedir.

import { leerPortada, leerPortadaSteam } from "../modelo/api";
import type { Juego } from "../modelo/tipos";

/** Cuántas portadas se guardan como máximo (se descarta la usada hace más tiempo). */
const TOPE = 40;
/** Igual, pero para las portadas de Steam (caché aparte, su propio tope). */
const TOPE_STEAM = 60;

/** Tamaño en pantalla de cada portada, en px CSS (ver `Portada.css`). */
const CHICA = { ancho: 96, alto: 54 };
const GRANDE = { ancho: 220, alto: 124 };

/** Data URLs listas para mostrar. */
export interface Miniaturas {
  /** Tarjeta de la biblioteca (96×54). */
  chica: string;
  /** Editor (220×124). */
  grande: string;
}

interface Guardada {
  clave: string;
  /** `null` = el juego no tiene una portada que sirva. */
  mini: Miniaturas | null;
}

/** Por `id` de juego. El orden del `Map` es el de uso (la primera es la más vieja). */
const guardadas = new Map<string, Guardada>();
/** Pedidos en curso o en fila, por clave: dos pedidos iguales comparten la respuesta. */
const pendientes = new Map<string, Promise<Miniaturas | null>>();
/** Fila: cada pedido empieza cuando terminó el anterior. */
let fila: Promise<unknown> = Promise.resolve();

function claveDe(juego: Juego): string {
  return `${juego.id}|${juego.actualizado}|${juego.portada ?? ""}`;
}

function guardar(id: string, clave: string, mini: Miniaturas | null) {
  guardadas.delete(id);
  guardadas.set(id, { clave, mini });
  while (guardadas.size > TOPE) {
    const masVieja = guardadas.keys().next().value;
    if (masVieja === undefined) break;
    guardadas.delete(masVieja);
  }
}

/** Píxeles por px CSS de las miniaturas: 2 (3 en pantallas de más del 200 %). */
function densidad(): number {
  return Math.min(3, Math.max(2, Math.ceil(window.devicePixelRatio || 1)));
}

/**
 * El recorte centrado de `img` que cubre `ancho`×`alto` (lo mismo que hace
 * `object-fit: cover`). Si la imagen es más chica que eso, se devuelve `url`
 * tal cual: agrandarla aquí no la mejora.
 */
function recortar(img: HTMLImageElement, url: string, ancho: number, alto: number): string {
  const iw = img.naturalWidth;
  const ih = img.naturalHeight;
  const k = Math.max(ancho / iw, alto / ih);
  if (k >= 1) return url;
  const sw = ancho / k;
  const sh = alto / k;
  const canvas = document.createElement("canvas");
  canvas.width = ancho;
  canvas.height = alto;
  const ctx = canvas.getContext("2d");
  if (!ctx) return url;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, (iw - sw) / 2, (ih - sh) / 2, sw, sh, 0, 0, ancho, alto);
  const salida = canvas.toDataURL("image/webp", 0.9);
  // Suelta la memoria del canvas ya.
  canvas.width = 0;
  canvas.height = 0;
  return salida;
}

async function hacerMiniaturas(url: string): Promise<Miniaturas | null> {
  const img = new Image();
  img.decoding = "async";
  img.src = url;
  try {
    await img.decode();
  } catch {
    return null;
  }
  if (img.naturalWidth === 0 || img.naturalHeight === 0) return null;
  const d = densidad();
  const mini = {
    chica: recortar(img, url, CHICA.ancho * d, CHICA.alto * d),
    grande: recortar(img, url, GRANDE.ancho * d, GRANDE.alto * d),
  };
  img.src = "";
  return mini;
}

/**
 * Las miniaturas si ya se conocen: `Miniaturas`, `null` (no tiene o no
 * sirve) o `undefined` (todavía no se leyó).
 */
export function portadaConocida(juego: Juego): Miniaturas | null | undefined {
  if (juego.portada === null) return null;
  const g = guardadas.get(juego.id);
  if (!g || g.clave !== claveDe(juego)) return undefined;
  // Se usó: pasa al final (la más reciente).
  guardadas.delete(juego.id);
  guardadas.set(juego.id, g);
  return g.mini;
}

/**
 * Pide la portada (en fila, de a una) y arma sus miniaturas. Nunca rechaza:
 * si falla, queda como "sin portada" (se ve la inicial).
 */
export function pedirPortada(juego: Juego): Promise<Miniaturas | null> {
  const conocida = portadaConocida(juego);
  if (conocida !== undefined) return Promise.resolve(conocida);

  const clave = claveDe(juego);
  const enCurso = pendientes.get(clave);
  if (enCurso) return enCurso;

  const pedido = fila
    .then(() => leerPortada(juego.id))
    .then((url) => (url === null ? null : hacerMiniaturas(url)))
    .catch(() => null)
    .then((mini) => {
      guardar(juego.id, clave, mini);
      pendientes.delete(clave);
      return mini;
    });
  fila = pedido;
  pendientes.set(clave, pedido);
  return pedido;
}

// ---------- Portadas de Steam ----------
//
// Caché propia (por `appid`, su propio tope), para no tocar la de los juegos.
// La cola de a una (`fila`) sí es la misma: las portadas de Steam y las de los
// juegos no se piden todas juntas.

/** Por `appid` de Steam. Igual que `guardadas`, pero su propio tope. */
const guardadasSteam = new Map<string, Guardada>();

function guardarSteam(appid: string, mini: Miniaturas | null) {
  guardadasSteam.delete(appid);
  guardadasSteam.set(appid, { clave: appid, mini });
  while (guardadasSteam.size > TOPE_STEAM) {
    const masVieja = guardadasSteam.keys().next().value;
    if (masVieja === undefined) break;
    guardadasSteam.delete(masVieja);
  }
}

/** Las miniaturas de un `appid` si ya se conocen (igual que `portadaConocida`). */
export function portadaSteamConocida(appid: string): Miniaturas | null | undefined {
  const g = guardadasSteam.get(appid);
  if (!g) return undefined;
  // Se usó: pasa al final (la más reciente).
  guardadasSteam.delete(appid);
  guardadasSteam.set(appid, g);
  return g.mini;
}

/** Pide la portada de Steam (en la misma fila, de a una). Nunca rechaza. */
export function pedirPortadaSteam(appid: string): Promise<Miniaturas | null> {
  const conocida = portadaSteamConocida(appid);
  if (conocida !== undefined) return Promise.resolve(conocida);

  const clave = `steam:${appid}`;
  const enCurso = pendientes.get(clave);
  if (enCurso) return enCurso;

  const pedido = fila
    .then(() => leerPortadaSteam(appid))
    .then((url) => (url === null ? null : hacerMiniaturas(url)))
    .catch(() => null)
    .then((mini) => {
      guardarSteam(appid, mini);
      pendientes.delete(clave);
      return mini;
    });
  fila = pedido;
  pendientes.set(clave, pedido);
  return pedido;
}
