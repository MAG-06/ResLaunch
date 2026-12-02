// Crear y editar un juego. Solo usa hooks; nada de invoke ni listen.

import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";

import { Confirmacion } from "../componentes/Confirmacion";
import { SelectorModo } from "../componentes/SelectorModo";
import { useElegirExe, type Resultado } from "../hooks/useJuegos";
import { useModos } from "../hooks/useModos";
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
  formatearModo,
  mismoModo,
  modosObjetivo,
  nombreExe,
} from "../modelo/modos";
import { CODIGOS, type ErrorApp, type Juego, type JuegoEntrada } from "../modelo/tipos";

const AVISO_SIN_1440 =
  "No aparece 1440x1080: créala como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…)";

interface Props {
  /** `null` = crear uno nuevo. */
  juego: Juego | null;
  guardar: (juego: JuegoEntrada) => Promise<Resultado<Juego>>;
  /** Volver a la lista (ya recargada si se guardó). */
  onSalir: () => void;
}

export function EditorJuego({ juego, guardar, onSalir }: Props) {
  const sesion = useSesion();
  const exe = useElegirExe();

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

  // ---------- Monitor ----------
  const conectado = monitor !== null;
  const noConectado = !conectado && !cargando;
  const otrosMonitores = monitores.filter((m) => !m.principal);
  const opcionExtra =
    b.monitor_id !== MONITOR_PRINCIPAL && !otrosMonitores.some((m) => m.id === b.monitor_id)
      ? (monitores.find((m) => m.id === b.monitor_id)?.nombre ?? (cargando ? b.monitor_id : "No conectado"))
      : null;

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

  async function alGuardar(e: FormEvent) {
    e.preventDefault();
    if (guardandoRef.current) return;
    setIntento(true);
    if (hayErrores(errores) || seleccionado === null) return;
    guardandoRef.current = true;
    setGuardando(true);
    setErrorArriba(null);
    setErrorExe(null);
    const r = await guardar(aEntrada(b, seleccionado, juego?.id ?? null));
    guardandoRef.current = false;
    if (!montado.current) return;
    setGuardando(false);
    if (r.ok) {
      onSalir();
    } else if (r.error.codigo === CODIGOS.EXE_NO_EXISTE) {
      setErrorExe(r.error);
    } else {
      setErrorArriba(r.error);
    }
  }

  function alCancelar() {
    if (mismoBorrador(inicial, b)) onSalir();
    else setConfirmarSalida(true);
  }

  const bloqueado = guardando;

  return (
    <section className="tarjeta">
      <h2>{juego ? `Editar «${juego.nombre}»` : "Agregar juego"}</h2>

      {errorArriba && (
        <p className="error" role="alert" data-codigo={errorArriba.codigo}>
          {errorArriba.mensaje}
        </p>
      )}

      <form className="formulario" onSubmit={(e) => void alGuardar(e)} noValidate>
        <label className="campo-form">
          <span>Nombre</span>
          <input
            type="text"
            value={b.nombre}
            disabled={bloqueado}
            onChange={(e) => cambiar({ nombre: e.currentTarget.value })}
            aria-invalid={intento && errores.nombre !== undefined}
          />
          {intento && errores.nombre && <span className="error">{errores.nombre}</span>}
        </label>

        <div className="campo-form">
          <label htmlFor="editor-programa">Programa</label>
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
            <button type="button" onClick={() => void alBuscar()} disabled={bloqueado || exe.buscando}>
              {exe.buscando ? "Buscando…" : "Buscar…"}
            </button>
          </div>
          <span className="ayuda">
            Puede ser el juego o un launcher (p. ej. <code>steam.exe</code>)
          </span>
          {intento && errores.ruta_exe && <span className="error">{errores.ruta_exe}</span>}
          {errorExe && (
            <span className="error" role="alert" data-codigo={errorExe.codigo}>
              {errorExe.mensaje}
            </span>
          )}
        </div>

        <label className="campo-form">
          <span>Argumentos (opcional)</span>
          <input
            type="text"
            value={b.argumentos}
            disabled={bloqueado}
            onChange={(e) => cambiar({ argumentos: e.currentTarget.value })}
          />
          <span className="ayuda">
            Ejemplo para Steam: <code>-applaunch 291550</code>
          </span>
        </label>

        <label className="campo-form">
          <span>Proceso a vigilar (opcional)</span>
          <input
            type="text"
            value={b.proceso_vigilar}
            placeholder={nombreExe(b.ruta_exe) || "Juego.exe"}
            disabled={bloqueado}
            onChange={(e) => cambiar({ proceso_vigilar: e.currentTarget.value })}
          />
          <span className="ayuda">
            Si abres el juego con un launcher, pon aquí el <code>.exe</code> real del juego
          </span>
        </label>

        <label className="campo-form">
          <span>Monitor</span>
          <select
            value={b.monitor_id}
            disabled={bloqueado}
            onChange={(e) => cambiar({ monitor_id: e.currentTarget.value, modo: null })}
          >
            <option value={MONITOR_PRINCIPAL}>Principal</option>
            {otrosMonitores.map((m) => (
              <option key={m.id} value={m.id}>
                {m.nombre}
              </option>
            ))}
            {opcionExtra !== null && <option value={b.monitor_id}>{opcionExtra}</option>}
          </select>
          {monitor && <span className="ayuda">Modo actual: {formatearModo(monitor.modo_actual)}</span>}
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
            <span className="error" role="alert" data-codigo={errorModos.codigo}>
              {errorModos.mensaje}
            </span>
          )}
        </div>

        <div className="campo-form">
          <div className="fila-campo">
            <button
              type="button"
              onClick={() => {
                if (monitor && seleccionado) void sesion.aplicar(monitor.id, seleccionado);
              }}
              disabled={!puedeProbar}
            >
              Probar perfil
            </button>
          </div>
          {sesionDeAplicar && (
            <span className="nota">Cuando termines de probar, dale Restaurar arriba.</span>
          )}
          {sesionDeJuego && (
            <span className="nota">No se puede probar mientras hay un juego en curso.</span>
          )}
          {sesionIlegible && <span className="nota">Primero dale Restaurar arriba.</span>}
          {!sesionActiva && !sesionIlegible && conectado && esElActual && (
            <span className="nota">Ese modo ya está puesto.</span>
          )}
        </div>

        <div className="acciones">
          <button type="submit" disabled={bloqueado || seleccionado === null}>
            {guardando ? "Guardando…" : "Guardar"}
          </button>
          <button type="button" onClick={alCancelar} disabled={bloqueado}>
            Cancelar
          </button>
        </div>
      </form>

      <Confirmacion
        abierta={confirmarSalida}
        titulo="Cambios sin guardar"
        mensaje="Tienes cambios sin guardar. ¿Salir sin guardar?"
        textoConfirmar="Salir"
        textoCancelar="Seguir editando"
        onConfirmar={() => {
          setConfirmarSalida(false);
          onSalir();
        }}
        onCancelar={() => setConfirmarSalida(false)}
      />
    </section>
  );
}
