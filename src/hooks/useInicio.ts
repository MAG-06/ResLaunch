// ViewModel de la pantalla Ajustes: lee y cambia el arranque con Windows.
// Las transiciones están en `inicioReducer` (puras); aquí viven los turnos,
// las llamadas a Rust y el listener de foco.
//
// - Turno monotónico: cada lectura toma un número y solo se aplica si sigue
//   siendo el último. Una respuesta vieja se descarta.
// - Un cambio sube el turno al terminar, para que una lectura por foco en vuelo
//   mientras se guardaba no pise el estado recién escrito.
// - Candado de doble clic: si ya hay un cambio en curso, el siguiente clic se
//   ignora (y el switch además está en `aria-disabled`).
// - Bandera `activo`: no se toca el estado después de desmontar (StrictMode).
// - Al enfocar la ventana se relee en silencio, salvo que haya un guardado en
//   curso (ahí no se relee, para no pisar el cambio).

import { useCallback, useEffect, useReducer, useRef } from "react";

import { estadoInicio, ponerInicio } from "../modelo/api";
import { normalizarError } from "../modelo/errores";
import {
  INICIAL_INICIO,
  inicioEncendido,
  reducirInicio,
  type EstadoInicioUI,
} from "./inicioReducer";

export interface VistaInicioVM extends EstadoInicioUI {
  /** El switch se ve encendido (solo "activado"). */
  encendido: boolean;
  /** `bloqueado`: switch en OFF y deshabilitado de verdad, con el aviso. */
  bloqueado: boolean;
  /** Prende o apaga el arranque (ignora el clic si ya hay uno en curso o está `bloqueado`). */
  alternar: () => void;
  /** Vuelve a intentar la lectura (botón REINTENTAR). */
  reintentar: () => void;
}

export function useInicio(): VistaInicioVM {
  const [estado, despachar] = useReducer(reducirInicio, INICIAL_INICIO);
  const activo = useRef(true);
  const turno = useRef(0);
  const guardando = useRef(false);

  // Lectura inicial / REINTENTAR: espera sin switch ("…").
  const cargar = useCallback(async () => {
    const mio = ++turno.current;
    despachar({ tipo: "cargar" });
    try {
      const r = await estadoInicio();
      if (activo.current && mio === turno.current) despachar({ tipo: "cargar-ok", valor: r.estado });
    } catch (e) {
      if (activo.current && mio === turno.current)
        despachar({ tipo: "cargar-fallo", error: normalizarError(e) });
    }
  }, []);

  // Relectura por foco: en silencio, sin tocar la vista mientras va en vuelo.
  const releerPorFoco = useCallback(async () => {
    if (guardando.current) return; // un guardado en curso manda: no se relee
    const mio = ++turno.current;
    try {
      const r = await estadoInicio();
      if (activo.current && mio === turno.current) despachar({ tipo: "foco-ok", valor: r.estado });
    } catch (e) {
      if (activo.current && mio === turno.current)
        despachar({ tipo: "foco-fallo", error: normalizarError(e) });
    }
  }, []);

  useEffect(() => {
    activo.current = true;
    void cargar();
    const alEnfocar = () => void releerPorFoco();
    window.addEventListener("focus", alEnfocar);
    return () => {
      activo.current = false;
      window.removeEventListener("focus", alEnfocar);
    };
  }, [cargar, releerPorFoco]);

  const alternar = useCallback(() => {
    if (guardando.current) return; // candado de doble clic
    guardando.current = true;
    // El próximo valor sale del último estado confiable, nunca del que se ve "a medias".
    const siguiente = estado.valor !== "activado";
    despachar({ tipo: "guardar" });
    void (async () => {
      try {
        const r = await ponerInicio(siguiente);
        turno.current++; // una lectura por foco en vuelo ya quedó vieja
        if (activo.current) despachar({ tipo: "guardar-ok", valor: r.estado });
      } catch (e) {
        if (activo.current) despachar({ tipo: "guardar-fallo", error: normalizarError(e) });
        // Tras el fallo no se supone nada: se vuelve a leer el estado real.
        const mio = ++turno.current;
        try {
          const r = await estadoInicio();
          if (activo.current && mio === turno.current)
            despachar({ tipo: "post-cambio-ok", valor: r.estado });
        } catch (e2) {
          if (activo.current && mio === turno.current)
            despachar({ tipo: "post-cambio-fallo", error: normalizarError(e2) });
        }
      } finally {
        guardando.current = false;
      }
    })();
  }, [estado.valor]);

  const reintentar = useCallback(() => void cargar(), [cargar]);

  return {
    ...estado,
    encendido: inicioEncendido(estado.valor),
    bloqueado: estado.valor === "bloqueado",
    alternar,
    reintentar,
  };
}
