// Barra de sesión (siempre visible). Componente de presentación: solo props.

import type { Restauracion } from "../contexto/sesionReducer";
import { formatearModo } from "../modelo/modos";
import { MOTIVOS, type ErrorApp, type EstadoAtajo, type EstadoSesion, type Sesion } from "../modelo/tipos";
import { MensajeError } from "./MensajeError";

import "./BarraSesion.css";

const AVISO_NO_CERRAR =
  "No cierres ResLaunch mientras juegas: tu juego volvería a la resolución normal.";

/** Se usa si todavía no se leyó la combinación real. */
const COMBINACION_POR_DEFECTO = "Ctrl+Alt+Shift+R";

interface Props {
  sesion: Sesion | null;
  estado: EstadoSesion;
  /** `true` si el juego de la sesión ya apareció. */
  detectado: boolean;
  /** Nombre del juego activo (o su id si no está en la lista). */
  nombreJuego: string | null;
  ultimaRestauracion: Restauracion | null;
  error: ErrorApp | null;
  /** Los datos de la sesión están dañados: se ofrece Restaurar. */
  sesionIlegible: boolean;
  /** `null` = no se sabe (no se muestra el aviso). */
  atajo: EstadoAtajo | null;
  onDetener: () => void;
  onRestaurar: () => void;
}

function etiqueta(estado: EstadoSesion, deJuego: boolean, detectado: boolean): string {
  switch (estado) {
    case "idle":
      return "> SIN CAMBIOS";
    case "aplicando":
      return "> APLICANDO…";
    case "restaurando":
      return "> RESTAURANDO…";
    case "error":
      return "> ERROR";
    case "jugando":
      if (!deJuego) return "> MODO APLICADO";
      return detectado ? "> JUGANDO" : "> ESPERANDO EL JUEGO…";
  }
}

/** Texto para el último `modo-restaurado`. Un motivo desconocido da un texto genérico. */
function textoRestauracion(r: Restauracion, combinacion: string): string {
  switch (r.motivo) {
    case MOTIVOS.JUEGO_CERRADO:
      return "El juego se cerró: tu resolución volvió a la normal.";
    case MOTIVOS.DETENER:
      return "Se detuvo la sesión y tu resolución volvió a la normal. El juego no se cerró.";
    case MOTIVOS.ARRANQUE:
      return "Se restauró la resolución que había quedado cambiada la última vez.";
    case MOTIVOS.ERROR:
      return "Algo falló y se restauró tu resolución.";
    case MOTIVOS.ATAJO:
      return r.deJuego
        ? `Resolución restaurada con ${combinacion}. El juego no se cerró.`
        : `Resolución restaurada con ${combinacion}.`;
    case MOTIVOS.RESTAURAR:
      return "Resolución restaurada desde el ícono de la bandeja.";
    case MOTIVOS.SESION_DANADA:
      return "Se restauró la pantalla porque los datos de la sesión estaban dañados.";
    default:
      return "Tu resolución volvió a la normal.";
  }
}

export function BarraSesion({
  sesion,
  estado,
  detectado,
  nombreJuego,
  ultimaRestauracion,
  error,
  sesionIlegible,
  atajo,
  onDetener,
  onRestaurar,
}: Props) {
  const activa = sesion?.activa === true;
  const deJuego = activa && sesion?.juego_id !== null;
  const ocupado = estado === "aplicando" || estado === "restaurando";
  const combinacion = atajo?.combinacion ?? COMBINACION_POR_DEFECTO;

  // Detener con un juego; Restaurar con "Aplicar" o con los datos dañados.
  let boton = null;
  if (activa && deJuego) {
    boton = (
      <button type="button" className="boton-peligro" onClick={onDetener} disabled={ocupado}>
        [ DETENER ]
      </button>
    );
  } else if (activa || sesionIlegible) {
    boton = (
      <button type="button" onClick={onRestaurar} disabled={ocupado}>
        [ RESTAURAR ]
      </button>
    );
  }

  return (
    <section className="tarjeta barra-sesion" data-activa={activa} aria-live="polite">
      <div className="barra-fila">
        <div className="barra-estado">
          <strong data-estado={estado}>{etiqueta(estado, deJuego, detectado)}</strong>
          {deJuego && nombreJuego && <span className="chip">{nombreJuego}</span>}
        </div>
        {boton}
      </div>

      {activa && sesion?.modo_original && (
        <dl className="barra-modos">
          <dt>modo_original</dt>
          <dd>{formatearModo(sesion.modo_original)}</dd>
          {sesion.modo_aplicado && (
            <>
              <dt>modo_aplicado</dt>
              <dd>{formatearModo(sesion.modo_aplicado)}</dd>
            </>
          )}
        </dl>
      )}

      {!activa && ultimaRestauracion && (
        <p className="nota" data-motivo={ultimaRestauracion.motivo}>
          {textoRestauracion(ultimaRestauracion, combinacion)}
        </p>
      )}

      {deJuego && <p className="aviso">{AVISO_NO_CERRAR}</p>}

      {error && <MensajeError codigo={error.codigo} mensaje={error.mensaje} alerta />}

      {atajo &&
        (atajo.registrado ? (
          <p className="nota">emergencia :: {atajo.combinacion}</p>
        ) : (
          <p className="aviso">
            Atajo de emergencia no disponible: otra app usa {atajo.combinacion}. Usa DETENER o el
            ícono de la bandeja.
          </p>
        ))}
    </section>
  );
}
