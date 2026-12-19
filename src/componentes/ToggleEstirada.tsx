// Los dos presets de pantalla de NOOB: ESTIRADA 4:3 y NORMAL. Solo props.

import "./ToggleEstirada.css";

export type Preset = "normal" | "estirada";

interface Props {
  /** Cuál está elegido, o `null` (un modo de PRO que no es ninguno). */
  preset: Preset | null;
  /** Monitor no conectado o todavía leyendo. */
  deshabilitado: boolean;
  /** El monitor ofrece el modo 4:3. Si no, ESTIRADA queda deshabilitada. */
  estiradaDisponible: boolean;
  onElegir: (preset: Preset) => void;
}

export function ToggleEstirada({ preset, deshabilitado, estiradaDisponible, onElegir }: Props) {
  return (
    <div className="toggle-estirada" role="group" aria-label="Estiramiento de la pantalla">
      <button
        type="button"
        className={preset === "estirada" ? "toggle-op activa" : "toggle-op"}
        aria-pressed={preset === "estirada"}
        disabled={deshabilitado || !estiradaDisponible}
        onClick={() => onElegir("estirada")}
      >
        ESTIRADA 4:3
      </button>
      <button
        type="button"
        className={preset === "normal" ? "toggle-op activa" : "toggle-op"}
        aria-pressed={preset === "normal"}
        disabled={deshabilitado}
        onClick={() => onElegir("normal")}
      >
        NORMAL
      </button>
    </div>
  );
}
