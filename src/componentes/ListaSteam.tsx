// La lista de juegos instalados de Steam, con portada y buscador. Solo props.
// Las portadas se piden cuando la fila entra en pantalla (de a una, caché aparte).

import { useEffect, useMemo, useRef, useState, type Ref } from "react";

import { pedirPortadaSteam, portadaSteamConocida, type Miniaturas } from "../hooks/portadas";
import type { EstadoSteam } from "../hooks/useSteam";
import type { ErrorApp, JuegoSteam } from "../modelo/tipos";

import { MensajeError } from "./MensajeError";
import { Portada } from "./Portada";

import "./ListaSteam.css";

interface PropsFila {
  juego: JuegoSteam;
  seleccionada: boolean;
  deshabilitado: boolean;
  botonRef?: Ref<HTMLButtonElement>;
  onElegir: (juego: JuegoSteam) => void;
}

function FilaSteam({ juego, seleccionada, deshabilitado, botonRef, onElegir }: PropsFila) {
  const li = useRef<HTMLLIElement>(null);
  const [mini, setMini] = useState<Miniaturas | null | undefined>(() =>
    portadaSteamConocida(juego.appid),
  );

  // Se pide la portada cuando la fila entra en pantalla (la cola la serializa).
  useEffect(() => {
    if (mini !== undefined) return;
    const el = li.current;
    if (!el) return;
    let vivo = true;
    const obs = new IntersectionObserver((entradas) => {
      if (entradas.some((e) => e.isIntersecting)) {
        obs.disconnect();
        void pedirPortadaSteam(juego.appid).then((m) => {
          if (vivo) setMini(m);
        });
      }
    });
    obs.observe(el);
    return () => {
      vivo = false;
      obs.disconnect();
    };
  }, [juego.appid, mini]);

  const url = mini === undefined ? undefined : (mini?.chica ?? null);

  return (
    <li ref={li} className="fila-steam">
      <button
        type="button"
        ref={botonRef}
        className={seleccionada ? "fila-steam-boton activa" : "fila-steam-boton"}
        aria-pressed={seleccionada}
        disabled={deshabilitado}
        onClick={() => onElegir(juego)}
      >
        <Portada url={url} nombre={juego.nombre} tamano="chica" alt="" />
        <span className="fila-steam-nombre una-linea">{juego.nombre}</span>
      </button>
    </li>
  );
}

interface Props {
  estado: EstadoSteam;
  juegos: JuegoSteam[];
  error: ErrorApp | null;
  /** appid del juego ya guardado en el borrador: se marca y se centra. */
  appidSeleccionado: string | null;
  /** El appid guardado ya no está instalado: aviso, sin borrar nada. */
  faltaSeleccionado: boolean;
  deshabilitado: boolean;
  onElegir: (juego: JuegoSteam) => void;
  onReintentar: () => void;
}

export function ListaSteam({
  estado,
  juegos,
  error,
  appidSeleccionado,
  faltaSeleccionado,
  deshabilitado,
  onElegir,
  onReintentar,
}: Props) {
  const [texto, setTexto] = useState("");
  const botonSel = useRef<HTMLButtonElement>(null);

  const filtrados = useMemo(() => {
    const t = texto.trim().toLowerCase();
    return t === "" ? juegos : juegos.filter((j) => j.nombre.toLowerCase().includes(t));
  }, [juegos, texto]);

  // Centrar el juego ya elegido cuando aparece la lista.
  useEffect(() => {
    if (appidSeleccionado !== null) botonSel.current?.scrollIntoView({ block: "nearest" });
  }, [appidSeleccionado, estado]);

  if (estado === "cargando") {
    return <p className="nota steam-estado">&gt; leyendo Steam…</p>;
  }
  if (estado === "fallo") {
    return (
      <div className="steam-estado steam-fallo">
        {error && <MensajeError codigo={error.codigo} mensaje={error.mensaje} alerta />}
        <button type="button" onClick={onReintentar} disabled={deshabilitado}>
          REINTENTAR
        </button>
      </div>
    );
  }
  if (estado === "sin_steam") {
    return <p className="aviso steam-estado">No encontramos Steam. Usa BUSCAR .EXE.</p>;
  }
  if (juegos.length === 0) {
    return (
      <p className="aviso steam-estado">
        Steam está, pero no hay juegos instalados. Usa BUSCAR .EXE.
      </p>
    );
  }

  return (
    <div className="lista-steam">
      <input
        type="text"
        className="steam-buscador"
        value={texto}
        placeholder="Buscar en tu biblioteca…"
        aria-label="Buscar un juego de Steam"
        disabled={deshabilitado}
        onChange={(e) => setTexto(e.currentTarget.value)}
      />
      {faltaSeleccionado && (
        <span className="aviso">
          El juego de Steam guardado ya no está instalado. Se conserva igual.
        </span>
      )}
      <div className="steam-scroll">
        {filtrados.length === 0 ? (
          <p className="nota">&gt; sin resultados</p>
        ) : (
          <ul className="steam-juegos">
            {filtrados.map((j) => (
              <FilaSteam
                key={j.appid}
                juego={j}
                seleccionada={j.appid === appidSeleccionado}
                deshabilitado={deshabilitado}
                botonRef={j.appid === appidSeleccionado ? botonSel : undefined}
                onElegir={onElegir}
              />
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
