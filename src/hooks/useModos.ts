// ViewModel: monitor principal y sus modos.

import { useCallback, useEffect, useState } from "react";

import { listarModos, listarMonitores } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { ErrorApp, Modo, Monitor } from "../modelo/tipos";

export interface EstadoModos {
  /** Monitor principal (o el primero si ninguno viene marcado). `null` si no hay. */
  monitor: Monitor | null;
  /** Sin repetidos y de mayor a menor (así los da Rust). */
  modos: Modo[];
  cargando: boolean;
  error: ErrorApp | null;
  /** Vuelve a leer monitor, modo actual y modos (p. ej. tras aplicar o restaurar). */
  recargar: () => Promise<void>;
}

export function useModos(): EstadoModos {
  const [monitor, setMonitor] = useState<Monitor | null>(null);
  const [modos, setModos] = useState<Modo[]>([]);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<ErrorApp | null>(null);

  const recargar = useCallback(async () => {
    setCargando(true);
    try {
      const monitores = await listarMonitores();
      const principal = monitores.find((m) => m.principal) ?? monitores[0] ?? null;
      const lista = principal ? await listarModos(principal.id) : [];
      setMonitor(principal);
      setModos(lista);
      setError(null);
    } catch (e) {
      setError(normalizarError(e));
    } finally {
      setCargando(false);
    }
  }, []);

  useEffect(() => {
    void recargar();
  }, [recargar]);

  return { monitor, modos, cargando, error, recargar };
}
