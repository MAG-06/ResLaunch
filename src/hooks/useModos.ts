// ViewModel: monitores conectados y modos del monitor elegido.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { listarModos, listarMonitores } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import { resolverMonitor } from "../modelo/modos";
import type { ErrorApp, Modo, Monitor } from "../modelo/tipos";

export interface EstadoModos {
  /** Principal primero, cada uno con su nombre ("Pantalla N"). */
  monitores: Monitor[];
  /** Monitor real de `monitorId`. `null` si no está conectado (o todavía no se leyó). */
  monitor: Monitor | null;
  /** Modos de `monitor`, sin repetidos y de mayor a menor (así los da Rust). */
  modos: Modo[];
  /** `true` mientras se lee. `false` ya con la lista (aunque haya fallado). */
  cargando: boolean;
  error: ErrorApp | null;
  /** Vuelve a leer monitores, modo actual y modos (p. ej. tras aplicar o restaurar). */
  recargar: () => Promise<void>;
}

/**
 * `monitorId`: `"principal"`, el id de un monitor, o `null` para leer solo
 * la lista de monitores (sin modos).
 */
export function useModos(monitorId: string | null): EstadoModos {
  const [monitores, setMonitores] = useState<Monitor[]>([]);
  // Los modos se guardan con el id del monitor al que pertenecen: si se
  // cambia de monitor, los del anterior no se muestran mientras se lee.
  const [modosDe, setModosDe] = useState<{ id: string; modos: Modo[] } | null>(null);
  const [cargando, setCargando] = useState(true);
  const [error, setError] = useState<ErrorApp | null>(null);
  const turno = useRef(0);

  const recargar = useCallback(async () => {
    const mio = ++turno.current;
    setCargando(true);
    try {
      const lista = await listarMonitores();
      const monitor = monitorId === null ? null : resolverMonitor(lista, monitorId);
      const modos = monitor ? await listarModos(monitor.id) : [];
      if (mio !== turno.current) return;
      setMonitores(lista);
      setModosDe(monitor ? { id: monitor.id, modos } : null);
      setError(null);
    } catch (e) {
      if (mio === turno.current) setError(normalizarError(e));
    } finally {
      if (mio === turno.current) setCargando(false);
    }
  }, [monitorId]);

  useEffect(() => {
    void recargar();
    return () => {
      // Una respuesta que llegue después ya no corresponde.
      turno.current++;
    };
  }, [recargar]);

  const monitor = useMemo(
    () => (monitorId === null ? null : resolverMonitor(monitores, monitorId)),
    [monitores, monitorId],
  );
  const modos = useMemo(
    () => (monitor && modosDe?.id === monitor.id ? modosDe.modos : []),
    [monitor, modosDe],
  );

  return { monitores, monitor, modos, cargando, error, recargar };
}
