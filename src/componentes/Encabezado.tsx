// Encabezado de la app con el modo de la pantalla a la derecha. Solo props.

import { formatearModo, formatearModoCorto } from "../modelo/modos";
import type { Modo } from "../modelo/tipos";

import "./Encabezado.css";

interface Props {
  /** Modo que se muestra; `null` = todavía no se sabe (no se muestra nada). */
  modo: Modo | null;
  /** El modo es el que puso una sesión (se ve en rojo suave). */
  enSesion: boolean;
  /** Abre Ajustes. Solo llega en la lista: sin esto, no se dibuja el botón. */
  onAjustes?: () => void;
}

export function Encabezado({ modo, enSesion, onAjustes }: Props) {
  return (
    <header className="encabezado-app">
      <div className="encabezado-marca">
        <h1>RESLAUNCH</h1>
        <span className="encabezado-sub">WIN32 // DISPLAY_CTL</span>
      </div>
      <div className="encabezado-fin">
        {onAjustes && (
          <button type="button" className="boton-compacto" onClick={onAjustes}>
            AJUSTES
          </button>
        )}
        {modo && (
          <span className="encabezado-modo" data-sesion={enSesion}>
            <span className="largo">{formatearModo(modo)}</span>
            <span className="corto">{formatearModoCorto(modo)}</span>
          </span>
        )}
      </div>
    </header>
  );
}
