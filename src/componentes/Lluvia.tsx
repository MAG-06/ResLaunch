// Lluvia de caracteres rojos de fondo (solo en la biblioteca vacía). Solo props.
//
// Un <canvas> a pocos cuadros por segundo. No dibuja nada si está apagada ni
// mientras la ventana está oculta (minimizada o en la bandeja).

import { useEffect, useRef } from "react";

import "./Lluvia.css";

/** Tamaño de cada carácter y ancho de cada columna, en px. */
const TAMANO = 16;
/** ~12 cuadros por segundo. */
const MS_POR_CUADRO = 1000 / 12;
const ROJO = "#ff2e2e";
/** Cuánto se oscurece lo ya dibujado en cada cuadro (la estela). */
const DESVANECER = "rgba(0, 0, 0, 0.12)";
const LETRA = `${TAMANO}px "Cascadia Mono", Consolas, ui-monospace, monospace`;

const CARACTERES = Array.from(
  "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン" +
    "0101010101" +
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
);

function caracterAlAzar(): string {
  return CARACTERES[Math.floor(Math.random() * CARACTERES.length)];
}

interface Props {
  activa: boolean;
}

export function Lluvia({ activa }: Props) {
  const lienzo = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = lienzo.current;
    if (!activa || !canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let ancho = 0;
    let alto = 0;
    /** Fila de la "cabeza" de cada columna (negativa = todavía no entró). */
    let columnas: number[] = [];

    function ajustar() {
      if (!canvas || !ctx) return;
      const caja = canvas.getBoundingClientRect();
      const escala = window.devicePixelRatio || 1;
      ancho = caja.width;
      alto = caja.height;
      // Tamaño por atributos (no por estilo): se borra el dibujo.
      canvas.width = Math.max(1, Math.round(ancho * escala));
      canvas.height = Math.max(1, Math.round(alto * escala));
      ctx.setTransform(escala, 0, 0, escala, 0, 0);
      ctx.font = LETRA;
      ctx.textBaseline = "top";
      const filas = Math.max(1, Math.ceil(alto / TAMANO));
      const cuantas = Math.ceil(ancho / TAMANO);
      columnas = Array.from(
        { length: cuantas },
        (_, i) => columnas[i] ?? -Math.floor(Math.random() * filas),
      );
    }

    let pedido = 0;
    let ultimo = 0;

    function cuadro(ahora: number) {
      pedido = requestAnimationFrame(cuadro);
      if (!ctx || ahora - ultimo < MS_POR_CUADRO) return;
      ultimo = ahora;

      ctx.fillStyle = DESVANECER;
      ctx.fillRect(0, 0, ancho, alto);
      ctx.fillStyle = ROJO;
      for (let i = 0; i < columnas.length; i++) {
        const fila = columnas[i];
        if (fila >= 0) ctx.fillText(caracterAlAzar(), i * TAMANO, fila * TAMANO);
        // Al salir por abajo, vuelve a empezar arriba en un momento al azar.
        columnas[i] = fila * TAMANO > alto && Math.random() > 0.97 ? 0 : fila + 1;
      }
    }

    function arrancar() {
      if (pedido === 0 && !document.hidden) pedido = requestAnimationFrame(cuadro);
    }

    function parar() {
      cancelAnimationFrame(pedido);
      pedido = 0;
    }

    function alCambiarVisibilidad() {
      if (document.hidden) parar();
      else arrancar();
    }

    const observador = new ResizeObserver(ajustar);
    observador.observe(canvas);
    ajustar();
    document.addEventListener("visibilitychange", alCambiarVisibilidad);
    arrancar();

    return () => {
      parar();
      observador.disconnect();
      document.removeEventListener("visibilitychange", alCambiarVisibilidad);
    };
  }, [activa]);

  if (!activa) return null;
  return <canvas ref={lienzo} className="lluvia" aria-hidden="true" />;
}
