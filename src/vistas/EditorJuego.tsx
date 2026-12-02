// Crear y editar un juego, con su portada. Solo usa hooks; nada de invoke ni listen.

import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { MensajeError } from "../componentes/MensajeError";
import { Portada } from "../componentes/Portada";
import { SelectorModo } from "../componentes/SelectorModo";
import { useElegirExe, useElegirImagen, type Resultado } from "../hooks/useJuegos";
import { useModos } from "../hooks/useModos";
import { usePortadas } from "../hooks/usePortadas";
import { useSesion } from "../hooks/useSesion";
import {
  aEntrada,
  borradorDe,
  borradorVacio,
  hayErrores,
  mismoBorrador,
  validarBorrador,
  type Borrador,
} from "../modelo/borrador";
import {
  MONITOR_PRINCIPAL,
  buscarPorClave,
  elegirPreseleccion,
  etiquetaMonitor,
  formatearModo,
  mismoModo,
  modosObjetivo,
  nombreExe,
  resolverMonitor,
} from "../modelo/modos";
import { CODIGOS, type ErrorApp, type Juego, type JuegoEntrada } from "../modelo/tipos";

import "./EditorJuego.css";

const AVISO_SIN_1440 =
  "No aparece 1440x1080: créala como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…)";

const NOTA_PORTADA = "PNG, JPG o WebP · máx. 2 MB";

/** Lo que el editor necesita de la lista de juegos. */
export interface AccionesJuego {
  guardar: (juego: JuegoEntrada) => Promise<Resultado<Juego>>;
  ponerPortada: (id: string, ruta: string) => Promise<Resultado<Juego>>;
  quitarPortada: (id: string) => Promise<Resultado<Juego>>;
}

interface Props {
  /** `null` = crear uno nuevo. */
  juego: Juego | null;
  /** Error de portada para mostrar al abrir (el juego se guardó pero la portada no). */
  errorPortadaInicial?: ErrorApp | null;
  acciones: AccionesJuego;
  /** Volver a la lista (ya recargada si se guardó). */
  onSalir: () => void;
  /** El juego nuevo se guardó pero su portada no: se sigue editando ese juego. */
  onGuardadoSinPortada: (juego: Juego, error: ErrorApp) => void;
}

