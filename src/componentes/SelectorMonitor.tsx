// El selector de monitor del editor (el mismo en NOOB y en PRO). Solo props.

import { MONITOR_PRINCIPAL, etiquetaMonitor, formatearModo } from "../modelo/modos";
import type { Monitor } from "../modelo/tipos";

export interface PropsSelectorMonitor {
  /** `b.monitor_id`. */
  valor: string;
  principal: Monitor | null;
  otrosMonitores: Monitor[];
  /** Etiqueta del monitor guardado que no está en la lista (no conectado), o `null`. */
  opcionExtra: string | null;
  /** El monitor resuelto (para "Modo actual"). */
  monitor: Monitor | null;
  noConectado: boolean;
  deshabilitado: boolean;
  onCambiar: (monitorId: string) => void;
}

export function SelectorMonitor({
  valor,
  principal,
  otrosMonitores,
  opcionExtra,
  monitor,
  noConectado,
  deshabilitado,
  onCambiar,
}: PropsSelectorMonitor) {
  return (
    <label className="campo-form">
      <span className="etiqueta">Monitor</span>
      <select
        value={valor}
        disabled={deshabilitado}
        onChange={(e) => onCambiar(e.currentTarget.value)}
      >
        <option value={MONITOR_PRINCIPAL}>
          {principal ? etiquetaMonitor(principal) : "Principal"}
        </option>
        {otrosMonitores.map((m) => (
          <option key={m.id} value={m.id}>
            {etiquetaMonitor(m)}
          </option>
        ))}
        {opcionExtra !== null && <option value={valor}>{opcionExtra}</option>}
      </select>
      {monitor && <span className="nota">Modo actual: {formatearModo(monitor.modo_actual)}</span>}
      {noConectado && (
        <span className="aviso">Ese monitor no está conectado. Se conserva el perfil guardado.</span>
      )}
    </label>
  );
}
