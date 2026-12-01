// Estado de la sesión para toda la app, con UNA sola suscripción a los eventos.
//
// - Un solo `SesionProvider` (en App.tsx). Ningún hook ni vista llama a `escuchar`.
// - A prueba de StrictMode: si el efecto se desmonta antes de que `listen`
//   responda, los eventos que lleguen se ignoran y la suscripción se quita en
//   cuanto responde. Siempre queda un solo juego de listeners.
// - Al montar: primero se pide la suscripción y después se lee `estado_sesion`.
// - Después de `sesion-iniciada`, `juego-detectado`, `modo-restaurado`,
//   `error` o una acción que falla, se vuelve a leer `estado_sesion` (y
//   `marcaPantalla` avisa que se relea el modo).
// - Mientras hay una sesión de juego, cerrar la ventana pide confirmación.

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import {
  aplicarModo,
  detener as detenerApi,
  escuchar,
  estadoSesion,
  jugar as jugarApi,
  pedirConfirmacionAlCerrar,
  restaurar as restaurarApi,
} from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { EstadoSesion, Modo, Sesion } from "../modelo/tipos";
import { INICIAL, esSesionDeJuego, reducir, type EstadoReducer } from "./sesionReducer";

const MENSAJE_CERRAR =
  "ResLaunch está vigilando tu juego. Si lo cierras, el juego vuelve a la resolución normal y se puede ver cortado.";

export interface VistaSesion extends EstadoReducer {
  /** Aplica `modo` a `monitorId` (sesión de "Aplicar"). `true` si salió bien. */
  aplicar: (monitorId: string, modo: Modo) => Promise<boolean>;
  /** Restaura una sesión de "Aplicar". */
  restaurar: () => Promise<boolean>;
  /** Aplica el perfil del juego `id`, lo abre y lo vigila. */
  jugar: (id: string) => Promise<boolean>;
  /** Corta la vigilancia y restaura (sesión de juego). Pasa por `restaurando`. */
  detener: () => Promise<boolean>;
}

const Contexto = createContext<VistaSesion | null>(null);

