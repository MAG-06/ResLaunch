// Un juego de la biblioteca. Componente de presentación: solo props.

import { memo } from "react";

import { formatearPerfil } from "../modelo/modos";
import type { ErrorApp, Juego } from "../modelo/tipos";
import { MensajeError } from "./MensajeError";
import { Portada } from "./Portada";

import "./TarjetaJuego.css";

/**
 * - `normal`: JUGAR, EDITAR y BORRAR.
 * - `esperando` / `en-curso`: es el juego de la sesión (solo `[ DETENER ]`).
 * - `apagada`: hay otra sesión o una acción en curso (todo deshabilitado).
 */
export type EstadoTarjeta = "normal" | "esperando" | "en-curso" | "apagada";

interface Props {
  juego: Juego;
  /** Data URL de la portada; `null` / `undefined` = se ve la inicial. */
  portada: string | null | undefined;
  /** "principal", "DISPLAY2" o "no conectado". */
  nombreMonitor: string;
  estado: EstadoTarjeta;
  jugarDeshabilitado: boolean;
  /** Por qué no se puede jugar ahora (se muestra en la tarjeta). */
  pistaJugar: string | null;
  editarDeshabilitado: boolean;
  detenerDeshabilitado: boolean;
  /** Lo último que falló al darle JUGAR a este juego. */
  error: ErrorApp | null;
  /** Fijos entre dibujos (la tarjeta usa `memo`): reciben el juego. */
  onJugar: (id: string) => void;
  onEditar: (juego: Juego) => void;
  onBorrar: (juego: Juego) => void;
  onDetener: () => void;
}

// `memo`: solo se vuelve a dibujar si cambió algo suyo (p. ej. su portada).
export const TarjetaJuego = memo(function TarjetaJuego({
  juego,
  portada,
  nombreMonitor,
  estado,
  jugarDeshabilitado,
  pistaJugar,
  editarDeshabilitado,
  detenerDeshabilitado,
  error,
  onJugar,
  onEditar,
  onBorrar,
  onDetener,
}: Props) {
  const enUso = estado === "en-curso" || estado === "esperando";
  const apagada = estado === "apagada";

  return (
    <li className="tarjeta-juego" data-estado={estado} data-error={error !== null}>
      <div className="tarjeta-fila">
        <div className="tarjeta-info">
          <Portada url={portada} nombre={juego.nombre} tamano="chica" />
          <div className="datos-juego">
            <div className="titulo-juego">
              <h3 className="una-linea" title={juego.nombre}>
                {juego.nombre}
              </h3>
              {enUso && (
                <span className="chip chip-en-curso">
                  {estado === "en-curso" ? "● EN CURSO" : "● ESPERANDO"}
                </span>
              )}
            </div>
            <p className="perfil-juego una-linea">
              {formatearPerfil(juego.perfil)} · {nombreMonitor}
            </p>
            {pistaJugar && <p className="nota">{pistaJugar}</p>}
          </div>
        </div>
        <div className="botones-juego">
          {enUso ? (
            <button
              type="button"
              className="boton-detener"
              onClick={onDetener}
              disabled={detenerDeshabilitado}
            >
              [ DETENER ]
            </button>
          ) : (
            <>
              <button
                type="button"
                className="boton-principal"
                onClick={() => onJugar(juego.id)}
                disabled={apagada || jugarDeshabilitado}
              >
                JUGAR
              </button>
              <button type="button" onClick={() => onEditar(juego)} disabled={apagada || editarDeshabilitado}>
                EDITAR
              </button>
              <button
                type="button"
                className="boton-destructivo"
                onClick={() => onBorrar(juego)}
                disabled={apagada || editarDeshabilitado}
              >
                BORRAR
              </button>
            </>
          )}
        </div>
      </div>
      {error && <MensajeError codigo={error.codigo} mensaje={error.mensaje} alerta />}
    </li>
  );
});
