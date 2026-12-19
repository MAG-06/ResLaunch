// Los campos de PRO: Programa, Argumentos, Proceso a vigilar (con DETECTAR y la
// ayuda según el programa), Monitor y Modo. Solo props.

import { MensajeError } from "../../componentes/MensajeError";
import { SelectorModo } from "../../componentes/SelectorModo";
import { SelectorMonitor, type PropsSelectorMonitor } from "../../componentes/SelectorMonitor";
import type { Borrador } from "../../modelo/borrador";
import { ayudaProceso } from "../../modelo/steam";
import type { ErrorApp, Modo } from "../../modelo/tipos";

interface Props {
  b: Borrador;
  cambiar: (parcial: Partial<Borrador>) => void;
  bloqueado: boolean;
  dialogoAbierto: boolean;
  intento: boolean;
  errorRutaExe?: string;
  errorExe: ErrorApp | null;
  buscandoExe: boolean;
  onBuscarExe: () => void;
  onCambiarRuta: (valor: string) => void;
  /** Abre el modal de DETECTAR. */
  onDetectar: () => void;
  /** Aviso del cliente de Riot (NOOB y PRO), o `null`. */
  avisoRiot: string | null;
  monitor: PropsSelectorMonitor;
  modosMostrados: Modo[];
  seleccionado: Modo | null;
  onElegirModo: (clave: string) => void;
  conectado: boolean;
  cargando: boolean;
  fueraDeLista: boolean;
  avisoFaltaModo: string | null;
  errorModos: ErrorApp | null;
}

/** El texto de ayuda bajo "Proceso a vigilar" cuando está vacío, o `null`. */
function textoAyudaProceso(rutaExe: string, argumentos: string): string | null {
  const a = ayudaProceso(rutaExe, argumentos);
  if (a === null) return null;
  if (a.tipo === "steam") return "Déjalo vacío: con Steam, ResLaunch detecta el juego solo.";
  if (a.tipo === "launcher") return `Con ${a.launcher}, escribe el .exe del juego o usa DETECTAR.`;
  return `Vacío = se vigila ${a.exe}.`;
}

export function CamposPro({
  b,
  cambiar,
  bloqueado,
  dialogoAbierto,
  intento,
  errorRutaExe,
  errorExe,
  buscandoExe,
  onBuscarExe,
  onCambiarRuta,
  onDetectar,
  avisoRiot,
  monitor,
  modosMostrados,
  seleccionado,
  onElegirModo,
  conectado,
  cargando,
  fueraDeLista,
  avisoFaltaModo,
  errorModos,
}: Props) {
  const procesoVacio = b.proceso_vigilar.trim() === "";
  const ayuda = procesoVacio ? textoAyudaProceso(b.ruta_exe, b.argumentos) : null;
  return (
    <>
      <div className="campo-form">
        <label htmlFor="editor-programa" className="etiqueta">
          Programa
        </label>
        <div className="fila-campo">
          <input
            id="editor-programa"
            type="text"
            value={b.ruta_exe}
            disabled={bloqueado}
            onChange={(e) => onCambiarRuta(e.currentTarget.value)}
            aria-invalid={(intento && errorRutaExe !== undefined) || errorExe !== null}
          />
          <button type="button" onClick={onBuscarExe} disabled={bloqueado || dialogoAbierto}>
            {buscandoExe ? "BUSCANDO…" : "BUSCAR…"}
          </button>
        </div>
        {intento && errorRutaExe && <MensajeError codigo={null} mensaje={errorRutaExe} enLinea />}
        {errorExe && (
          <MensajeError codigo={errorExe.codigo} mensaje={errorExe.mensaje} enLinea alerta />
        )}
        {avisoRiot && <span className="aviso">{avisoRiot}</span>}
      </div>

      <div className="editor-dos">
        <label className="campo-form">
          <span className="etiqueta">Argumentos</span>
          <input
            type="text"
            value={b.argumentos}
            placeholder="Opcional"
            disabled={bloqueado}
            onChange={(e) => cambiar({ argumentos: e.currentTarget.value })}
          />
        </label>

        <div className="campo-form">
          <label htmlFor="editor-proceso" className="etiqueta">
            Proceso a vigilar
          </label>
          <div className="fila-campo">
            <input
              id="editor-proceso"
              type="text"
              value={b.proceso_vigilar}
              placeholder="Opcional"
              disabled={bloqueado}
              onChange={(e) => cambiar({ proceso_vigilar: e.currentTarget.value })}
            />
            <button
              type="button"
              className="boton-compacto"
              onClick={onDetectar}
              disabled={bloqueado}
            >
              DETECTAR
            </button>
          </div>
          {ayuda && <span className="nota">{ayuda}</span>}
        </div>
      </div>

      <div className="editor-dos editor-perfil">
        <SelectorMonitor {...monitor} />

        <div className="campo-form">
          <SelectorModo
            modos={modosMostrados}
            seleccionado={seleccionado}
            deshabilitado={bloqueado || !conectado}
            onCambiar={onElegirModo}
          />
          {fueraDeLista && conectado && !cargando && (
            <span className="aviso">Ese modo no aparece en la lista de este monitor.</span>
          )}
          {avisoFaltaModo && <span className="aviso">{avisoFaltaModo}</span>}
          {errorModos && (
            <MensajeError codigo={errorModos.codigo} mensaje={errorModos.mensaje} enLinea alerta />
          )}
        </div>
      </div>
    </>
  );
}
