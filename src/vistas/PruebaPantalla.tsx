// Vista temporal de prueba (más adelante la reemplaza la biblioteca de juegos).
// Solo usa hooks; nada de invoke ni listen aquí.

import { useEffect, useMemo, useState } from "react";

import { BarraSesion } from "../componentes/BarraSesion";
import { Confirmacion } from "../componentes/Confirmacion";
import { ListaJuegos } from "../componentes/ListaJuegos";
import { SelectorModo } from "../componentes/SelectorModo";
import { detenerPideConfirmacion } from "../contexto/sesionReducer";
import { useJuegos } from "../hooks/useJuegos";
import { useModos } from "../hooks/useModos";
import { useSesion } from "../hooks/useSesion";
import {
  buscarPorClave,
  elegirPreseleccion,
  formatearModo,
  mismoModo,
  modosObjetivo,
} from "../modelo/modos";

const AVISO_SIN_1440 =
  "No aparece 1440x1080: créala como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…)";

export const MENSAJE_DETENER =
  "El juego sigue abierto. Al volver a tu resolución normal se puede ver cortado; lo mejor es cerrar el juego primero.";

export function PruebaPantalla() {
  const { monitor, modos, cargando, error: errorModos, recargar } = useModos();
  const sesion = useSesion();
  const juegos = useJuegos();
  const [confirmarDetener, setConfirmarDetener] = useState(false);

  // El modo del monitor pudo cambiar (acción, evento o error): se vuelve a leer.
  const { marcaPantalla } = sesion;
  useEffect(() => {
    if (marcaPantalla > 0) void recargar();
  }, [marcaPantalla, recargar]);

  // `null` = usar la preselección. Si la elección deja de existir, vuelve a la preselección.
  const [eleccion, setEleccion] = useState<string | null>(null);
  const preseleccion = useMemo(
    () => elegirPreseleccion(modos, monitor?.modo_actual),
    [modos, monitor],
  );
  const seleccionado = buscarPorClave(modos, eleccion) ?? preseleccion;

  const ocupado = sesion.estado === "aplicando" || sesion.estado === "restaurando";
  const sesionActiva = sesion.sesion?.activa === true;
  const esElActual = mismoModo(seleccionado, monitor?.modo_actual);
  const puedeAplicar =
    !ocupado && !cargando && !sesionActiva && monitor !== null && seleccionado !== null && !esElActual;
  const falta1440 = !cargando && monitor !== null && modos.length > 0 && modosObjetivo(modos).length === 0;

  const juegoId = sesion.sesion?.activa ? sesion.sesion.juego_id : null;
  const nombreJuego = juegoId ? (juegos.juegos.find((j) => j.id === juegoId)?.nombre ?? juegoId) : null;

  function alAplicar() {
    if (monitor && seleccionado) void sesion.aplicar(monitor.id, seleccionado);
  }

  function alDetener() {
    if (detenerPideConfirmacion(sesion.sesion, sesion.juego)) {
      setConfirmarDetener(true);
    } else {
      void sesion.detener();
    }
  }

  function alConfirmarDetener() {
    setConfirmarDetener(false);
    void sesion.detener();
  }

  // Si la sesión termina sola con la pregunta abierta, se cierra la pregunta.
  const deJuego = juegoId !== null;
  useEffect(() => {
    if (!deJuego) setConfirmarDetener(false);
  }, [deJuego]);

  return (
    <main className="prueba">
      <h1>ResLaunch · prueba de pantalla</h1>

      <BarraSesion
        sesion={sesion.sesion}
        estado={sesion.estado}
        detectado={sesion.juego?.detectado ?? null}
        nombreJuego={nombreJuego}
        ultimoMotivo={sesion.ultimoMotivo}
        error={sesion.error ?? errorModos}
        onDetener={alDetener}
        onRestaurar={() => void sesion.restaurar()}
      />

      <section className="tarjeta">
        <h2>Monitor</h2>
        {monitor ? (
          <dl>
            <dt>Nombre</dt>
            <dd>
              {monitor.nombre}
              {monitor.principal && <span className="etiqueta">principal</span>}
            </dd>
            <dt>Modo actual</dt>
            <dd>{formatearModo(monitor.modo_actual)}</dd>
          </dl>
        ) : (
          <p>{cargando ? "Cargando…" : "No se encontró ningún monitor."}</p>
        )}
      </section>

      <section className="tarjeta">
        <h2>Cambiar modo</h2>
        <SelectorModo
          modos={modos}
          seleccionado={seleccionado}
          deshabilitado={ocupado || cargando}
          onCambiar={setEleccion}
        />
        {falta1440 && <p className="aviso">{AVISO_SIN_1440}</p>}
        {esElActual && !sesionActiva && <p className="nota">Ese modo ya está puesto.</p>}
        <div className="acciones">
          <button type="button" onClick={alAplicar} disabled={!puedeAplicar}>
            Aplicar
          </button>
        </div>
      </section>

      <section className="tarjeta">
        <h2>Juegos (prueba)</h2>
        <ListaJuegos
          juegos={juegos.juegos}
          cargando={juegos.cargando}
          error={juegos.error}
          bloqueado={ocupado || sesionActiva}
          onJugar={(id) => void sesion.jugar(id)}
        />
      </section>

      <Confirmacion
        abierta={confirmarDetener}
        titulo="¿Detener el juego?"
        mensaje={MENSAJE_DETENER}
        textoConfirmar="Detener igual"
        textoCancelar="Cancelar"
        onConfirmar={alConfirmarDetener}
        onCancelar={() => setConfirmarDetener(false)}
      />
    </main>
  );
}
