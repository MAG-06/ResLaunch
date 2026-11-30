// Lista de juegos de prueba (solo lectura). Componente de presentación: solo props.

import { formatearPerfil } from "../modelo/modos";
import type { ErrorApp, Juego } from "../modelo/tipos";

interface Props {
  juegos: Juego[];
  cargando: boolean;
  error: ErrorApp | null;
  /** `true` si hay una sesión activa o una acción en curso. */
  bloqueado: boolean;
  onJugar: (id: string) => void;
}

export function ListaJuegos({ juegos, cargando, error, bloqueado, onJugar }: Props) {
  if (error) {
    return (
      <p className="error" role="alert" data-codigo={error.codigo}>
        {error.mensaje}
      </p>
    );
  }
  if (cargando) return <p>Cargando…</p>;
  if (juegos.length === 0) return <p>No hay juegos en games.json</p>;

  return (
    <ul className="juegos">
      {juegos.map((j) => (
        <li key={j.id}>
          <div>
            <strong>{j.nombre}</strong>
            <span className="nota">{formatearPerfil(j.perfil)}</span>
          </div>
          <button type="button" onClick={() => onJugar(j.id)} disabled={bloqueado}>
            Jugar
          </button>
        </li>
      ))}
    </ul>
  );
}
