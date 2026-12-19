// ViewModel: las ventanas abiertas para DETECTAR el proceso a vigilar. Se piden
// a pedido (al abrir DETECTAR), no al cargar el editor. Los títulos pueden
// traer datos personales: se quedan en memoria y se descartan, nunca se
// guardan ni se registran.

import { useCallback, useRef, useState } from "react";

import { listarVentanas } from "../modelo/api";
import type { Ventana } from "../modelo/tipos";

export interface Ventanas {
  ventanas: Ventana[];
  cargando: boolean;
  /** Pide la lista ahora (al abrir DETECTAR). */
  cargar: () => void;
}

export function useVentanas(): Ventanas {
  const [ventanas, setVentanas] = useState<Ventana[]>([]);
  const [cargando, setCargando] = useState(false);
  // Solo se aplica la respuesta de la lectura más nueva.
  const turno = useRef(0);

  const cargar = useCallback(() => {
    const mio = ++turno.current;
    setCargando(true);
    void (async () => {
      try {
        const lista = await listarVentanas();
        if (mio !== turno.current) return;
        setVentanas(lista);
      } catch {
        // `listar_ventanas` no falla; ante cualquier cosa, lista vacía.
        if (mio !== turno.current) return;
        setVentanas([]);
      } finally {
        if (mio === turno.current) setCargando(false);
      }
    })();
  }, []);

  return { ventanas, cargando, cargar };
}
