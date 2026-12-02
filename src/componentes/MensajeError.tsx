// Un error en estilo terminal: `✕ CODIGO :: mensaje`. Solo props.

import { lineaError } from "../modelo/errores";

interface Props {
  /** `null` para errores del formulario (sin código). */
  codigo: string | null;
  mensaje: string;
  /** `true` dentro de un campo (`<span>`, solo texto); si no, párrafo en un recuadro. */
  enLinea?: boolean;
  /** Se anuncia al aparecer (errores que llegan de una acción). */
  alerta?: boolean;
}

export function MensajeError({ codigo, mensaje, enLinea = false, alerta = false }: Props) {
  const Elemento = enLinea ? "span" : "p";
  return (
    <Elemento
      className={enLinea ? "error" : "error-recuadro"}
      role={alerta ? "alert" : undefined}
      data-codigo={codigo ?? undefined}
    >
      {lineaError(codigo, mensaje)}
    </Elemento>
  );
}
