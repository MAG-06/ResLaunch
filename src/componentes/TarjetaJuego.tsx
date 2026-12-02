// Un juego de la biblioteca. Componente de presentación: solo props.

import { formatearPerfil } from "../modelo/modos";
import type { Juego } from "../modelo/tipos";

interface Props {
  juego: Juego;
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

function inicial(nombre: string): string {
  const primera = Array.from(nombre.trim())[0];
  return primera ? primera.toLocaleUpperCase() : "?";
}

export function TarjetaJuego({
  juego,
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
      <span className="inicial" aria-hidden="true">
        {inicial(juego.nombre)}
      </span>
      <div className="datos-juego">
        <strong>{juego.nombre}</strong>
        {enUso && <span className="etiqueta">En curso</span>}
        <span className="nota">
          {formatearPerfil(juego.perfil)} · {nombreMonitor}
        </span>
        {pistaJugar && <span className="nota">{pistaJugar}</span>}
      </div>
      <div className="botones-juego">
        <button type="button" onClick={onJugar} disabled={jugarDeshabilitado}>
          Jugar
        </button>
        <button type="button" onClick={onEditar} disabled={editarDeshabilitado}>
          Editar
        </button>
        <button type="button" className="peligro" onClick={onBorrar} disabled={editarDeshabilitado}>
          Borrar
        </button>
      </div>
    </li>
  );
}
