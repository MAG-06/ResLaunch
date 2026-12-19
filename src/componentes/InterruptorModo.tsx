// El switch NOOB / PRO del editor. Solo props. Cambia qué campos se ven en el
// medio; no toca los datos del juego.

import type { ModoEditor } from "../hooks/useModoEditor";

import "./InterruptorModo.css";

interface Props {
  modo: ModoEditor;
  onCambiar: (modo: ModoEditor) => void;
  deshabilitado?: boolean;
}

export function InterruptorModo({ modo, onCambiar, deshabilitado = false }: Props) {
  const esPro = modo === "pro";
  return (
    <div className="interruptor-modo">
      <span className="etiqueta">Modo</span>
      <button
        type="button"
        role="switch"
        aria-checked={esPro}
        aria-label="Modo avanzado (PRO)"
        className="interruptor"
        disabled={deshabilitado}
        onClick={() => onCambiar(esPro ? "noob" : "pro")}
      >
        <span className={esPro ? "interruptor-op" : "interruptor-op activa"} aria-hidden="true">
          NOOB
        </span>
        <span className={esPro ? "interruptor-op activa" : "interruptor-op"} aria-hidden="true">
          PRO
        </span>
      </button>
    </div>
  );
}
