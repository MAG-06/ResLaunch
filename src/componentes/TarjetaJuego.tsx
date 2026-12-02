// Un juego de la biblioteca. Componente de presentación: solo props.

import { formatearPerfil } from "../modelo/modos";
import type { Juego } from "../modelo/tipos";
import { Portada } from "./Portada";

import "./TarjetaJuego.css";

interface Props {
  juego: Juego;
  /** Data URL de la portada; `null` / `undefined` = se ve la inicial. */
  portada: string | null | undefined;
  /** "Principal", "Pantalla 2" o "No conectado". */
  nombreMonitor: string;
  /** Es el juego de la sesión activa. */
  enUso: boolean;
  jugarDeshabilitado: boolean;
  /** Por qué no se puede jugar ahora (se muestra en la tarjeta). */
  pistaJugar: string | null;
  editarDeshabilitado: boolean;
  onJugar: () => void;
  onEditar: () => void;
  onBorrar: () => void;
}

export function TarjetaJuego({
  juego,
  portada,
  nombreMonitor,
  enUso,
  jugarDeshabilitado,
  pistaJugar,
  editarDeshabilitado,
  onJugar,
  onEditar,
  onBorrar,
}: Props) {
  return (
    <li className="tarjeta-juego" data-en-uso={enUso}>
      <Portada url={portada} nombre={juego.nombre} tamano="chica" />
      <div className="datos-juego">
        <strong>{juego.nombre}</strong>
        <span className="nota">
          {formatearPerfil(juego.perfil)} · {nombreMonitor}
        </span>
        {enUso && <span className="en-curso">● EN CURSO</span>}
        {pistaJugar && <span className="nota">{pistaJugar}</span>}
      </div>
      <div className="botones-juego">
        <button
          type="button"
          className="boton-principal"
          onClick={onJugar}
          disabled={jugarDeshabilitado}
        >
          JUGAR
        </button>
        <button type="button" onClick={onEditar} disabled={editarDeshabilitado}>
          EDITAR
        </button>
        <button
          type="button"
          className="boton-peligro"
          onClick={onBorrar}
          disabled={editarDeshabilitado}
        >
          BORRAR
        </button>
      </div>
    </li>
  );
}
