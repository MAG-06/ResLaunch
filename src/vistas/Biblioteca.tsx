// Lista de juegos con Jugar, Editar y Borrar. Solo usa hooks; nada de invoke ni listen.

import { useEffect, useRef, useState } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { TarjetaJuego } from "../componentes/TarjetaJuego";
import type { EstadoJuegos } from "../hooks/useJuegos";
import { useModos } from "../hooks/useModos";
import { useSesion } from "../hooks/useSesion";
import { nombreMonitorPerfil } from "../modelo/modos";
import { CODIGOS, type ErrorApp, type Juego } from "../modelo/tipos";

const PISTA_RESTAURAR = "Primero dale Restaurar arriba.";

interface Props {
  juegos: EstadoJuegos;
  onAgregar: () => void;
  onEditar: (juego: Juego) => void;
}

export function Biblioteca({ juegos, onAgregar, onEditar }: Props) {
  const sesion = useSesion();
  // Solo la lista de monitores, para el nombre del monitor de cada perfil.
  const { monitores, cargando: cargandoMonitores } = useModos(null);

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
      return (
        <p className="error" role="alert" data-codigo={juegos.error.codigo}>
          {juegos.error.mensaje}
        </p>
      );
    }
    if (juegos.cargando && juegos.juegos.length === 0) return <p>Cargando…</p>;
    if (juegos.juegos.length === 0) {
      return <p className="nota">Todavía no tienes juegos. Agrega el primero.</p>;
    }
    return (
      <ul className="juegos">
        {juegos.juegos.map((j) => {
          const enUso = j.id === juegoActivo;
          return (
            <TarjetaJuego
              key={j.id}
              juego={j}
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
        <h2>Juegos</h2>
        <button type="button" onClick={onAgregar} disabled={listaDanada}>
          Agregar juego
        </button>
      </div>

      {errorBorrar && (
        <p className="error" role="alert" data-codigo={errorBorrar.codigo}>
          {errorBorrar.mensaje}
        </p>
      )}

      {contenido()}

      <Confirmacion
        abierta={aBorrar !== null}
        titulo={`¿Borrar «${aBorrar?.nombre ?? ""}»?`}
        mensaje="Solo se quita de ResLaunch; el juego no se toca."
        textoConfirmar="Borrar"
        textoCancelar="Cancelar"
        onConfirmar={() => void alConfirmarBorrar()}
        onCancelar={() => setABorrar(null)}
      />
    </section>
  );
}
