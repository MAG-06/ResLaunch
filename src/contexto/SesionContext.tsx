// Estado de la sesión para toda la app, con UNA sola suscripción a los eventos.
//
// - Un solo `SesionProvider` (en App.tsx). Ningún hook ni vista llama a `escuchar`.
// - A prueba de StrictMode: si el efecto se desmonta antes de que `listen`
//   responda, los eventos que lleguen se ignoran y la suscripción se quita en
//   cuanto responde. Siempre queda un solo juego de listeners.
// - Al montar: primero se pide la suscripción y después se lee `estado_sesion`.
// - Después de `sesion-iniciada`, `juego-detectado`, `modo-restaurado`,
//   `error` o una acción que falla, se vuelve a leer `estado_sesion` (y
//   `marcaPantalla` avisa que se relea el modo). También al volver a la
//   ventana (foco), por si la sesión cambió sin avisar.
// - La X la maneja Rust (con un juego cierra la ventana y la app sigue en la bandeja).
// - "Salir" desde la bandeja con una sesión activa llega como
//   `salir-solicitado`: se pregunta aquí y, si se confirma, se llama a `salir`.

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
  restaurar as restaurarApi,
  salir as salirApi,
  tomarAvisos,
} from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import type { Avisos, EstadoSesion, Modo, Sesion } from "../modelo/tipos";
import { INICIAL, esSesionDeJuego, reducir, type EstadoReducer } from "./sesionReducer";

const SALIR_CON_JUEGO =
  "Hay un juego en curso. Al salir, tu pantalla vuelve a la resolución normal y ResLaunch deja de vigilar el juego (el juego no se cierra). Si está en pantalla completa, se puede ver cortado.";
const SALIR_CON_PRUEBA =
  "Estás probando un perfil. Al salir, tu pantalla vuelve a la resolución normal.";
const SALIR_SIN_SESION = "Se cerrará ResLaunch.";

