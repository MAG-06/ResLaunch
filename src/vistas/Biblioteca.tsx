// Lista de juegos con Jugar, Editar y Borrar. Solo usa hooks; nada de invoke ni listen.

import { useEffect, useRef, useState } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { Lluvia } from "../componentes/Lluvia";
import { MensajeError } from "../componentes/MensajeError";
import { TarjetaJuego } from "../componentes/TarjetaJuego";
import type { EstadoJuegos } from "../hooks/useJuegos";
import { useLluvia } from "../hooks/useLluvia";
import { useModos } from "../hooks/useModos";
import { usePortadas } from "../hooks/usePortadas";
import { useSesion } from "../hooks/useSesion";
import { nombreMonitorPerfil } from "../modelo/modos";
import { CODIGOS, type ErrorApp, type Juego } from "../modelo/tipos";

import "./Biblioteca.css";

const PISTA_RESTAURAR = "Primero dale RESTAURAR arriba.";

interface Props {
  juegos: EstadoJuegos;
  onAgregar: () => void;
  onEditar: (juego: Juego) => void;
}

export function Biblioteca({ juegos, onAgregar, onEditar }: Props) {
  const sesion = useSesion();
  // Solo la lista de monitores, para el nombre del monitor de cada perfil.
  const { monitores, cargando: cargandoMonitores } = useModos(null);
  const portadas = usePortadas(juegos.juegos);
  const lluvia = useLluvia();

  const [aBorrar, setABorrar] = useState<Juego | null>(null);
  const [borrando, setBorrando] = useState(false);
  const borrandoRef = useRef(false);
  const [errorBorrar, setErrorBorrar] = useState<ErrorApp | null>(null);

  const ocupado = sesion.estado === "aplicando" || sesion.estado === "restaurando";
  const sesionActiva = sesion.sesion?.activa === true;
  const juegoActivo = sesionActiva ? (sesion.sesion?.juego_id ?? null) : null;
  const listaDanada = juegos.error?.codigo === CODIGOS.DATOS_INVALIDOS;
  // Con los datos de la sesión dañados, primero hay que restaurar.
  const { sesionIlegible } = sesion;
  const vacia = !juegos.error && !juegos.cargando && juegos.juegos.length === 0;

  // Si el juego a borrar pasa a estar en uso con la pregunta abierta, se cierra.
  useEffect(() => {
    if (aBorrar && aBorrar.id === juegoActivo) setABorrar(null);
  }, [aBorrar, juegoActivo]);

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

  function contenido() {
    if (juegos.error) {
      return <MensajeError codigo={juegos.error.codigo} mensaje={juegos.error.mensaje} alerta />;
    }
    if (juegos.cargando && juegos.juegos.length === 0) return <p className="nota">&gt; cargando…</p>;
    if (vacia) {
      return (
        <div className="vacia">
          <Lluvia activa={lluvia.encendida} />
          <div className="vacia-velo" aria-hidden="true" />
          <div className="vacia-contenido">
            <p className="vacia-linea">
              &gt; biblioteca vacía<span className="cursor">_</span>
            </p>
            <p className="vacia-titulo">SIN JUEGOS TODAVÍA</p>
            <p className="nota">
              Agrega un juego con su .exe y la resolución con la que quieres jugarlo.
            </p>
            <button type="button" className="boton-principal" onClick={onAgregar}>
              + AGREGAR JUEGO
            </button>
          </div>
        </div>
      );
    }
    return (
      <ul className="juegos">
        {juegos.juegos.map((j) => {
          const enUso = j.id === juegoActivo;
          return (
            <TarjetaJuego
              key={j.id}
              juego={j}
              portada={portadas.get(j.id)}
              nombreMonitor={nombreMonitorPerfil(
                monitores,
                j.perfil.monitor_id,
                !cargandoMonitores,
              )}
              enUso={enUso}
              jugarDeshabilitado={ocupado || sesionActiva || sesionIlegible}
              pistaJugar={sesionIlegible ? PISTA_RESTAURAR : null}
              editarDeshabilitado={ocupado || borrando || enUso}
              onJugar={() => void sesion.jugar(j.id)}
              onEditar={() => onEditar(j)}
              onBorrar={() => {
                setErrorBorrar(null);
                setABorrar(j);
              }}
            />
          );
        })}
      </ul>
    );
  }

  return (
    <section className="tarjeta">
      <div className="encabezado">
        <h2>{"// JUEGOS"}</h2>
        {vacia ? (
          <button
            type="button"
            className="boton-lluvia"
            aria-pressed={lluvia.encendida}
            disabled={lluvia.movimientoReducido}
            title={
              lluvia.movimientoReducido
                ? "Apagada porque Windows pide reducir las animaciones."
                : undefined
            }
            onClick={lluvia.alternar}
          >
            lluvia: {lluvia.encendida ? "ON" : "OFF"}
          </button>
        ) : (
          <button type="button" onClick={onAgregar} disabled={listaDanada}>
            + AGREGAR
          </button>
        )}
      </div>

      {errorBorrar && (
        <MensajeError codigo={errorBorrar.codigo} mensaje={errorBorrar.mensaje} alerta />
      )}

      {contenido()}

      <Confirmacion
        abierta={aBorrar !== null}
        titulo={`¿Borrar «${aBorrar?.nombre ?? ""}»?`}
        mensaje="Solo se quita de ResLaunch (con su portada); el juego no se toca."
        textoConfirmar="Borrar"
        textoCancelar="Cancelar"
        onConfirmar={() => void alConfirmarBorrar()}
        onCancelar={() => setABorrar(null)}
      />
    </section>
  );
}
