// Los campos de NOOB: elegir el juego de la lista de Steam o BUSCAR .EXE, y
// ESTIRADA 4:3 / NORMAL (más el monitor si hay más de uno). Solo props.

import { ListaSteam } from "../../componentes/ListaSteam";
import { MensajeError } from "../../componentes/MensajeError";
import { SelectorMonitor, type PropsSelectorMonitor } from "../../componentes/SelectorMonitor";
import { ToggleEstirada, type Preset } from "../../componentes/ToggleEstirada";
import type { EstadoSteam } from "../../hooks/useSteam";
import type { ErrorApp, JuegoSteam } from "../../modelo/tipos";

import "./CamposNoob.css";

interface Props {
  // Steam
  estadoSteam: EstadoSteam;
  juegosSteam: JuegoSteam[];
  errorSteam: ErrorApp | null;
  appidSeleccionado: string | null;
  faltaSeleccionado: boolean;
  onElegirSteam: (juego: JuegoSteam) => void;
  onReintentarSteam: () => void;
  // BUSCAR .EXE
  buscandoExe: boolean;
  dialogoAbierto: boolean;
  onBuscarExe: () => void;
  /** Nombre del .exe elegido a mano (no Steam), o `null`. */
  exeDirecto: string | null;
  /** Aviso tras BUSCAR .EXE (se quitaron datos de Steam / proceso), o `null`. */
  avisoBuscar: string | null;
  /** Aviso del cliente de Riot (NOOB y PRO), o `null`. */
  avisoRiot: string | null;
  errorExe: ErrorApp | null;
  /** Se intentó guardar: muestra el error de "falta el programa". */
  intento: boolean;
  errorFaltaPrograma?: string;
  bloqueado: boolean;
  // Pantalla
  preset: Preset | null;
  presetDeshabilitado: boolean;
  estiradaDisponible: boolean;
  avisoFaltaModo: string | null;
  tieneAjustePro: boolean;
  onElegirPreset: (preset: Preset) => void;
  // Monitor
  mostrarMonitor: boolean;
  monitor: PropsSelectorMonitor;
}

export function CamposNoob({
  estadoSteam,
  juegosSteam,
  errorSteam,
  appidSeleccionado,
  faltaSeleccionado,
  onElegirSteam,
  onReintentarSteam,
  buscandoExe,
  dialogoAbierto,
  onBuscarExe,
  exeDirecto,
  avisoBuscar,
  avisoRiot,
  errorExe,
  intento,
  errorFaltaPrograma,
  bloqueado,
  preset,
  presetDeshabilitado,
  estiradaDisponible,
  avisoFaltaModo,
  tieneAjustePro,
  onElegirPreset,
  mostrarMonitor,
  monitor,
}: Props) {
  return (
    <>
      <div className="noob-juego">
        <div className="noob-cabecera">
          <span className="etiqueta">Juego</span>
          <button
            type="button"
            className="boton-compacto"
            onClick={onBuscarExe}
            disabled={bloqueado || dialogoAbierto}
          >
            {buscandoExe ? "BUSCANDO…" : "BUSCAR .EXE"}
          </button>
        </div>

        <ListaSteam
          estado={estadoSteam}
          juegos={juegosSteam}
          error={errorSteam}
          appidSeleccionado={appidSeleccionado}
          faltaSeleccionado={faltaSeleccionado}
          deshabilitado={bloqueado}
          onElegir={onElegirSteam}
          onReintentar={onReintentarSteam}
        />

        {exeDirecto && <span className="nota">Programa: {exeDirecto}</span>}
        {avisoBuscar && <span className="aviso">{avisoBuscar}</span>}
        {avisoRiot && <span className="aviso">{avisoRiot}</span>}
        {intento && errorFaltaPrograma && (
          <MensajeError codigo={null} mensaje={errorFaltaPrograma} enLinea />
        )}
        {errorExe && (
          <MensajeError codigo={errorExe.codigo} mensaje={errorExe.mensaje} enLinea alerta />
        )}
      </div>

      <div className="campo-form editor-perfil">
        <span className="etiqueta">Pantalla</span>
        <ToggleEstirada
          preset={preset}
          deshabilitado={presetDeshabilitado}
          estiradaDisponible={estiradaDisponible}
          onElegir={onElegirPreset}
        />
        {avisoFaltaModo && <span className="aviso">{avisoFaltaModo}</span>}
        {tieneAjustePro && (
          <span className="nota">Este juego tiene ajustes de PRO. Cambia a PRO para verlos.</span>
        )}
      </div>

      {mostrarMonitor && (
        <div className="campo-form">
          <SelectorMonitor {...monitor} />
        </div>
      )}
    </>
  );
}
