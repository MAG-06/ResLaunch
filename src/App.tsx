import { useCallback, useEffect, useState } from "react";

import { BarraSesion, barraTieneAlgo } from "./componentes/BarraSesion";
import { Confirmacion } from "./componentes/Confirmacion";
import { Encabezado } from "./componentes/Encabezado";
import { BotonLluvia, Lluvia } from "./componentes/Lluvia";
import { SesionProvider } from "./contexto/SesionContext";
import { detenerPideConfirmacion, esSesionDeJuego } from "./contexto/sesionReducer";
import { useAtajo } from "./hooks/useAtajo";
import { useJuegos } from "./hooks/useJuegos";
import { useLluvia } from "./hooks/useLluvia";
import { useModos } from "./hooks/useModos";
import { useSesion } from "./hooks/useSesion";
import { MONITOR_PRINCIPAL, resolverMonitor } from "./modelo/modos";
import type { ErrorApp, Juego } from "./modelo/tipos";
import { Ajustes } from "./vistas/Ajustes";
import { Biblioteca } from "./vistas/Biblioteca";
import { EditorJuego } from "./vistas/EditorJuego";

/** Qué se ve debajo de la barra (sin router). */
type Vista =
  | { tipo: "lista" }
  | { tipo: "ajustes" }
  | {
      tipo: "editor";
      juego: Juego | null;
      /** El juego se guardó pero su portada no: se muestra al abrir el editor. */
      errorPortada?: ErrorApp;
    };

/**
 * La lluvia de fondo y su interruptor, una sola vez para toda la app. Con una
 * sesión de juego se congela. Prender o apagar solo vuelve a dibujar esto.
 */
function Fondo() {
  const lluvia = useLluvia();
  const { sesion } = useSesion();
  return (
    <>
      {lluvia.encendida && (
        <Lluvia congelada={esSesionDeJuego(sesion)} quieta={lluvia.movimientoReducido} />
      )}
      <BotonLluvia
        encendida={lluvia.encendida}
        movimientoReducido={lluvia.movimientoReducido}
        onAlternar={lluvia.alternar}
      />
    </>
  );
}

/**
 * Marco de la app: encabezado, barra de sesión (con la confirmación de
 * Detener) y la lista o el editor. Lee la lista de juegos y la de monitores
 * una sola vez y las pasa a las vistas.
 */
function Marco() {
  const sesion = useSesion();
  const juegos = useJuegos();
  const atajo = useAtajo();
  // Solo la lista de monitores: para el encabezado y las tarjetas.
  const pantallas = useModos(null);
  const [vista, setVista] = useState<Vista>({ tipo: "lista" });
  const [confirmarDetener, setConfirmarDetener] = useState(false);

  // El modo del monitor pudo cambiar (acción, evento o error): se vuelve a leer.
  const { marcaPantalla } = sesion;
  const recargarPantallas = pantallas.recargar;
  useEffect(() => {
    if (marcaPantalla > 0) void recargarPantallas();
  }, [marcaPantalla, recargarPantallas]);

  const juegoId = sesion.sesion?.activa ? sesion.sesion.juego_id : null;
  const nombreJuego = juegoId
    ? (juegos.juegos.find((j) => j.id === juegoId)?.nombre ?? juegoId)
    : null;

  // Encabezado: con sesión, el modo que puso; si no, el actual del principal.
  const aplicado = sesion.sesion?.activa ? sesion.sesion.modo_aplicado : null;
  const principal = resolverMonitor(pantallas.monitores, MONITOR_PRINCIPAL);
  const modoEncabezado = aplicado ?? principal?.modo_actual ?? null;

  // Fijos entre dibujos: las tarjetas los reciben y usan `memo`.
  const { sesion: datosSesion, juego: juegoEnCurso, detener } = sesion;
  const alDetener = useCallback(() => {
    if (detenerPideConfirmacion(datosSesion, juegoEnCurso)) {
      setConfirmarDetener(true);
    } else {
      void detener();
    }
  }, [datosSesion, juegoEnCurso, detener]);
  const alAgregar = useCallback(() => setVista({ tipo: "editor", juego: null }), []);
  const alEditar = useCallback((juego: Juego) => setVista({ tipo: "editor", juego }), []);
  const alAjustes = useCallback(() => setVista({ tipo: "ajustes" }), []);

  function alConfirmarDetener() {
    setConfirmarDetener(false);
    void sesion.detener();
  }

  // Si la sesión termina sola con la pregunta abierta, se cierra la pregunta.
  const deJuego = juegoId !== null;
  useEffect(() => {
    if (!deJuego) setConfirmarDetener(false);
  }, [deJuego]);

  // Fuera de la lista (editor y ajustes) la barra solo aparece si tiene algo que decir.
  const mostrarBarra = vista.tipo === "lista" || barraTieneAlgo({ ...sesion, atajo });

  return (
    <main className="app">
      <Encabezado
        modo={modoEncabezado}
        enSesion={aplicado !== null}
        onAjustes={vista.tipo === "lista" ? alAjustes : undefined}
      />

      {mostrarBarra && (
        <BarraSesion
          sesion={sesion.sesion}
          estado={sesion.estado}
          detectado={sesion.juego?.detectado === true}
          nombreJuego={nombreJuego}
          ultimaRestauracion={sesion.ultimaRestauracion}
          error={sesion.error}
          sesionIlegible={sesion.sesionIlegible}
          atajo={atajo}
          onDetener={alDetener}
          onRestaurar={() => void sesion.restaurar()}
        />
      )}

      {vista.tipo === "lista" && (
        <Biblioteca
          juegos={juegos}
          monitores={pantallas.monitores}
          monitoresCargados={!pantallas.cargando}
          onAgregar={alAgregar}
          onEditar={alEditar}
          onDetener={alDetener}
        />
      )}

      {vista.tipo === "ajustes" && <Ajustes onVolver={() => setVista({ tipo: "lista" })} />}

      {vista.tipo === "editor" && (
        <EditorJuego
          key={vista.juego?.id ?? "nuevo"}
          juego={vista.juego}
          errorPortadaInicial={vista.errorPortada ?? null}
          acciones={juegos}
          onSalir={() => setVista({ tipo: "lista" })}
          onGuardadoSinPortada={(juego, errorPortada) =>
            setVista({ tipo: "editor", juego, errorPortada })
          }
        />
      )}

      <Confirmacion
        abierta={confirmarDetener}
        titulo="¿Detener con el juego abierto?"
        mensaje="El juego puede quedar cortado."
        textoConfirmar="CONFIRMAR"
        textoCancelar="CANCELAR"
        onConfirmar={alConfirmarDetener}
        onCancelar={() => setConfirmarDetener(false)}
      />
    </main>
  );
}

function App() {
  return (
    <SesionProvider>
      <Fondo />
      <Marco />
    </SesionProvider>
  );
}

export default App;
