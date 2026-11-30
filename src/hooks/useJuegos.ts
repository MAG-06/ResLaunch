// ViewModel: lista de juegos (solo lectura; crear y editar juegos todavía no está).

import { useCallback, useEffect, useState } from "react";

import { listarJuegos } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { ErrorApp, Juego } from "../modelo/tipos";

export interface EstadoJuegos {
  juegos: Juego[];
  cargando: boolean;
  /** P. ej. `DATOS_INVALIDOS` si `games.json` está dañado: se muestra `mensaje`. */
  error: ErrorApp | null;
  recargar: () => Promise<void>;
}

export function useJuegos(): EstadoJuegos {
  const [juegos, setJuegos] = useState<Juego[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<ErrorApp | null>(null);

  const recargar = useCallback(async () => {
    setCargando(true);
    try {
      setJuegos(await listarJuegos());
      setError(null);
    } catch (e) {
      setJuegos([]);
      setError(normalizarError(e));
    } finally {
      setCargando(false);
    }
  }, []);

  useEffect(() => {
    void recargar();
  }, [recargar]);

  return { juegos, cargando, error, recargar };
}
