// Modal de DETECTAR: lista las ventanas abiertas (título · proceso) para elegir
// el proceso a vigilar. Esc cierra, flechas navegan, Enter elige. Al elegir se
// llena solo el proceso. Los títulos no se guardan ni se registran. Solo props.

import { useEffect, useRef, useState } from "react";

import type { Ventana } from "../modelo/tipos";

import "./DetectarProceso.css";

interface Props {
  abierta: boolean;
  ventanas: Ventana[];
  cargando: boolean;
  onElegir: (ventana: Ventana) => void;
  onCerrar: () => void;
}

export function DetectarProceso({ abierta, ventanas, cargando, onElegir, onCerrar }: Props) {
  const [indice, setIndice] = useState(0);
  const botones = useRef<(HTMLButtonElement | null)[]>([]);

  // Al abrir (o cambiar la lista), el foco arranca en la primera ventana.
  useEffect(() => {
    if (abierta) setIndice(0);
  }, [abierta, ventanas]);

  // Mover el foco al elemento resaltado.
  useEffect(() => {
    if (abierta) botones.current[indice]?.focus();
  }, [abierta, indice, ventanas]);

  if (!abierta) return null;

  const hay = ventanas.length > 0;

  function alTecla(e: React.KeyboardEvent) {
    if (e.key === "Escape") {
      onCerrar();
      return;
    }
    if (!hay) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setIndice((i) => Math.min(i + 1, ventanas.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setIndice((i) => Math.max(i - 1, 0));
    } else if (e.key === "Home") {
      e.preventDefault();
      setIndice(0);
    } else if (e.key === "End") {
      e.preventDefault();
      setIndice(ventanas.length - 1);
    }
  }

  return (
    <div className="fondo-modal" onKeyDown={alTecla}>
      <div
        className="modal detectar-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="detectar-titulo"
      >
        <div className="detectar-cabecera">
          <h2 id="detectar-titulo">Elige la ventana del juego</h2>
          <button type="button" className="boton-compacto" onClick={onCerrar}>
            CERRAR
          </button>
        </div>

        {cargando ? (
          <p className="nota">&gt; buscando ventanas…</p>
        ) : !hay ? (
          <p className="aviso">No hay ventanas abiertas para elegir.</p>
        ) : (
          <ul className="detectar-lista">
            {ventanas.map((v, i) => (
              <li key={`${v.proceso}:${i}`}>
                <button
                  type="button"
                  ref={(el) => {
                    botones.current[i] = el;
                  }}
                  className="detectar-fila"
                  tabIndex={i === indice ? 0 : -1}
                  onFocus={() => setIndice(i)}
                  onClick={() => onElegir(v)}
                >
                  <span className="detectar-proceso una-linea">{v.proceso}</span>
                  <span className="detectar-titulo-ventana una-linea">
                    {v.titulo.trim() === "" ? "(sin título)" : v.titulo}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
