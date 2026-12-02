// Modal de confirmación propio (sin window.confirm). Solo props.
// Cancelar a la izquierda (con el foco) y confirmar a la derecha.

import { useEffect, useRef } from "react";

import "./Confirmacion.css";

interface Props {
  abierta: boolean;
  titulo: string;
  mensaje: string;
  textoConfirmar: string;
  textoCancelar: string;
  onConfirmar: () => void;
  onCancelar: () => void;
}

export function Confirmacion({
  abierta,
  titulo,
  mensaje,
  textoConfirmar,
  textoCancelar,
  onConfirmar,
  onCancelar,
}: Props) {
  const cancelar = useRef<HTMLButtonElement>(null);

  // Foco en "Cancelar": Enter por accidente no confirma.
  useEffect(() => {
    if (abierta) cancelar.current?.focus();
  }, [abierta]);

  if (!abierta) return null;

  return (
    <div
      className="fondo-modal"
      onKeyDown={(e) => {
        if (e.key === "Escape") onCancelar();
      }}
    >
      <div
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirmacion-titulo"
        aria-describedby="confirmacion-mensaje"
      >
        <h2 id="confirmacion-titulo">{titulo}</h2>
        <p id="confirmacion-mensaje">{mensaje}</p>
        <div className="modal-acciones">
          <button type="button" ref={cancelar} onClick={onCancelar}>
            {textoCancelar}
          </button>
          <button type="button" className="boton-principal" onClick={onConfirmar}>
            {textoConfirmar}
          </button>
        </div>
      </div>
    </div>
  );
}
