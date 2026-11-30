// Barra de sesión (siempre visible). Componente de presentación: solo props.

import { formatearModo } from "../modelo/modos";
import type { ErrorApp, EstadoSesion, Sesion } from "../modelo/tipos";

export const AVISO_NO_CERRAR =
  "No cierres ResLaunch mientras juegas: tu juego volvería a la resolución normal.";

interface Props {
  sesion: Sesion | null;
  estado: EstadoSesion;
  /** `false` esperando el juego, `true` detectado, `null` no se sabe. */
  detectado: boolean | null;
  /** Nombre del juego activo (o su id si no está en la lista). */
  nombreJuego: string | null;
  ultimoMotivo: string | null;
  error: ErrorApp | null;
  onDetener: () => void;
  onRestaurar: () => void;
}

const MOTIVO: Record<string, string> = {
  juego_cerrado: "el juego se cerró",
  detener: "se detuvo",
  arranque: "al arrancar",
  error: "por un error",
};

function etiqueta(estado: EstadoSesion, deJuego: boolean, detectado: boolean | null): string {
  switch (estado) {
    case "idle":
      return "Sin cambios";
    case "aplicando":
      return "Aplicando…";
    case "restaurando":
      return "Restaurando…";
    case "error":
      return "Error";
    case "jugando":
      if (!deJuego) return "Modo aplicado";
      if (detectado === false) return "Esperando el juego…";
      if (detectado === true) return "Jugando";
      return "Sesión de juego activa";
  }
}

export function BarraSesion({
  sesion,
  estado,
  detectado,
  nombreJuego,
  ultimoMotivo,
  error,
  onDetener,
  onRestaurar,
}: Props) {
  const activa = sesion?.activa === true;
  const deJuego = activa && sesion?.juego_id !== null;
  const ocupado = estado === "aplicando" || estado === "restaurando";

  return (
    <section className="tarjeta barra-sesion" aria-live="polite">
      <div className="barra-fila">
        <div>
          <strong data-estado={estado}>{etiqueta(estado, deJuego, detectado)}</strong>
          {deJuego && nombreJuego && <span className="etiqueta">{nombreJuego}</span>}
        </div>
        {activa &&
          (deJuego ? (
            <button type="button" className="peligro" onClick={onDetener} disabled={ocupado}>
              Detener
            </button>
          ) : (
            <button type="button" onClick={onRestaurar} disabled={ocupado}>
              Restaurar
            </button>
          ))}
      </div>

      {activa && sesion?.modo_original && (
        <dl>
          <dt>Modo original guardado</dt>
          <dd>{formatearModo(sesion.modo_original)}</dd>
          {sesion.modo_aplicado && (
            <>
              <dt>Modo aplicado</dt>
              <dd>{formatearModo(sesion.modo_aplicado)}</dd>
            </>
          )}
        </dl>
      )}

      {!activa && ultimoMotivo && (
        <p className="nota">Resolución restaurada ({MOTIVO[ultimoMotivo] ?? ultimoMotivo}).</p>
      )}

      {deJuego && <p className="aviso">{AVISO_NO_CERRAR}</p>}

      {error && (
        <p className="error" role="alert" data-codigo={error.codigo}>
          {error.mensaje}
        </p>
      )}
    </section>
  );
}
