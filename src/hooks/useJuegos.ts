// ViewModel: lista de juegos, crear/editar, borrar y elegir el exe.
//
// Después de guardar o borrar (salga bien o mal) se vuelve a leer la lista:
// la verdad la tiene Rust.

import { useCallback, useEffect, useRef, useState } from "react";

import { borrarJuego, elegirExe, guardarJuego, listarJuegos } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { ErrorApp, Juego, JuegoEntrada } from "../modelo/tipos";

export type Resultado<T> = { ok: true; valor: T } | { ok: false; error: ErrorApp };

export interface EstadoJuegos {
  juegos: Juego[];
  cargando: boolean;
  /** P. ej. `DATOS_INVALIDOS` si `games.json` está dañado: se muestra `mensaje`. */
  error: ErrorApp | null;
  recargar: () => Promise<void>;
  /** Crea (sin `id`) o edita. El error vuelve al que llamó (para mostrarlo por campo). */
  guardar: (juego: JuegoEntrada) => Promise<Resultado<Juego>>;
  borrar: (id: string) => Promise<Resultado<null>>;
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

  return { juegos, cargando, error, recargar, guardar, borrar };
}

export interface EstadoElegirExe {
  buscando: boolean;
  /** `valor: null` = se canceló o ya había un diálogo abierto (no cambiar nada). */
  buscar: () => Promise<Resultado<string | null>>;
}

/** Diálogo para elegir el exe. Un segundo clic mientras espera no hace nada. */
export function useElegirExe(): EstadoElegirExe {
  const [buscando, setBuscando] = useState(false);
  const enCurso = useRef(false);

  const buscar = useCallback(async (): Promise<Resultado<string | null>> => {
    if (enCurso.current) return { ok: true, valor: null };
    enCurso.current = true;
    setBuscando(true);
    try {
      return { ok: true, valor: await elegirExe() };
    } catch (e) {
      return { ok: false, error: normalizarError(e) };
    } finally {
      enCurso.current = false;
      setBuscando(false);
    }
  }, []);

  return { buscando, buscar };
}
