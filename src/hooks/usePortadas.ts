// ViewModel: las portadas de una lista de juegos, pedidas de a una.

import { useEffect, useState } from "react";

import type { Juego } from "../modelo/tipos";
import { pedirPortada, portadaConocida, type Miniaturas } from "./portadas";

export type { Miniaturas } from "./portadas";

/**
 * Por `id` de juego: las miniaturas, `null` (sin portada) o sin entrada
 * (todavía se está leyendo). Se piden en el orden de la lista.
 */
export function usePortadas(juegos: readonly Juego[]): ReadonlyMap<string, Miniaturas | null> {
  // Solo para volver a dibujar cuando llega una portada.
  const [, setLlegadas] = useState(0);

  useEffect(() => {
    let vivo = true;
    for (const juego of juegos) {
      if (portadaConocida(juego) !== undefined) continue;
      void pedirPortada(juego).then(() => {
        if (vivo) setLlegadas((n) => n + 1);
      });
    }
    return () => {
      vivo = false;
    };
  }, [juegos]);

  const mapa = new Map<string, Miniaturas | null>();
  for (const juego of juegos) {
    const url = portadaConocida(juego);
    if (url !== undefined) mapa.set(juego.id, url);
  }
  return mapa;
}
