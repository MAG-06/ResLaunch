// Lista de juegos con Jugar, Editar y Borrar. Solo usa hooks; nada de invoke ni listen.

import { useCallback, useEffect, useRef, useState } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { MensajeError } from "../componentes/MensajeError";
import { TarjetaJuego, type EstadoTarjeta } from "../componentes/TarjetaJuego";
import type { EstadoJuegos } from "../hooks/useJuegos";
import { usePortadas, type Miniaturas } from "../hooks/usePortadas";
import { useSesion } from "../hooks/useSesion";
import { nombreMonitorPerfil } from "../modelo/modos";
import { CODIGOS, type ErrorApp, type Juego, type Monitor } from "../modelo/tipos";

import "./Biblioteca.css";

const PISTA_RESTAURAR = "Primero dale RESTAURAR arriba.";

/** La de la tarjeta; `undefined` mientras se lee. */
function portadaChica(m: Miniaturas | null | undefined): string | null | undefined {
  return m === undefined ? undefined : (m?.chica ?? null);
}

interface Props {
  juegos: EstadoJuegos;
  /** Monitores conectados (para el texto del monitor de cada perfil). */
  monitores: Monitor[];
  monitoresCargados: boolean;
  onAgregar: () => void;
  onEditar: (juego: Juego) => void;
  /** El mismo Detener de la barra (con su confirmación). */
  onDetener: () => void;
}

export function Biblioteca({
  juegos,
  monitores,
  monitoresCargados,
  onAgregar,
  onEditar,
  onDetener,
}: Props) {
  const sesion = useSesion();
  const portadas = usePortadas(juegos.juegos);

  const [aBorrar, setABorrar] = useState<Juego | null>(null);
  const [borrando, setBorrando] = useState(false);
  const borrandoRef = useRef(false);
  const [errorBorrar, setErrorBorrar] = useState<ErrorApp | null>(null);

  const ocupado = sesion.estado === "aplicando" || sesion.estado === "restaurando";
  const sesionActiva = sesion.sesion?.activa === true;
  const juegoActivo = sesionActiva ? (sesion.sesion?.juego_id ?? null) : null;
  const detectado = sesion.juego?.detectado === true;
  const listaDanada = juegos.error?.codigo === CODIGOS.DATOS_INVALIDOS;
  // Con los datos de la sesión dañados, primero hay que restaurar.
  const { sesionIlegible, errorJugar } = sesion;
  const vacia = !juegos.error && !juegos.cargando && juegos.juegos.length === 0;
  // Con una sesión (o algo en curso) no se agrega, edita, borra ni juega otro.
  const todoApagado = sesionActiva || ocupado;

  // Si el juego a borrar pasa a estar en uso con la pregunta abierta, se cierra.
  useEffect(() => {
    if (aBorrar && (aBorrar.id === juegoActivo || todoApagado)) setABorrar(null);
  }, [aBorrar, juegoActivo, todoApagado]);

  const { jugar } = sesion;
  const alJugar = useCallback((id: string) => void jugar(id), [jugar]);
  const alBorrar = useCallback((juego: Juego) => {
    setErrorBorrar(null);
    setABorrar(juego);
  }, []);

  async function alConfirmarBorrar() {
    const juego = aBorrar;
    setABorrar(null);
    if (!juego || borrandoRef.current) return;
    borrandoRef.current = true;
    setBorrando(true);
    setErrorBorrar(null);
    const r = await juegos.borrar(juego.id);
    borrandoRef.current = false;
    setBorrando(false);
    if (!r.ok) setErrorBorrar(r.error);
  }

  function estadoDe(j: Juego): EstadoTarjeta {
    if (j.id === juegoActivo) return detectado ? "en-curso" : "esperando";
    return todoApagado ? "apagada" : "normal";
  }

  if (vacia) {
    return (
      <div className="vacia">
        <div className="vacia-caja">
          <p className="vacia-linea">
            &gt; biblioteca vacía<span className="cursor">_</span>
          </p>
          <h2 className="vacia-titulo">SIN JUEGOS TODAVÍA</h2>
          <p className="vacia-texto">
            Agrega un juego y su perfil de pantalla para cambiar la resolución automáticamente al
            iniciar.
          </p>
          <button
            type="button"
            className="boton-principal vacia-boton"
            onClick={onAgregar}
            disabled={todoApagado}
          >
            + AGREGAR JUEGO
          </button>
        </div>
      </div>
    );
  }

  function contenido() {
    if (juegos.error) {
      return <MensajeError codigo={juegos.error.codigo} mensaje={juegos.error.mensaje} alerta />;
    }
    if (juegos.cargando && juegos.juegos.length === 0) return <p className="nota">&gt; cargando…</p>;
    return (
      <ul className="juegos">
        {juegos.juegos.map((j) => (
          <TarjetaJuego
            key={j.id}
            juego={j}
            portada={portadaChica(portadas.get(j.id))}
            nombreMonitor={nombreMonitorPerfil(monitores, j.perfil.monitor_id, monitoresCargados)}
            estado={estadoDe(j)}
            jugarDeshabilitado={sesionIlegible || borrando}
            pistaJugar={sesionIlegible ? PISTA_RESTAURAR : null}
            editarDeshabilitado={borrando}
            detenerDeshabilitado={ocupado}
            error={errorJugar?.juegoId === j.id ? errorJugar.error : null}
            onJugar={alJugar}
            onEditar={onEditar}
            onBorrar={alBorrar}
            onDetener={onDetener}
          />
        ))}
      </ul>
    );
  }

  return (
    <section className="biblioteca">
      <div className="titulo-seccion">
        <h2>{"// JUEGOS"}</h2>
        <button
          type="button"
          className="boton-principal"
          onClick={onAgregar}
          disabled={listaDanada || todoApagado}
        >
          + AGREGAR
        </button>
      </div>

      {errorBorrar && (
        <MensajeError codigo={errorBorrar.codigo} mensaje={errorBorrar.mensaje} alerta />
      )}

      {contenido()}

      <Confirmacion
        abierta={aBorrar !== null}
        titulo={`¿Borrar «${aBorrar?.nombre ?? ""}»?`}
        mensaje="Solo se quita de ResLaunch (con su portada); el juego no se toca."
        textoConfirmar="BORRAR"
        textoCancelar="CANCELAR"
        onConfirmar={() => void alConfirmarBorrar()}
        onCancelar={() => setABorrar(null)}
      />
    </section>
  );
}
