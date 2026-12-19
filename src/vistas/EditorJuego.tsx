// Crear y editar un juego, con su portada. Solo usa hooks; nada de invoke ni listen.
// El switch NOOB/PRO cambia solo los campos del medio (CamposNoob / CamposPro);
// portada, nombre y los botones de abajo no se mueven, y los dos modos editan
// los mismos datos del borrador.

import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { DetectarProceso } from "../componentes/DetectarProceso";
import { InterruptorModo } from "../componentes/InterruptorModo";
import { MensajeError } from "../componentes/MensajeError";
import { Portada } from "../componentes/Portada";
import type { PropsSelectorMonitor } from "../componentes/SelectorMonitor";
import type { Preset } from "../componentes/ToggleEstirada";
import { pedirPortadaSteam, type Miniaturas } from "../hooks/portadas";
import { useElegirExe, useElegirImagen, type Resultado } from "../hooks/useJuegos";
import { useModoEditor } from "../hooks/useModoEditor";
import { useModos } from "../hooks/useModos";
import { usePortadas } from "../hooks/usePortadas";
import { useSesion } from "../hooks/useSesion";
import { useSteam } from "../hooks/useSteam";
import { useVentanas } from "../hooks/useVentanas";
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
  anchoEstirado43,
  buscarPorClave,
  etiquetaMonitor,
  mismoModo,
  modoEstirado43,
  modoNormal,
  nombreExe,
  presetDe,
  preseleccionNoob,
  resolverMonitor,
} from "../modelo/modos";
import { appidDe, esRiot, nombreTrasElegirSteam } from "../modelo/steam";
import {
  CODIGOS,
  type ErrorApp,
  type Juego,
  type JuegoEntrada,
  type JuegoSteam,
  type Ventana,
} from "../modelo/tipos";

import { CamposNoob } from "./editor/CamposNoob";
import { CamposPro } from "./editor/CamposPro";
import "./EditorJuego.css";

const NOTA_PORTADA = "PNG, JPG o WebP · máx. 2 MB";

const AVISO_RIOT =
  "Riot Client: dale JUGAR dentro del cliente de Riot en los primeros 120 s, o ResLaunch restaura la pantalla sola.";

