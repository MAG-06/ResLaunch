// ViewModel: si la lluvia de la biblioteca vacía está encendida.
//
// La preferencia se recuerda en este equipo. Si no se puede leer, queda
// encendida. Con "reducir movimiento" de Windows, siempre apagada.

import { useCallback, useState, useSyncExternalStore } from "react";

const CLAVE = "reslaunch.lluvia";
const CONSULTA = "(prefers-reduced-motion: reduce)";

function leerPreferencia(): boolean {
  try {
    return window.localStorage.getItem(CLAVE) !== "off";
  } catch {
    return true;
  }
}

function escribirPreferencia(encendida: boolean) {
  try {
    window.localStorage.setItem(CLAVE, encendida ? "on" : "off");
  } catch {
    // Sin dónde guardarla: vale solo hasta cerrar la app.
  }
}

function suscribirMovimiento(avisar: () => void): () => void {
  const consulta = window.matchMedia(CONSULTA);
  consulta.addEventListener("change", avisar);
  return () => consulta.removeEventListener("change", avisar);
}

function movimientoReducidoAhora(): boolean {
  return window.matchMedia(CONSULTA).matches;
}

export interface EstadoLluvia {
  /** Se ve y se mueve. */
  encendida: boolean;
  /** Windows pide reducir el movimiento: no se puede encender. */
  movimientoReducido: boolean;
  alternar: () => void;
}

export function useLluvia(): EstadoLluvia {
  const [preferida, setPreferida] = useState(leerPreferencia);
  const movimientoReducido = useSyncExternalStore(suscribirMovimiento, movimientoReducidoAhora);

  const alternar = useCallback(() => {
    const nueva = !preferida;
    escribirPreferencia(nueva);
    setPreferida(nueva);
  }, [preferida]);

  return { encendida: preferida && !movimientoReducido, movimientoReducido, alternar };
}
