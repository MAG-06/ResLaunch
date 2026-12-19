// ViewModel: los juegos instalados de Steam. Se piden una sola vez al abrir el
// editor (no por tecla); el buscador filtra en memoria la lista ya traída.

import { useCallback, useEffect, useRef, useState } from "react";

import { listarJuegosSteam } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { ErrorApp, JuegoSteam } from "../modelo/tipos";

export type EstadoSteam = "cargando" | "ok" | "sin_steam" | "fallo";

export interface Steam {
  estado: EstadoSteam;
  juegos: JuegoSteam[];
  /** Ruta de `steam.exe` (para armar el juego). `null` salvo en `ok`. */
  rutaSteam: string | null;
  /** El error de `fallo` (para mostrar `✕ FALLO_STEAM :: mensaje`). */
  error: ErrorApp | null;
  /** Vuelve a pedir la lista (para REINTENTAR tras `fallo`). */
  recargar: () => void;
}

export function useSteam(): Steam {
  const [estado, setEstado] = useState<EstadoSteam>("cargando");
  const [juegos, setJuegos] = useState<JuegoSteam[]>([]);
  const [rutaSteam, setRutaSteam] = useState<string | null>(null);
  const [error, setError] = useState<ErrorApp | null>(null);
  // Solo se aplica la respuesta de la lectura más nueva.
  const turno = useRef(0);

  const recargar = useCallback(async () => {
    const mio = ++turno.current;
    setEstado("cargando");
    try {
      const biblioteca = await listarJuegosSteam();
      if (mio !== turno.current) return;
      setError(null);
      if (biblioteca.estado === "sin_steam") {
        setEstado("sin_steam");
        setJuegos([]);
        setRutaSteam(null);
      } else {
        setEstado("ok");
        setJuegos(biblioteca.juegos);
        setRutaSteam(biblioteca.ruta_steam);
      }
    } catch (e) {
      if (mio !== turno.current) return;
      setEstado("fallo");
      setJuegos([]);
      setRutaSteam(null);
      setError(normalizarError(e));
    }
  }, []);

  useEffect(() => {
    void recargar();
    return () => {
      // Una respuesta que llegue después ya no corresponde.
      turno.current++;
    };
  }, [recargar]);

  return { estado, juegos, rutaSteam, error, recargar: () => void recargar() };
}