export function EditorJuego({
  juego,
  errorPortadaInicial = null,
  acciones,
  onSalir,
  onGuardadoSinPortada,
}: Props) {
  const sesion = useSesion();
  const exe = useElegirExe();
  const imagen = useElegirImagen();

  const [inicial] = useState<Borrador>(() => (juego ? borradorDe(juego) : borradorVacio()));
  const [b, setB] = useState<Borrador>(inicial);
  const cambiar = (parcial: Partial<Borrador>) => setB((actual) => ({ ...actual, ...parcial }));

  const { monitores, monitor, modos, cargando, error: errorModos, recargar } = useModos(
    b.monitor_id,
  );

  // El modo del monitor pudo cambiar (acción, evento o error): se vuelve a leer.
  const { marcaPantalla } = sesion;
  useEffect(() => {
    if (marcaPantalla > 0) void recargar();
  }, [marcaPantalla, recargar]);

  const montado = useRef(true);
  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);

  // ---------- Portada ----------
  // El juego tal como está guardado (cambia al poner o quitar la portada).
  const [guardado, setGuardado] = useState<Juego | null>(juego);
  // Juego nuevo: la imagen elegida se pone al guardar.
  const [pendiente, setPendiente] = useState<string | null>(null);
  const [errorPortada, setErrorPortada] = useState<ErrorApp | null>(errorPortadaInicial);
  const [cambiandoPortada, setCambiandoPortada] = useState(false);
  const cambiandoPortadaRef = useRef(false);

  const listaPortada = useMemo(() => (guardado ? [guardado] : []), [guardado]);
  const portadas = usePortadas(listaPortada);
  const miniPortada = guardado ? portadas.get(guardado.id) : null;
  const urlPortada = miniPortada === undefined ? undefined : (miniPortada?.grande ?? null);
  const leyendoPortada = guardado !== null && guardado.portada !== null && miniPortada === undefined;
  const tienePortada = guardado ? guardado.portada !== null : pendiente !== null;

  // ---------- Monitor ----------
  const conectado = monitor !== null;
  const noConectado = !conectado && !cargando;
  const principal = resolverMonitor(monitores, MONITOR_PRINCIPAL);
  const otrosMonitores = monitores.filter((m) => m !== principal);
  // El monitor del perfil no está entre los de arriba (no está conectado, o
  // se guardó con el id del principal).
  const extra =
    b.monitor_id !== MONITOR_PRINCIPAL && !otrosMonitores.some((m) => m.id === b.monitor_id)
      ? (monitores.find((m) => m.id === b.monitor_id) ?? null)
      : undefined;
  let opcionExtra: string | null = null;
  if (extra) opcionExtra = etiquetaMonitor(extra);
  else if (extra === null) opcionExtra = cargando ? b.monitor_id : `${b.monitor_id} · No conectado`;

  // ---------- Modo ----------
  const preseleccion = useMemo(
    () => elegirPreseleccion(modos, monitor?.modo_actual),
    [modos, monitor],
  );
  // Un modo guardado que no está en la lista del monitor se muestra igual.
  const fueraDeLista = b.modo !== null && !modos.some((m) => mismoModo(m, b.modo));
  const modosMostrados = fueraDeLista && b.modo ? [b.modo, ...modos] : modos;
  const seleccionado = b.modo ?? preseleccion;

  function alElegirModo(clave: string) {
    const modo = buscarPorClave(modosMostrados, clave);
    // Al crear, elegir la preselección es "no cambiar nada".
    cambiar({ modo: inicial.modo === null && mismoModo(modo, preseleccion) ? null : modo });
  }

  // ---------- Probar perfil ----------
  const ocupado = sesion.estado === "aplicando" || sesion.estado === "restaurando";
  const sesionActiva = sesion.sesion?.activa === true;
  const sesionDeJuego = sesionActiva && sesion.sesion?.juego_id !== null;
  const sesionDeAplicar = sesionActiva && !sesionDeJuego;
  // Con los datos de la sesión dañados, primero hay que restaurar.
  const { sesionIlegible } = sesion;
  const esElActual = mismoModo(seleccionado, monitor?.modo_actual);
  const falta1440 = conectado && !cargando && modos.length > 0 && modosObjetivo(modos).length === 0;

  // ---------- Guardar ----------
  const [guardando, setGuardando] = useState(false);
  const guardandoRef = useRef(false);
  const [intento, setIntento] = useState(false);
  const [errorArriba, setErrorArriba] = useState<ErrorApp | null>(null);
  const [errorExe, setErrorExe] = useState<ErrorApp | null>(null);
  const [confirmarSalida, setConfirmarSalida] = useState(false);

  const errores = validarBorrador(b);
  const puedeProbar =
    !ocupado && !sesionActiva && !sesionIlegible && !guardando && conectado && !cargando && seleccionado !== null && !esElActual;

  const bloqueado = guardando || cambiandoPortada;
  // Un solo diálogo de Windows a la vez.
  const dialogoAbierto = exe.buscando || imagen.buscando;

  async function alBuscar() {
    const r = await exe.buscar();
    if (!montado.current) return;
    if (!r.ok) {
      setErrorArriba(r.error);
      return;
    }
    if (r.valor !== null) {
      cambiar({ ruta_exe: r.valor });
      setErrorExe(null);
    }
  }

  async function alCambiarPortada() {
    if (cambiandoPortadaRef.current) return;
    const r = await imagen.buscar();
    if (!montado.current) return;
    if (!r.ok) {
      setErrorPortada(r.error);
      return;
    }
    const ruta = r.valor;
    if (ruta === null) return;
    setErrorPortada(null);

    // Juego nuevo: se pone después de guardar.
    if (!guardado) {
      setPendiente(ruta);
      return;
    }

    // Juego existente: se guarda al momento.
    cambiandoPortadaRef.current = true;
    setCambiandoPortada(true);
    const rp = await acciones.ponerPortada(guardado.id, ruta);
    cambiandoPortadaRef.current = false;
    if (!montado.current) return;
    setCambiandoPortada(false);
    if (rp.ok) setGuardado(rp.valor);
    else setErrorPortada(rp.error);
  }

  async function alQuitarPortada() {
    if (cambiandoPortadaRef.current) return;
    setErrorPortada(null);
    if (!guardado) {
      setPendiente(null);
      return;
    }
    cambiandoPortadaRef.current = true;
    setCambiandoPortada(true);
    const rp = await acciones.quitarPortada(guardado.id);
    cambiandoPortadaRef.current = false;
    if (!montado.current) return;
    setCambiandoPortada(false);
    if (rp.ok) setGuardado(rp.valor);
    else setErrorPortada(rp.error);
  }

  async function alGuardar(e: FormEvent) {
    e.preventDefault();
    if (guardandoRef.current || cambiandoPortadaRef.current) return;
    setIntento(true);
    if (hayErrores(errores) || seleccionado === null) return;
    guardandoRef.current = true;
    setGuardando(true);
    setErrorArriba(null);
    setErrorExe(null);

    const r = await acciones.guardar(aEntrada(b, seleccionado, guardado?.id ?? null));
    if (!r.ok) {
      guardandoRef.current = false;
      if (!montado.current) return;
      setGuardando(false);
      if (r.error.codigo === CODIGOS.EXE_NO_EXISTE) setErrorExe(r.error);
      else setErrorArriba(r.error);
      return;
    }

    // Juego nuevo con imagen elegida: ahora que tiene id, se le pone la portada.
    if (!guardado && pendiente !== null) {
      const rp = await acciones.ponerPortada(r.valor.id, pendiente);
      guardandoRef.current = false;
      if (!montado.current) return;
      if (!rp.ok) {
        // El juego ya quedó guardado: se sigue editando ese juego, con el error.
        onGuardadoSinPortada(r.valor, rp.error);
        return;
      }
    }
    guardandoRef.current = false;
    if (montado.current) onSalir();
  }

  function alCancelar() {
    // La portada de un juego existente ya se guardó: no cuenta como cambio.
    if (mismoBorrador(inicial, b) && pendiente === null) onSalir();
    else setConfirmarSalida(true);
  }

  const titulo = juego ? `EDITAR «${juego.nombre}»` : "AGREGAR JUEGO";

  return (
    <section className="editor">
      <div className="titulo-seccion">
        <h2>{titulo}</h2>
        <span className="titulo-extra">{"// PERFIL DE PANTALLA"}</span>
      </div>

      <form className="formulario" onSubmit={(e) => void alGuardar(e)} noValidate>
        {errorArriba && (
          <MensajeError codigo={errorArriba.codigo} mensaje={errorArriba.mensaje} alerta />
        )}

        <div className="editor-arriba">
          <div className="editor-portada">
            <span className="etiqueta">Portada</span>
            <Portada
              url={urlPortada}
              nombre={b.nombre || (guardado?.nombre ?? "")}
              tamano="grande"
              alt={b.nombre ? `Portada de ${b.nombre}` : "Portada"}
            />
            <div className="fila-botones">
              <button
                type="button"
                className="boton-compacto"
                onClick={() => void alCambiarPortada()}
                disabled={bloqueado || dialogoAbierto}
              >
                {imagen.buscando ? "ELIGIENDO…" : cambiandoPortada ? "GUARDANDO…" : "CAMBIAR"}
              </button>
              <button
                type="button"
                className="boton-compacto boton-destructivo"
                onClick={() => void alQuitarPortada()}
                disabled={bloqueado || dialogoAbierto || !tienePortada}
              >
                QUITAR
              </button>
            </div>
            {leyendoPortada && <span className="nota">cargando…</span>}
            {pendiente !== null && (
              <span className="nota portada-pendiente">
                {nombreExe(pendiente)} · se pone al guardar
              </span>
            )}
            <span className="nota">
              {guardado ? `${NOTA_PORTADA} · se guarda al momento` : NOTA_PORTADA}
            </span>
            {errorPortada && (
              <MensajeError
                codigo={errorPortada.codigo}
                mensaje={errorPortada.mensaje}
                enLinea
                alerta
              />
            )}
          </div>

          <div className="editor-campos">
            <label className="campo-form">
              <span className="etiqueta">Nombre</span>
              <input
                type="text"
                value={b.nombre}
                disabled={bloqueado}
                onChange={(e) => cambiar({ nombre: e.currentTarget.value })}
                aria-invalid={intento && errores.nombre !== undefined}
              />
              {intento && errores.nombre && (
                <MensajeError codigo={null} mensaje={errores.nombre} enLinea />
              )}
            </label>

            <div className="campo-form">
              <label htmlFor="editor-programa" className="etiqueta">
                Programa
              </label>
              <div className="fila-campo">
                <input
                  id="editor-programa"
                  type="text"
                  value={b.ruta_exe}
                  disabled={bloqueado}
                  onChange={(e) => {
                    cambiar({ ruta_exe: e.currentTarget.value });
                    setErrorExe(null);
                  }}
                  aria-invalid={(intento && errores.ruta_exe !== undefined) || errorExe !== null}
                />
                <button
                  type="button"
                  onClick={() => void alBuscar()}
                  disabled={bloqueado || dialogoAbierto}
                >
                  {exe.buscando ? "BUSCANDO…" : "BUSCAR…"}
                </button>
              </div>
              {intento && errores.ruta_exe && (
                <MensajeError codigo={null} mensaje={errores.ruta_exe} enLinea />
              )}
              {errorExe && (
                <MensajeError codigo={errorExe.codigo} mensaje={errorExe.mensaje} enLinea alerta />
              )}
            </div>
          </div>
        </div>

        <div className="editor-dos">
          <label className="campo-form">
            <span className="etiqueta">Argumentos</span>
            <input
              type="text"
              value={b.argumentos}
              placeholder="Opcional"
              disabled={bloqueado}
              onChange={(e) => cambiar({ argumentos: e.currentTarget.value })}
            />
          </label>

          <label className="campo-form">
            <span className="etiqueta">Proceso a vigilar</span>
            <input
              type="text"
              value={b.proceso_vigilar}
              placeholder={nombreExe(b.ruta_exe) || "Juego.exe"}
              disabled={bloqueado}
              onChange={(e) => cambiar({ proceso_vigilar: e.currentTarget.value })}
            />
          </label>
        </div>

        <div className="editor-dos editor-perfil">
          <label className="campo-form">
            <span className="etiqueta">Monitor</span>
            <select
              value={b.monitor_id}
              disabled={bloqueado}
              onChange={(e) => cambiar({ monitor_id: e.currentTarget.value, modo: null })}
            >
              <option value={MONITOR_PRINCIPAL}>
                {principal ? etiquetaMonitor(principal) : "Principal"}
              </option>
              {otrosMonitores.map((m) => (
                <option key={m.id} value={m.id}>
                  {etiquetaMonitor(m)}
                </option>
              ))}
              {opcionExtra !== null && <option value={b.monitor_id}>{opcionExtra}</option>}
            </select>
            {monitor && (
              <span className="nota">Modo actual: {formatearModo(monitor.modo_actual)}</span>
            )}
            {noConectado && (
              <span className="aviso">Ese monitor no está conectado. Se conserva el perfil guardado.</span>
            )}
          </label>

          <div className="campo-form">
            <SelectorModo
              modos={modosMostrados}
              seleccionado={seleccionado}
              deshabilitado={bloqueado || !conectado}
              onCambiar={alElegirModo}
            />
            {fueraDeLista && conectado && !cargando && (
              <span className="aviso">Ese modo no aparece en la lista de este monitor.</span>
            )}
            {falta1440 && <span className="aviso">{AVISO_SIN_1440}</span>}
            {errorModos && (
              <MensajeError codigo={errorModos.codigo} mensaje={errorModos.mensaje} enLinea alerta />
            )}
          </div>
        </div>

        <div className="editor-pie">
          <div className="editor-botones">
            <button
              type="button"
              className="boton-aviso"
              onClick={() => {
                if (monitor && seleccionado) void sesion.aplicar(monitor.id, seleccionado);
              }}
              disabled={!puedeProbar}
            >
              PROBAR PERFIL
            </button>
            <div className="editor-guardar">
              <button type="button" onClick={alCancelar} disabled={bloqueado}>
                CANCELAR
              </button>
              <button
                type="submit"
                className="boton-principal boton-guardar"
                disabled={bloqueado || dialogoAbierto || seleccionado === null}
              >
                {guardando ? "GUARDANDO…" : "GUARDAR"}
              </button>
            </div>
          </div>
          {sesionDeAplicar && (
            <span className="nota">Cuando termines de probar, dale RESTAURAR arriba.</span>
          )}
          {sesionDeJuego && (
            <span className="nota">No se puede probar mientras hay un juego en curso.</span>
          )}
          {sesionIlegible && <span className="nota">Primero dale RESTAURAR arriba.</span>}
          {!sesionActiva && !sesionIlegible && conectado && esElActual && (
            <span className="nota">Ese modo ya está puesto.</span>
          )}
        </div>
      </form>

      <Confirmacion
        abierta={confirmarSalida}
        titulo="Cambios sin guardar"
        mensaje="Tienes cambios sin guardar. ¿Salir sin guardar?"
        textoConfirmar="SALIR SIN GUARDAR"
        textoCancelar="SEGUIR EDITANDO"
        onConfirmar={() => {
          setConfirmarSalida(false);
          onSalir();
        }}
        onCancelar={() => setConfirmarSalida(false)}
      />
    </section>
  );
}
