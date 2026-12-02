// ViewModel: estado del atajo de emergencia, leído una vez al montar.
// Rust lo registra al arrancar, antes de que exista la ventana, así que no
// cambia mientras la app está abierta.

import { useEffect, useState } from "react";

import { estadoAtajo } from "../modelo/api";
import type { EstadoAtajo } from "../modelo/tipos";

/** `null` mientras se lee o si no se pudo leer (entonces no se muestra nada). */
export function useAtajo(): EstadoAtajo | null {
  const [atajo, setAtajo] = useState<EstadoAtajo | null>(null);

  useEffect(() => {
    let activo = true;
    estadoAtajo().then(
      (e) => {
        if (activo) setAtajo(e);
      },
      (e: unknown) => console.error("[atajo] no se pudo leer el estado del atajo:", e),
    );
    return () => {
      activo = false;
    };
  }, []);

  return atajo;
}
