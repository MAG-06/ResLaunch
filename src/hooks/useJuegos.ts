// ViewModel: lista de juegos, crear/editar, borrar, portadas y los diálogos
// para elegir el exe y la imagen.
//
// Después de guardar, borrar o cambiar una portada (salga bien o mal) se
// vuelve a leer la lista: la verdad la tiene Rust.

import { useCallback, useEffect, useRef, useState } from "react";

import {
  borrarJuego,
  elegirExe,
  elegirImagen,
  guardarJuego,
  listarJuegos,
  ponerPortada as ponerPortadaApi,
  ponerPortadaSteam as ponerPortadaSteamApi,
  quitarPortada as quitarPortadaApi,
} from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { ErrorApp, Juego, JuegoEntrada } from "../modelo/tipos";

export type Resultado<T> = { ok: true; valor: T } | { ok: false; error: ErrorApp };

export interface EstadoJuegos {
  juegos: Juego[];
  cargando: boolean;
  /** P. ej. `DATOS_INVALIDOS` si `games.json` está dañado: se muestra `mensaje`. */
  error: ErrorApp | null;
  /** Crea (sin `id`) o edita. El error vuelve al que llamó (para mostrarlo por campo). */
  guardar: (juego: JuegoEntrada) => Promise<Resultado<Juego>>;
  borrar: (id: string) => Promise<Resultado<null>>;
  /** Pone la imagen `ruta` como portada. Devuelve el juego actualizado. */
  ponerPortada: (id: string, ruta: string) => Promise<Resultado<Juego>>;
  /** Pone la portada de Steam (`appid`) del juego. Devuelve el juego actualizado. */
  ponerPortadaSteam: (id: string, appid: string) => Promise<Resultado<Juego>>;
  /** Quita la portada. Devuelve el juego actualizado. */
  quitarPortada: (id: string) => Promise<Resultado<Juego>>;
}

export function useJuegos(): EstadoJuegos {
  const [juegos, setJuegos] = useState<Juego[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<ErrorApp | null>(null);
  // Solo se aplica la respuesta de la lectura más nueva.
  const turno = useRef(0);

  const recargar = useCallback(async () => {
    const mio = ++turno.current;
    setCargando(true);
    try {
      const lista = await listarJuegos();
      if (mio !== turno.current) return;
      setJuegos(lista);
      setError(null);
    } catch (e) {
      if (mio !== turno.current) return;
      setJuegos([]);
      setError(normalizarError(e));
    } finally {
      if (mio === turno.current) setCargando(false);
    }
  }, []);

  useEffect(() => {
    void recargar();
  }, [recargar]);

  const guardar = useCallback(
    async (juego: JuegoEntrada): Promise<Resultado<Juego>> => {
      try {
        const guardado = await guardarJuego(juego);
        return { ok: true, valor: guardado };
      } catch (e) {
        return { ok: false, error: normalizarError(e) };
      } finally {
        await recargar();
      }
    },
    [recargar],
  );

  const borrar = useCallback(
    async (id: string): Promise<Resultado<null>> => {
      try {
        await borrarJuego(id);
        return { ok: true, valor: null };
      } catch (e) {
        return { ok: false, error: normalizarError(e) };
      } finally {
        await recargar();
      }
    },
    [recargar],
  );

  /** Corre `accion`, devuelve su resultado y después vuelve a leer la lista. */
  const conRecarga = useCallback(
    async <T,>(accion: () => Promise<T>): Promise<Resultado<T>> => {
      try {
        return { ok: true, valor: await accion() };
      } catch (e) {
        return { ok: false, error: normalizarError(e) };
      } finally {
        await recargar();
      }
    },
    [recargar],
  );

  const ponerPortada = useCallback(
    (id: string, ruta: string) => conRecarga(() => ponerPortadaApi(id, ruta)),
    [conRecarga],
  );

  const ponerPortadaSteam = useCallback(
    (id: string, appid: string) => conRecarga(() => ponerPortadaSteamApi(id, appid)),
    [conRecarga],
  );

  const quitarPortada = useCallback(
    (id: string) => conRecarga(() => quitarPortadaApi(id)),
    [conRecarga],
  );

  return {
    juegos,
    cargando,
    error,
    guardar,
    borrar,
    ponerPortada,
    ponerPortadaSteam,
    quitarPortada,
  };
}

export interface EstadoDialogo {
  /** Hay un diálogo abierto. */
  buscando: boolean;
  /** `valor: null` = se canceló o ya había un diálogo abierto (no cambiar nada). */
  buscar: () => Promise<Resultado<string | null>>;
}

/** Un diálogo de Windows para elegir un archivo. Un segundo clic mientras espera no hace nada. */
function useDialogo(abrir: () => Promise<string | null>): EstadoDialogo {
  const [buscando, setBuscando] = useState(false);
  const enCurso = useRef(false);

  const buscar = useCallback(async (): Promise<Resultado<string | null>> => {
    if (enCurso.current) return { ok: true, valor: null };
    enCurso.current = true;
    setBuscando(true);
    try {
      return { ok: true, valor: await abrir() };
    } catch (e) {
      return { ok: false, error: normalizarError(e) };
    } finally {
      enCurso.current = false;
      setBuscando(false);
    }
  }, [abrir]);

  return { buscando, buscar };
}

/** Diálogo para elegir el `.exe`. */
export function useElegirExe(): EstadoDialogo {
  return useDialogo(elegirExe);
}

/** Diálogo para elegir la imagen de la portada (PNG, JPG o WebP). */
export function useElegirImagen(): EstadoDialogo {
  return useDialogo(elegirImagen);
}
