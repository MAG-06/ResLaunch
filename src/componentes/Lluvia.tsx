// Lluvia de caracteres rojos de fondo, detrás de todas las pantallas. Solo props.
//
// Un <canvas> fijo a ~12 cuadros por segundo (con un temporizador, no con
// requestAnimationFrame: solo se despierta cuando hay que dibujar).
// - `congelada`: deja el último cuadro tal cual y no hace nada más.
// - `quieta`: un solo cuadro que no se mueve (Windows pide reducir el movimiento).
// - Con la ventana oculta o minimizada, no dibuja.
// Se monta solo si está encendida: apagada no existe.

import { useEffect, useRef } from "react";

import "./Lluvia.css";

/** Tamaño de cada carácter y ancho de cada columna, en px. */
const TAMANO = 14;
/** ~12 cuadros por segundo. */
const MS_POR_CUADRO = 1000 / 12;
const ESTELA = "#ff2e2e";
const CABEZA = "#ff6b6b";
/** Cuánto se oscurece lo ya dibujado en cada cuadro (la estela). */
const DESVANECER = "rgba(0, 0, 0, 0.13)";
/** Largo de la estela del cuadro quieto. */
const LARGO_QUIETO = 10;
const LETRA = `${TAMANO}px "JetBrains Mono", "Cascadia Mono", Consolas, ui-monospace, monospace`;

const CARACTERES = Array.from(
  "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン" +
    "0123456789",
);

function caracterAlAzar(): string {
  return CARACTERES[Math.floor(Math.random() * CARACTERES.length)];
}

type Modo = "anda" | "quieta" | "congelada";

interface Control {
  cambiar: (modo: Modo) => void;
  destruir: () => void;
}

/** Todo el dibujo, fuera de React. */
function crearLluvia(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D): Control {
  let modo: Modo = "anda";
  let ancho = 0;
  let alto = 0;
  /** Fila de la "cabeza" de cada columna (negativa = todavía no entró). */
  let columnas: number[] = [];
  /** Carácter de la cabeza de cada columna (se redibuja en rojo al bajar). */
  let cabezas: string[] = [];
  let temporizador = 0;

  /** ¿El canvas ya tiene el tamaño de su caja? */
  function tamanoAlDia(): boolean {
    const caja = canvas.getBoundingClientRect();
    return Math.round(caja.width) === ancho && Math.round(caja.height) === alto;
  }

  function ajustar() {
    const caja = canvas.getBoundingClientRect();
    ancho = Math.max(1, Math.round(caja.width));
    alto = Math.max(1, Math.round(caja.height));
    // Tope de 1 píxel por píxel CSS: es fondo, y así ocupa la mitad o menos.
    const escala = Math.min(1, window.devicePixelRatio || 1);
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
    cabezas = Array.from({ length: cuantas }, (_, i) => cabezas[i] ?? "");
    if (modo === "quieta") dibujarQuieto();
  }

  function cuadro() {
    temporizador = 0;
    ctx.fillStyle = DESVANECER;
    ctx.fillRect(0, 0, ancho, alto);
    for (let i = 0; i < columnas.length; i++) {
      const fila = columnas[i];
      const x = i * TAMANO;
      if (fila >= 0) {
        // La cabeza anterior pasa a ser estela.
        if (cabezas[i] !== "" && fila > 0) {
          ctx.fillStyle = ESTELA;
          ctx.fillText(cabezas[i], x, (fila - 1) * TAMANO);
        }
        const c = caracterAlAzar();
        ctx.fillStyle = CABEZA;
        ctx.fillText(c, x, fila * TAMANO);
        cabezas[i] = c;
      }
      // Al salir por abajo, vuelve a empezar arriba en un momento al azar.
      if (fila * TAMANO > alto && Math.random() > 0.975) {
        columnas[i] = 0;
        cabezas[i] = "";
      } else {
        columnas[i] = fila + 1;
      }
    }
    programar();
  }

  /** Un cuadro fijo: cada columna con su cabeza y una estela que se apaga. */
  function dibujarQuieto() {
    ctx.clearRect(0, 0, ancho, alto);
    const filas = Math.max(1, Math.ceil(alto / TAMANO));
    for (let i = 0; i < columnas.length; i++) {
      const cabeza = Math.floor(Math.random() * (filas + LARGO_QUIETO));
      for (let j = 0; j < LARGO_QUIETO; j++) {
        const fila = cabeza - j;
        if (fila < 0 || fila >= filas) continue;
        ctx.globalAlpha = j === 0 ? 1 : Math.max(0.18, 1 - j * 0.09);
        ctx.fillStyle = j === 0 ? CABEZA : ESTELA;
        ctx.fillText(caracterAlAzar(), i * TAMANO, fila * TAMANO);
      }
    }
    ctx.globalAlpha = 1;
  }

  function programar() {
    if (temporizador === 0 && modo === "anda" && !document.hidden) {
      temporizador = window.setTimeout(cuadro, MS_POR_CUADRO);
    }
  }

  function parar() {
    window.clearTimeout(temporizador);
    temporizador = 0;
  }

  function alCambiarVisibilidad() {
    if (document.hidden) parar();
    else programar();
  }

  // Congelada no se reajusta: cambiar `canvas.width` borraría el último
  // cuadro. Mientras tanto el CSS lo estira a la ventana.
  const observador = new ResizeObserver(() => {
    if (modo !== "congelada") ajustar();
  });
  observador.observe(canvas);
  document.addEventListener("visibilitychange", alCambiarVisibilidad);
  ajustar();

  return {
    cambiar(nuevo) {
      if (nuevo === modo) {
        programar();
        return;
      }
      const antes = modo;
      modo = nuevo;
      parar();
      if (nuevo === "congelada") return;
      if (antes === "congelada" && !tamanoAlDia()) ajustar();
      if (nuevo === "quieta") dibujarQuieto();
      else programar();
    },
    destruir() {
      parar();
      observador.disconnect();
      document.removeEventListener("visibilitychange", alCambiarVisibilidad);
    },
  };
}

interface Props {
  /** Hay una sesión de juego: queda el último cuadro, sin trabajo. */
  congelada: boolean;
  /** Windows pide reducir el movimiento: un cuadro quieto. */
  quieta: boolean;
}

export function Lluvia({ congelada, quieta }: Props) {
  const lienzo = useRef<HTMLCanvasElement>(null);
  const control = useRef<Control | null>(null);

  useEffect(() => {
    const canvas = lienzo.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const c = crearLluvia(canvas, ctx);
    control.current = c;
    return () => {
      c.destruir();
      control.current = null;
    };
  }, []);

  useEffect(() => {
    control.current?.cambiar(congelada ? "congelada" : quieta ? "quieta" : "anda");
  }, [congelada, quieta]);

  return <canvas ref={lienzo} className="lluvia" aria-hidden="true" />;
}

interface PropsBoton {
  encendida: boolean;
  movimientoReducido: boolean;
  onAlternar: () => void;
}

/** El interruptor fijo abajo a la derecha. */
export function BotonLluvia({ encendida, movimientoReducido, onAlternar }: PropsBoton) {
  return (
    <button
      type="button"
      className="boton-lluvia"
      aria-pressed={encendida}
      title={
        movimientoReducido
          ? "Windows pide reducir las animaciones: la lluvia queda quieta."
          : undefined
      }
      onClick={onAlternar}
    >
      lluvia: {encendida ? "ON" : "OFF"}
    </button>
  );
}