/** Lo que el editor necesita de la lista de juegos. */
export interface AccionesJuego {
  guardar: (juego: JuegoEntrada) => Promise<Resultado<Juego>>;
  ponerPortada: (id: string, ruta: string) => Promise<Resultado<Juego>>;
  ponerPortadaSteam: (id: string, appid: string) => Promise<Resultado<Juego>>;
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

/** Aviso tras BUSCAR .EXE: qué se quitó del juego de Steam anterior. */
function avisoTrasBuscar(teniaSteam: boolean, teniaProceso: boolean): string | null {
  if (teniaSteam && teniaProceso) return "Se quitaron los datos de Steam y el proceso a vigilar.";
  if (teniaSteam) return "Se quitaron los datos de Steam.";
  if (teniaProceso) return "Se quitó el proceso a vigilar.";
  return null;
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
  const editor = useModoEditor();
  const steam = useSteam();
  const ventanas = useVentanas();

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
  // Portada de Steam elegida (appid), aún sin guardar. Se pone al GUARDAR.
  const [pendienteSteam, setPendienteSteam] = useState<string | null>(null);
  const [errorPortada, setErrorPortada] = useState<ErrorApp | null>(errorPortadaInicial);
  const [cambiandoPortada, setCambiandoPortada] = useState(false);
  const cambiandoPortadaRef = useRef(false);
  // El último nombre puesto al elegir un juego de Steam (para la regla del nombre).
  const [ultimoSteam, setUltimoSteam] = useState<string | null>(null);
  // Aviso transitorio tras BUSCAR .EXE en NOOB.
  const [avisoBuscar, setAvisoBuscar] = useState<string | null>(null);

  const listaPortada = useMemo(() => (guardado ? [guardado] : []), [guardado]);
  const portadas = usePortadas(listaPortada);
  const miniPortada = guardado ? portadas.get(guardado.id) : null;
  const urlGuardada = miniPortada === undefined ? undefined : (miniPortada?.grande ?? null);
  const leyendoPortada = guardado !== null && guardado.portada !== null && miniPortada === undefined;

  // Vista previa de la portada de Steam pendiente (juego nuevo o existente sin portada).
  const [miniSteam, setMiniSteam] = useState<Miniaturas | null>(null);
  useEffect(() => {
    if (pendienteSteam === null) {
      setMiniSteam(null);
      return;
    }
    let vivo = true;
    void pedirPortadaSteam(pendienteSteam).then((m) => {
      if (vivo) setMiniSteam(m);
    });
    return () => {
      vivo = false;
    };
  }, [pendienteSteam]);

  const urlPortada = pendienteSteam !== null ? (miniSteam?.grande ?? null) : urlGuardada;
  const tienePortada =
    (guardado?.portada ?? null) !== null || pendiente !== null || pendienteSteam !== null;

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
  // Una sola preselección para NOOB y PRO: ESTIRADA 4:3 de la regla o, si no
  // existe, NORMAL. Así cambiar de modo del editor (o de monitor, con el toggle
  // sin tocar) nunca cambia el modo de un juego nuevo, y un juego nuevo nunca
  // cae en "ajustes de PRO".
  const preseleccion = useMemo(() => preseleccionNoob(modos, monitor), [modos, monitor]);
  // Un modo guardado que no está en la lista del monitor se muestra igual.
  const fueraDeLista = b.modo !== null && !modos.some((m) => mismoModo(m, b.modo));
  const modosMostrados = fueraDeLista && b.modo ? [b.modo, ...modos] : modos;
  const seleccionado = b.modo ?? preseleccion;

  function alElegirModo(clave: string) {
    const modo = buscarPorClave(modosMostrados, clave);
    // Al crear, elegir la preselección es "no cambiar nada".
    cambiar({ modo: inicial.modo === null && mismoModo(modo, preseleccion) ? null : modo });
  }

  // ---------- NOOB: NORMAL / ESTIRADA 4:3 ----------
  const preset = presetDe(seleccionado, monitor, modos);
  const estiradaDisponible = monitor !== null && modoEstirado43(modos, monitor.modo_actual) !== null;
  const tieneAjustePro = conectado && !cargando && seleccionado !== null && preset === null;
  const avisoEstira =
    conectado && !cargando && monitor && !estiradaDisponible
      ? `No aparece ${anchoEstirado43(monitor.modo_actual.alto)}x${monitor.modo_actual.alto}: créala como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…)`
      : null;

  function alElegirPreset(p: Preset) {
    if (!monitor) return;
    if (p === "normal") {
      cambiar({ modo: modoNormal(monitor) });
      return;
    }
    const estirada = modoEstirado43(modos, monitor.modo_actual);
    if (estirada) cambiar({ modo: estirada });
  }

  // ---------- Probar perfil ----------
  const ocupado = sesion.estado === "aplicando" || sesion.estado === "restaurando";
  const sesionActiva = sesion.sesion?.activa === true;
  const sesionDeJuego = sesionActiva && sesion.sesion?.juego_id !== null;
  const sesionDeAplicar = sesionActiva && !sesionDeJuego;
  // Con los datos de la sesión dañados, primero hay que restaurar.
  const { sesionIlegible } = sesion;
  const esElActual = mismoModo(seleccionado, monitor?.modo_actual);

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

  // ---------- Steam (NOOB) ----------
  const appidSeleccionado = appidDe(b.argumentos);
  const faltaSeleccionado =
    appidSeleccionado !== null &&
    steam.estado === "ok" &&
    !steam.juegos.some((j) => j.appid === appidSeleccionado);
  const exeDirecto =
    b.ruta_exe.trim() !== "" && appidSeleccionado === null ? nombreExe(b.ruta_exe) : null;
  // Aviso del cliente de Riot (tarda en abrir el juego), en NOOB y en PRO.
  const avisoRiot = esRiot(b.ruta_exe) ? AVISO_RIOT : null;

  // ---------- DETECTAR (PRO) ----------
  const [detectarAbierto, setDetectarAbierto] = useState(false);
  function abrirDetectar() {
    ventanas.cargar();
    setDetectarAbierto(true);
  }
  function onElegirVentana(v: Ventana) {
    cambiar({ proceso_vigilar: v.proceso });
    setDetectarAbierto(false);
  }

  function onCambiarRuta(valor: string) {
    cambiar({ ruta_exe: valor });
    setErrorExe(null);
  }

  function onCambiarMonitor(monitorId: string) {
    cambiar({ monitor_id: monitorId, modo: null });
  }

  // Para PRO (hoy): elegir el .exe no toca argumentos ni proceso.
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

  // Para NOOB: el .exe es un juego directo; se limpian Steam y proceso.
  async function alBuscarNoob() {
    const r = await exe.buscar();
    if (!montado.current) return;
    if (!r.ok) {
      setErrorArriba(r.error);
      return;
    }
    if (r.valor === null) return;
    const teniaSteam = appidDe(b.argumentos) !== null;
    const teniaProceso = b.proceso_vigilar.trim() !== "";
    cambiar({ ruta_exe: r.valor, argumentos: "", proceso_vigilar: "" });
    setErrorExe(null);
    setPendienteSteam(null);
    setAvisoBuscar(avisoTrasBuscar(teniaSteam, teniaProceso));
  }

  function onElegirSteam(juegoSteam: JuegoSteam) {
    if (steam.rutaSteam === null) return;
    cambiar({
      ruta_exe: steam.rutaSteam,
      argumentos: `-applaunch ${juegoSteam.appid}`,
      proceso_vigilar: "",
      nombre: nombreTrasElegirSteam(b.nombre, ultimoSteam, juegoSteam.nombre),
    });
    setUltimoSteam(juegoSteam.nombre);
    setAvisoBuscar(null);
    setErrorExe(null);
    setErrorPortada(null);
    setPendiente(null);
    // Portada de Steam: en un juego nuevo, o en uno existente SIN portada.
    // Si ya tiene una, no se toca (se cambia con CAMBIAR).
    setPendienteSteam(!guardado || guardado.portada === null ? juegoSteam.appid : null);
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
    // Elegir una imagen propia descarta una portada de Steam pendiente.
    setPendienteSteam(null);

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
    // Portada de Steam pendiente: solo se descarta (no se guardó nada).
    if (pendienteSteam !== null) {
      setPendienteSteam(null);
      return;
    }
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

    // Portada de Steam: juego nuevo, o existente sin portada (si ya tenía, no se toca).
    if (pendienteSteam !== null && (!guardado || r.valor.portada === null)) {
      const rp = await acciones.ponerPortadaSteam(r.valor.id, pendienteSteam);
      guardandoRef.current = false;
      if (!montado.current) return;
      if (!rp.ok) {
        onGuardadoSinPortada(r.valor, rp.error);
        return;
      }
    } else if (!guardado && pendiente !== null) {
      // Juego nuevo con imagen propia: ahora que tiene id, se le pone la portada.
      const rp = await acciones.ponerPortada(r.valor.id, pendiente);
      guardandoRef.current = false;
      if (!montado.current) return;
      if (!rp.ok) {
        onGuardadoSinPortada(r.valor, rp.error);
        return;
      }
    }
    guardandoRef.current = false;
    if (montado.current) onSalir();
  }

  function alCancelar() {
    // La portada de un juego existente ya se guardó: no cuenta como cambio.
    if (mismoBorrador(inicial, b) && pendiente === null && pendienteSteam === null) onSalir();
    else setConfirmarSalida(true);
  }

  const titulo = juego ? `EDITAR «${juego.nombre}»` : "AGREGAR JUEGO";

  const propsMonitor: PropsSelectorMonitor = {
    valor: b.monitor_id,
    principal,
    otrosMonitores,
    opcionExtra,
    monitor,
    noConectado,
    deshabilitado: bloqueado,
    onCambiar: onCambiarMonitor,
  };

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

        <InterruptorModo modo={editor.modo} onCambiar={editor.ponerModo} deshabilitado={bloqueado} />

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
            {pendienteSteam !== null && (
              <span className="nota">portada de Steam · se pone al guardar</span>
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
          </div>
        </div>

        {editor.modo === "pro" ? (
          <CamposPro
            b={b}
            cambiar={cambiar}
            bloqueado={bloqueado}
            dialogoAbierto={dialogoAbierto}
            intento={intento}
            errorRutaExe={errores.ruta_exe}
            errorExe={errorExe}
            buscandoExe={exe.buscando}
            onBuscarExe={() => void alBuscar()}
            onCambiarRuta={onCambiarRuta}
            onDetectar={abrirDetectar}
            avisoRiot={avisoRiot}
            monitor={propsMonitor}
            modosMostrados={modosMostrados}
            seleccionado={seleccionado}
            onElegirModo={alElegirModo}
            conectado={conectado}
            cargando={cargando}
            fueraDeLista={fueraDeLista}
            avisoFaltaModo={avisoEstira}
            errorModos={errorModos}
          />
        ) : (
          <CamposNoob
            estadoSteam={steam.estado}
            juegosSteam={steam.juegos}
            errorSteam={steam.error}
            appidSeleccionado={appidSeleccionado}
            faltaSeleccionado={faltaSeleccionado}
            onElegirSteam={onElegirSteam}
            onReintentarSteam={steam.recargar}
            buscandoExe={exe.buscando}
            dialogoAbierto={dialogoAbierto}
            onBuscarExe={() => void alBuscarNoob()}
            exeDirecto={exeDirecto}
            avisoBuscar={avisoBuscar}
            avisoRiot={avisoRiot}
            errorExe={errorExe}
            intento={intento}
            errorFaltaPrograma={errores.ruta_exe}
            bloqueado={bloqueado}
            preset={preset}
            presetDeshabilitado={bloqueado || !conectado || cargando}
            estiradaDisponible={estiradaDisponible}
            avisoFaltaModo={avisoEstira}
            tieneAjustePro={tieneAjustePro}
            onElegirPreset={alElegirPreset}
            mostrarMonitor={monitores.length > 1 || b.monitor_id !== MONITOR_PRINCIPAL}
            monitor={propsMonitor}
          />
        )}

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

      <DetectarProceso
        abierta={detectarAbierto}
        ventanas={ventanas.ventanas}
        cargando={ventanas.cargando}
        onElegir={onElegirVentana}
        onCerrar={() => setDetectarAbierto(false)}
      />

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