export function SesionProvider({ children }: { children: ReactNode }) {
  const [estado, despachar] = useReducer(reducir, INICIAL);
  // Evita lanzar dos acciones a la vez (doble clic).
  const enCurso = useRef(false);
  // Solo se aplica la respuesta de la lectura más nueva.
  const turno = useRef(0);

  const refrescar = useCallback(async () => {
    const mio = ++turno.current;
    try {
      const sesion = await estadoSesion();
      if (mio === turno.current) despachar({ tipo: "sesion-leida", sesion });
    } catch (e) {
      if (mio === turno.current) despachar({ tipo: "lectura-fallo", error: normalizarError(e) });
    }
  }, []);

  // ---------- Suscripción única ----------
  useEffect(() => {
    let activo = true;
    const si = (f: () => void) => {
      if (activo) f();
    };
    const suscripcion = escuchar({
      // La sesión pudo empezar sin pasar por la UI: se pregunta a Rust.
      sesionIniciada: (p) =>
        si(() => {
          despachar({ tipo: "sesion-iniciada", juegoId: p.juego_id });
          void refrescar();
        }),
      juegoDetectado: (p) =>
        si(() => {
          despachar({ tipo: "juego-detectado", juegoId: p.juego_id });
          void refrescar();
        }),
      juegoCerrado: (p) => si(() => despachar({ tipo: "juego-cerrado", juegoId: p.juego_id })),
      modoRestaurado: (p) =>
        si(() => {
          despachar({ tipo: "modo-restaurado", motivo: p.motivo });
          void refrescar();
        }),
      error: (p) =>
        si(() => {
          despachar({ tipo: "error-evento", error: p, enCurso: enCurso.current });
          void refrescar();
        }),
    });
    suscripcion.catch((e: unknown) =>
      si(() => despachar({ tipo: "accion-fallo", error: normalizarError(e) })),
    );
    void refrescar();
    return () => {
      activo = false;
      void suscripcion.then(
        (quitar) => quitar(),
        () => {},
      );
    };
  }, [refrescar]);

  // ---------- Acciones ----------
  const ejecutar = useCallback(
    async (transitorio: EstadoSesion, accion: () => Promise<Sesion>): Promise<boolean> => {
      if (enCurso.current) return false;
      enCurso.current = true;
      despachar({ tipo: "inicio", transitorio });
      try {
        const sesion = await accion();
        turno.current++; // una lectura que estaba en vuelo ya es vieja
        despachar({ tipo: "accion-ok", sesion });
        return true;
      } catch (e) {
        despachar({ tipo: "accion-fallo", error: normalizarError(e) });
        // Tras un fallo no se supone nada: se vuelve a preguntar a Rust.
        await refrescar();
        return false;
      } finally {
        enCurso.current = false;
      }
    },
    [refrescar],
  );

  const aplicar = useCallback(
    (monitorId: string, modo: Modo) => ejecutar("aplicando", () => aplicarModo(monitorId, modo)),
    [ejecutar],
  );
  const restaurar = useCallback(() => ejecutar("restaurando", restaurarApi), [ejecutar]);
  const jugar = useCallback((id: string) => ejecutar("aplicando", () => jugarApi(id)), [ejecutar]);
  const detener = useCallback(() => ejecutar("restaurando", detenerApi), [ejecutar]);

  // ---------- Confirmación al cerrar la ventana ----------
  const [cierrePendiente, setCierrePendiente] = useState(false);
  const responderCierre = useRef<((cerrar: boolean) => void) | null>(null);
  const preguntaCierre = useRef<Promise<boolean> | null>(null);

  const responder = useCallback((cerrar: boolean) => {
    const resolver = responderCierre.current;
    responderCierre.current = null;
    preguntaCierre.current = null;
    setCierrePendiente(false);
    resolver?.(cerrar);
  }, []);

  const confirmarCierre = useCallback((): Promise<boolean> => {
    // Si se aprieta la X dos veces, es la misma pregunta.
    if (preguntaCierre.current) return preguntaCierre.current;
    const pregunta = new Promise<boolean>((resolver) => {
      responderCierre.current = resolver;
    });
    preguntaCierre.current = pregunta;
    setCierrePendiente(true);
    return pregunta;
  }, []);

  const deJuego = esSesionDeJuego(estado.sesion);
  useEffect(() => {
    if (!deJuego) return;
    let activo = true;
    const listener = pedirConfirmacionAlCerrar(confirmarCierre);
    listener.then(
      (quitar) => {
        if (!activo) quitar();
      },
      (e: unknown) => console.error("[ventana] no se pudo vigilar el cierre:", e),
    );
    return () => {
      activo = false;
      void listener.then(
        (quitar) => quitar(),
        () => {},
      );
      // Terminó la sesión de juego con la pregunta abierta: ya no hace falta.
      // La ventana queda abierta y el próximo cierre es normal.
      responder(false);
    };
  }, [deJuego, confirmarCierre, responder]);

  const valor = useMemo<VistaSesion>(
    () => ({ ...estado, aplicar, restaurar, jugar, detener }),
    [estado, aplicar, restaurar, jugar, detener],
  );

  return (
    <Contexto.Provider value={valor}>
      {children}
      <Confirmacion
        abierta={cierrePendiente}
        titulo="¿Cerrar ResLaunch?"
        mensaje={MENSAJE_CERRAR}
        textoConfirmar="Cerrar igual"
        textoCancelar="Cancelar"
        onConfirmar={() => responder(true)}
        onCancelar={() => responder(false)}
      />
    </Contexto.Provider>
  );
}

export function useSesionContexto(): VistaSesion {
  const valor = useContext(Contexto);
  if (!valor) throw new Error("useSesion se usa dentro de <SesionProvider>");
  return valor;
}
