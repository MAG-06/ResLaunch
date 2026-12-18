// Pantalla Ajustes: el switch "Iniciar con Windows". Solo hooks; nada de invoke
// ni listen. Decide por `vista`, `valor` y `codigo`, nunca por el `mensaje`.

import { MensajeError } from "../componentes/MensajeError";
import { useInicio } from "../hooks/useInicio";

import "./Ajustes.css";

const ID_ETIQUETA = "ajustes-inicio-etiqueta";
const ID_AVISO = "ajustes-inicio-aviso";

const DESC = "ResLaunch se abre sola en la bandeja cuando prendes el PC.";
const AVISO_BLOQUEADO =
  "Windows la tiene apagada. Actívala en Administrador de tareas → Aplicaciones de arranque.";

interface Props {
  /** Volver a la lista. Funciona siempre, también mientras guarda o con error. */
  onVolver: () => void;
}

export function Ajustes({ onVolver }: Props) {
  const inicio = useInicio();
  const { vista, encendido, bloqueado, guardando, errorLectura, errorCambio } = inicio;

  return (
    <section className="ajustes">
      <div className="titulo-seccion">
        <h2>{"// AJUSTES"}</h2>
        <button type="button" onClick={onVolver}>
          VOLVER
        </button>
      </div>

      <div className="ajustes-fila">
        <div className="ajustes-texto">
          <span className="etiqueta" id={ID_ETIQUETA}>
            INICIAR CON WINDOWS
          </span>
          <p className="ajustes-desc">{DESC}</p>
        </div>

        {vista !== "error-lectura" && (
          <div className="ajustes-control">
            {vista === "cargando" ? (
              <span className="ajustes-cargando" role="status" aria-label="Leyendo el estado">
                …
              </span>
            ) : (
              <button
                type="button"
                role="switch"
                className="switch-inicio"
                aria-checked={encendido}
                aria-labelledby={ID_ETIQUETA}
                aria-describedby={bloqueado ? ID_AVISO : undefined}
                aria-disabled={guardando || undefined}
                disabled={bloqueado}
                data-encendido={encendido}
                onClick={inicio.alternar}
              >
                <span className="switch-perilla" aria-hidden="true" />
                <span className="switch-texto">{encendido ? "ON" : "OFF"}</span>
              </button>
            )}
          </div>
        )}
      </div>

      {vista === "error-lectura" && errorLectura && (
        <div className="ajustes-error-lectura">
          <MensajeError codigo={errorLectura.codigo} mensaje={errorLectura.mensaje} alerta />
          <button type="button" className="boton-principal" onClick={inicio.reintentar}>
            REINTENTAR
          </button>
        </div>
      )}

      {bloqueado && (
        <p className="aviso" id={ID_AVISO}>
          {AVISO_BLOQUEADO}
        </p>
      )}

      {vista !== "error-lectura" && errorCambio && (
        <MensajeError codigo={errorCambio.codigo} mensaje={errorCambio.mensaje} alerta />
      )}
    </section>
  );
}
