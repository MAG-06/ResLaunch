// ViewModel: si el editor está en NOOB o en PRO.
//
// Se recuerda en este equipo. La primera vez abre en NOOB; después, el último
// que se usó. Si no se puede leer o escribir, vale solo hasta cerrar la app
// (igual que la lluvia).

import { useCallback, useState } from "react";

const CLAVE = "reslaunch.modoEditor";

export type ModoEditor = "noob" | "pro";

function leerPreferencia(): ModoEditor {
  try {
    return window.localStorage.getItem(CLAVE) === "pro" ? "pro" : "noob";
  } catch {
    return "noob";
  }
}

function escribirPreferencia(modo: ModoEditor) {
  try {
    window.localStorage.setItem(CLAVE, modo);
  } catch {
    // Sin dónde guardarla: vale solo hasta cerrar la app.
  }
}

export interface EstadoModoEditor {
  modo: ModoEditor;
  ponerModo: (modo: ModoEditor) => void;
}

export function useModoEditor(): EstadoModoEditor {
  const [modo, setModo] = useState<ModoEditor>(leerPreferencia);

  const ponerModo = useCallback((nuevo: ModoEditor) => {
    escribirPreferencia(nuevo);
    setModo(nuevo);
  }, []);

  return { modo, ponerModo };
}
