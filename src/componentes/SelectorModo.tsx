// El selector del modo del monitor (en el editor). Solo props.

import { claveModo, formatearModo } from "../modelo/modos";
import type { Modo } from "../modelo/tipos";

import "./SelectorModo.css";

interface Props {
  modos: Modo[];
  seleccionado: Modo | null;
  deshabilitado: boolean;
  onCambiar: (clave: string) => void;
}

export function SelectorModo({ modos, seleccionado, deshabilitado, onCambiar }: Props) {
  return (
    <label className="selector-modo">
      <span className="etiqueta">Modo</span>
      <select
        value={seleccionado ? claveModo(seleccionado) : ""}
        disabled={deshabilitado || modos.length === 0}
        onChange={(e) => onCambiar(e.currentTarget.value)}
      >
        {modos.length === 0 && <option value="">Sin modos</option>}
        {modos.map((m) => (
          <option key={claveModo(m)} value={claveModo(m)}>
            {formatearModo(m)}
          </option>
        ))}
      </select>
    </label>
  );
}