function mensajeSalir(sesion: Sesion | null): string {
  if (esSesionDeJuego(sesion)) return SALIR_CON_JUEGO;
  if (sesion?.activa === true) return SALIR_CON_PRUEBA;
  return SALIR_SIN_SESION;
}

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
  // Última sesión conocida, al día en cada render. Sirve para decidir el
  // `salir` de los avisos cuando `refrescar` no devolvió sesión (fallo o turno
  // viejo): su lectura ya borró `salir` en Rust, así que no se puede perder.
  const sesionRef = useRef<Sesion | null>(null);
  sesionRef.current = estado.sesion;

  // Pregunta de "Salir" desde la bandeja. No se cierra sola si la sesión
  // termina mientras está abierta: el usuario pidió salir.
  const [salirPendiente, setSalirPendiente] = useState(false);

  // Devuelve la sesión leída, o `null` si la lectura falló o quedó vieja por el
  // `turno` (así el montaje puede decidir el `salir` de los avisos).
  const refrescar = useCallback(async (): Promise<Sesion | null> => {
    const mio = ++turno.current;
    try {
      const sesion = await estadoSesion();
      if (mio !== turno.current) return null;
      despachar({ tipo: "sesion-leida", sesion });
      return sesion;
    } catch (e) {
      if (mio === turno.current) despachar({ tipo: "lectura-fallo", error: normalizarError(e) });
      return null;
    }
  }, []);

  // Aplica lo que devolvió `tomar_avisos`. Solo suma (nunca apaga `salir`), así
  // repetirlo o aplicar unos avisos vacíos no pisa nada —clave con StrictMode—.
  const aplicarAvisos = useCallback((avisos: Avisos, sesion: Sesion | null) => {
    if (avisos.error) despachar({ tipo: "error-evento", error: avisos.error, enCurso: false });
    if (avisos.restauracion) {
      despachar({
        tipo: "restauracion-aviso",
        restauracion: {
          motivo: avisos.restauracion.motivo,
          deJuego: avisos.restauracion.de_juego,
        },
      });
    }
    // Si `refrescar` no devolvió sesión, se usa la última conocida en la ref.
    const sesionActual = sesion ?? sesionRef.current;
    if (avisos.salir && sesionActual?.activa === true) setSalirPendiente(true);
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
      // El texto de la pregunta sale de la sesión que diga Rust ahora.
      salirSolicitado: () =>
        si(() => {
          setSalirPendiente(true);
          void refrescar();
        }),
    });
    suscripcion.catch((e: unknown) =>
      si(() => despachar({ tipo: "accion-fallo", error: normalizarError(e) })),
    );
    // Con los 6 listeners ya puestos: leer la sesión y, enseguida, pedir los
    // avisos que se guardaron sin ventana y aplicarlos. Solo si la suscripción
    // quedó bien, para no marcar `react_escucha` en Rust sin estar escuchando.
    // `aplicarAvisos` no va detrás de `activo`: en StrictMode el primer montaje
    // es el único que recibe los avisos (el segundo los ve vacíos), y su
    // despacho tiene que sobrevivir a su propio cleanup.
    void suscripcion.then(
      async () => {
        const sesion = await refrescar();
        try {
          aplicarAvisos(await tomarAvisos(), sesion);
        } catch {
          // tomar_avisos falló: la app sigue normal.
        }
      },
      () => {},
    );
    return () => {
      activo = false;
      void suscripcion.then(
        (quitar) => quitar(),
        () => {},
      );
    };
  }, [refrescar, aplicarAvisos]);

  // ---------- Relectura al volver a la ventana ----------
  // Evento del DOM (no de Tauri). Usa el mismo turno que el resto: una
  // respuesta vieja se descarta.
  useEffect(() => {
    const alEnfocar = () => void refrescar();
    window.addEventListener("focus", alEnfocar);
    return () => window.removeEventListener("focus", alEnfocar);
  }, [refrescar]);

  // ---------- Acciones ----------
  const ejecutar = useCallback(
    async (
      transitorio: EstadoSesion,
      accion: () => Promise<Sesion>,
      juegoId: string | null = null,
    ): Promise<boolean> => {
      if (enCurso.current) return false;
      enCurso.current = true;
      despachar({ tipo: "inicio", transitorio });
      try {
        const sesion = await accion();
        turno.current++; // una lectura que estaba en vuelo ya es vieja
        despachar({ tipo: "accion-ok", sesion });
        return true;
      } catch (e) {
        const error = normalizarError(e);
        despachar(
          juegoId === null
            ? { tipo: "accion-fallo", error }
            : { tipo: "jugar-fallo", juegoId, error },
        );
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
  const jugar = useCallback((id: string) => ejecutar("aplicando", () => jugarApi(id), id), [ejecutar]);
  const detener = useCallback(() => ejecutar("restaurando", detenerApi), [ejecutar]);

  // ---------- Salir (desde la bandeja) ----------
  const alConfirmarSalir = useCallback(async () => {
    setSalirPendiente(false);
    try {
      await salirApi();
    } catch (e) {
      despachar({ tipo: "error-evento", error: normalizarError(e), enCurso: enCurso.current });
      void refrescar();
    }
  }, [refrescar]);

  const valor = useMemo<VistaSesion>(
    () => ({ ...estado, aplicar, restaurar, jugar, detener }),
    [estado, aplicar, restaurar, jugar, detener],
  );

  return (
    <Contexto.Provider value={valor}>
      {children}
      <Confirmacion
        abierta={salirPendiente}
        titulo="¿Salir de ResLaunch?"
        mensaje={mensajeSalir(estado.sesion)}
        textoConfirmar="SALIR"
        textoCancelar="CANCELAR"
        onConfirmar={() => void alConfirmarSalir()}
        onCancelar={() => setSalirPendiente(false)}
      />
    </Contexto.Provider>
  );
}

export function useSesionContexto(): VistaSesion {
  const valor = useContext(Contexto);
  if (!valor) throw new Error("useSesion se usa dentro de <SesionProvider>");
  return valor;
}
