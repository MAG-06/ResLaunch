import { useEffect, useState } from "react";

import { BarraSesion } from "./componentes/BarraSesion";
import { Confirmacion } from "./componentes/Confirmacion";
import { SesionProvider } from "./contexto/SesionContext";
import { detenerPideConfirmacion } from "./contexto/sesionReducer";
import { useAtajo } from "./hooks/useAtajo";
import { useJuegos } from "./hooks/useJuegos";
import { useSesion } from "./hooks/useSesion";
import type { ErrorApp, Juego } from "./modelo/tipos";
import { Biblioteca } from "./vistas/Biblioteca";
import { EditorJuego } from "./vistas/EditorJuego";

const MENSAJE_DETENER =
  "El juego sigue abierto. Al volver a tu resolución normal se puede ver cortado; lo mejor es cerrar el juego primero.";

/** Qué se ve debajo de la barra (sin router). */
type Vista =
  | { tipo: "lista" }
  | {
      tipo: "editor";
      juego: Juego | null;
      /** El juego se guardó pero su portada no: se muestra al abrir el editor. */
      errorPortada?: ErrorApp;
    };

/**
 * Marco de la app: la barra de sesión (con la confirmación de Detener)
 * arriba de la lista o del editor. Lee la lista de juegos una sola vez y la
 * pasa a las vistas.
 */
function Marco() {
  const sesion = useSesion();
  const juegos = useJuegos();
  const atajo = useAtajo();
  const [vista, setVista] = useState<Vista>({ tipo: "lista" });
  const [confirmarDetener, setConfirmarDetener] = useState(false);

  const juegoId = sesion.sesion?.activa ? sesion.sesion.juego_id : null;
  const nombreJuego = juegoId
    ? (juegos.juegos.find((j) => j.id === juegoId)?.nombre ?? juegoId)
    : null;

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
    <main className="app">
      <h1>RESLAUNCH</h1>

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

      {vista.tipo === "lista" ? (
        <Biblioteca
          juegos={juegos}
          onAgregar={() => setVista({ tipo: "editor", juego: null })}
          onEditar={(juego) => setVista({ tipo: "editor", juego })}
        />
      ) : (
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

function App() {
  return (
    <SesionProvider>
      <Marco />
    </SesionProvider>
  );
}

export default App;
