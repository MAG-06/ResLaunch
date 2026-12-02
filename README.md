# ResLaunch

Aplicación de escritorio para Windows (Tauri 2 + React) que cambia la resolución de un monitor de forma **temporal** (p. ej. a 1440x1080 estirado), abre un juego y, cuando el juego se cierra, restaura el modo original.

## Estado

**En desarrollo.** Lo que ya funciona:

- Lista los monitores ("Pantalla 1" es siempre el principal) y sus modos.
- Aplica un modo y lo restaura. Antes de cambiar nada guarda el modo original en `sesion.json`.
- **Jugar:** aplica el perfil del juego, abre el exe (o su launcher, por ejemplo Steam) y vigila el proceso. Cuando el juego se cierra, restaura la pantalla sola. Si el juego no aparece en 120 s, también restaura.
- **Detener:** restaura la pantalla sin cerrar el juego.
- Al arrancar, si quedó una sesión vieja (la app se cerró o la mataron), la limpia o restaura.
- Si el monitor de la sesión ya no existe (cambió el driver o se desconectó), restaura en el principal.
- **Biblioteca de juegos:** agregar, editar y borrar juegos desde la app (con el diálogo de Windows para elegir el `.exe`). Se guardan en `games.json` (ver más abajo).
- No se puede editar ni borrar el juego que se está jugando (`JUEGO_EN_USO`).
- **Probar perfil** desde el editor: aplica el modo elegido para verlo antes de jugar; se vuelve atrás con Restaurar.
- Barra de sesión siempre visible, con confirmaciones para no dejar el juego "cortado".
- **Atajo de emergencia `Ctrl+Alt+Shift+R`:** restaura la pantalla desde cualquier lado (también dentro de un juego en pantalla completa), sin preguntar y sin cerrar el juego.
- **Ícono en la bandeja del sistema**, siempre. Durante una sesión de juego, la X oculta la ventana en la bandeja en vez de cerrar la app.
- Si `sesion.json` está dañado, la app vuelve la pantalla al modo de Windows en lugar de quedarse trabada (ver más abajo).

**Todavía no:** portadas (cada juego muestra la inicial de su nombre).

Comandos del backend: `listar_monitores`, `listar_modos`, `aplicar_modo`, `restaurar`, `estado_sesion`, `estado_atajo`, `listar_juegos`, `guardar_juego`, `borrar_juego`, `elegir_exe`, `jugar`, `detener` y `salir`.
Eventos: `sesion-iniciada`, `juego-detectado`, `juego-cerrado`, `modo-restaurado`, `error` y `salir-solicitado`.

## Requisitos

- Windows 10/11 x64.
- Rust estable (`stable-x86_64-pc-windows-msvc`) con las Build Tools de Visual Studio (C++).
- Node.js con npm.
- WebView2 (viene con Windows 11).

```powershell
npm install
```

## Cómo correrla

### Modo simulado (recomendado para desarrollar)

Todo es falso y en memoria: pantalla, sesión, juegos, procesos y el diálogo para elegir el exe. **No toca la resolución real**, no escribe `sesion.json` ni `games.json` y no abre ningún programa ni ventana de Windows.

- El monitor es un "Pantalla 1" falso a 1920x1080 @ 60 Hz con 1440x1080 disponible.
- El atajo de emergencia es falso: no se registra en Windows (`estado_atajo` dice que sí, pero no hay forma de pulsarlo). El ícono de la bandeja sí aparece.
- Trae dos juegos de ejemplo: "Juego de prueba", que "aparece" a los ~4 s y "se cierra" solo a los ~20 s (la pantalla vuelve unos 2 s después), y "Juego sin exe", que da `EXE_NO_EXISTE` al jugar o al guardar.
- **Buscar…** devuelve siempre `C:\Juegos\Demo\demo.exe` (la ruta del "Juego de prueba").
- Los juegos que se crean o editan se pierden al cerrar la app.

```powershell
npm run tauri dev -- --features simulado
```

### Modo real

> ⚠️ **Advertencia:** el modo real **cambia la resolución de tu pantalla** cuando se aplica un modo. El cambio es temporal (no se guarda en la configuración de Windows) y se deshace con **Restaurar** o **Detener** en la barra. Si algo sale mal, cerrar sesión o reiniciar Windows vuelve a la resolución configurada.

```powershell
npm run tauri dev
```

En el modo real, la sesión se guarda en `%APPDATA%\com.reslaunch.app\sesion.json` y los juegos en `%APPDATA%\com.reslaunch.app\games.json`.

Build portable (con consola al lado, donde se ven los mensajes del backend):

```powershell
npm run tauri build -- --debug --no-bundle
```

El exe queda en `src-tauri\target\debug\reslaunch.exe`. En esta build, **Ctrl+Shift+I** abre las herramientas de desarrollo (consola).

## `games.json`

Se crea vacío la primera vez que la app lo necesita. La app lo escribe al crear, editar o borrar juegos; también se puede editar a mano, con la app cerrada o abierta (se vuelve a leer cada vez). Este es el formato, como referencia:

```json
{
  "version_esquema": 1,
  "juegos": [
    {
      "id": "brawlhalla",
      "nombre": "Brawlhalla",
      "ruta_exe": "C:\\Program Files (x86)\\Steam\\steam.exe",
      "argumentos": "-applaunch 291550",
      "proceso_vigilar": "Brawlhalla.exe",
      "portada": null,
      "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 144 }
    },
    {
      "id": "charmap",
      "nombre": "Mapa de caracteres",
      "ruta_exe": "C:\\Windows\\System32\\charmap.exe",
      "argumentos": "",
      "proceso_vigilar": "",
      "perfil": { "monitor_id": "principal", "ancho": 1440, "alto": 1080, "hz": 144 }
    }
  ]
}
```

- **`ruta_exe`**: el exe que se abre. Puede ser el juego o un launcher (en el ejemplo, Steam). En JSON, cada `\` se escribe `\\`.
- **`argumentos`**: la línea de comandos, tal cual. `steam.exe -applaunch <id de la app>` abre un juego de Steam.
- **`proceso_vigilar`**: el proceso real del juego, que es el que se vigila (por ejemplo, `Brawlhalla.exe` y no `steam.exe`). Si está vacío, se usa el nombre del archivo de `ruta_exe`. No importan las mayúsculas.
- **`perfil`**: el modo que se aplica al jugar. Conviene `"monitor_id": "principal"`: el `DeviceName` (`\\.\DISPLAY1`) puede cambiar al reinstalar el driver de video.
- Pueden faltar `argumentos`, `proceso_vigilar`, `portada`, `creado` y `actualizado`. `creado` y `actualizado` los pone la app (ISO 8601 UTC), y el `id` de un juego nuevo es un UUID.
- Cuando la app escribe el archivo, lo hace de forma atómica (un temporal en la misma carpeta que después se renombra) y con todos los campos de cada juego. Un archivo escrito a mano queda con los mismos juegos y valores, pero con otro formato: sin BOM, con todos los campos y sin campos extra.
- Si el archivo no se puede leer (JSON roto o `version_esquema` distinta de 1), la app da `DATOS_INVALIDOS`, **no lo toca** (tampoco al guardar o borrar) y guarda una copia en `games.json.dañado`. Si un juego tiene datos inválidos (`id` vacío o repetido, `ruta_exe` vacía, `ancho`/`alto`/`hz` en 0), el error dice cuál es, y no se puede guardar ni borrar hasta corregirlo.

## `sesion.json`

Lo escribe la app cuando aplica un modo o abre un juego (el modo original, el aplicado y, cuando aparece el juego, su `pid`) y lo borra al restaurar. No hace falta tocarlo.

Si está **dañado** (JSON roto, otra forma, o una sesión activa sin `monitor_id` o sin `modo_original`):

- Mientras tanto, `estado_sesion`, aplicar, jugar, guardar y borrar juegos dan `DATOS_INVALIDOS` y no escriben nada.
- Al arrancar la app, con **Restaurar**, **Detener**, el atajo, la bandeja o al cerrar la app, se hace una **salida de emergencia**: todos los monitores vuelven al modo guardado en Windows, se guarda una copia en `sesion.json.dañado` (solo si no existe o es distinta) y se borra `sesion.json`. El aviso es `modo-restaurado` con motivo `sesion_danada`, y en la consola queda "Se restauró la pantalla porque los datos de la sesión estaban dañados".
- Si no se puede volver al modo de Windows, da `FALLO_RESTAURAR` y el archivo no se toca.
- Si el archivo no se puede ni abrir (bloqueado por otro programa o sin permisos), no cuenta como dañado: sigue `DATOS_INVALIDOS` sin tocar nada.

## Uso

### Barra de sesión

Arriba de todo, siempre visible:

- Muestra el estado: `Sin cambios`, `Aplicando…`, `Modo aplicado`, `Esperando el juego…`, `Jugando`, `Restaurando…` o `Error`.
- Si hay una sesión activa, muestra el juego y el modo original guardado.
- También muestra el último error, incluidos los que llegan solos, como `PROCESO_NO_DETECTADO` y `FALLO_RESTAURAR`.
- En una sesión de juego aparece **Detener** (con el aviso "No cierres ResLaunch mientras juegas…"). Detener pregunta antes solo si el juego ya apareció.
- Después de **Probar perfil** aparece **Restaurar**.
- Cuando la pantalla vuelve a la normal, dice por qué: el juego se cerró, Detener, el atajo, el ícono de la bandeja, un error o datos de la sesión dañados.
- Abajo recuerda el atajo de emergencia ("Emergencia: Ctrl+Alt+Shift+R"), o avisa si no está disponible.
- Si los datos de la sesión (`sesion.json`) están dañados, muestra el error y **Restaurar**: vuelve a la resolución configurada en Windows. Hasta entonces no se puede **Jugar** ni **Probar perfil**.
- Al volver a la ventana, la barra se actualiza sola.

### Atajo de emergencia: `Ctrl+Alt+Shift+R`

Funciona aunque ResLaunch esté oculta o el juego esté en pantalla completa exclusiva:

- Con una sesión de juego hace lo mismo que **Detener**: restaura la pantalla y deja de vigilar el juego. **No cierra el juego** (queda en la resolución normal, posiblemente cortado).
- Después de **Probar perfil** hace lo mismo que **Restaurar**.
- Sin sesión, no hace nada.
- No pregunta. Apretarlo dos veces seguidas restaura una sola vez.
- Si otra app ya usa esa combinación, ResLaunch funciona igual pero sin atajo (`estado_atajo` dice `registrado: false`).

### Bandeja del sistema

El ícono de ResLaunch está siempre en la bandeja (junto al reloj; puede estar dentro de la flechita de íconos ocultos).

- **Clic** en el ícono: muestra la ventana.
- **Clic derecho**: **Mostrar**, **Detener** (con un juego) o **Restaurar pantalla** (después de Probar perfil; sin sesión aparece deshabilitado) y **Salir**.
- **Salir** sin sesión cierra la app. Con una sesión activa muestra la ventana y pregunta **Salir** / **Cancelar**. Con un juego avisa que el juego no se cierra y que, si está en pantalla completa, se puede ver cortado. Al salir, la pantalla se restaura; Cancelar no hace nada.
- **La X durante una sesión de juego oculta la ventana** en la bandeja: la app sigue vigilando el juego y el atajo sigue activo. Sin una sesión de juego, la X cierra la app como siempre.

### Biblioteca

- Cada juego muestra su inicial, el nombre, el perfil (`1440x1080 @ 144 · Principal`) y los botones **Jugar**, **Editar** y **Borrar**.
- **Jugar** se deshabilita mientras hay cualquier sesión activa (o si los datos de la sesión están dañados, hasta darle Restaurar).
- **Editar** y **Borrar** se deshabilitan en el juego que se está jugando. ResLaunch nunca cierra el juego: mientras siga abierto, la sesión sigue activa.
- **Borrar** pregunta antes. Solo quita el juego de ResLaunch; no toca nada en el disco.
- Si `games.json` está dañado, se muestra el error y no se puede agregar hasta corregirlo.

### Agregar un juego

1. **Agregar juego**.
2. **Nombre**: como quieras que aparezca.
3. **Programa**: escribe la ruta o usa **Buscar…**. Puede ser el juego o un launcher.
4. **Argumentos** (opcional): la línea de comandos del programa.
5. **Proceso a vigilar** (opcional): el `.exe` real del juego. Hace falta cuando el programa es un launcher; si queda vacío, se vigila el propio programa.
6. **Monitor**: "Principal" (lo normal) o "Pantalla N". Si el perfil apunta a un monitor que no está conectado, aparece como "No conectado" y se conserva.
7. **Modo**: viene preseleccionado **1440x1080** con el Hz actual del monitor si existe y, si no, con el Hz más alto. Si el monitor no ofrece 1440x1080, avisa que hay que crearla como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…).
8. **Probar perfil** (opcional): aplica el modo ahora para verlo. Cuando termines, dale **Restaurar** en la barra.
9. **Guardar**. Si el programa no existe, el error aparece junto al campo.

Ejemplo con un juego de Steam (Brawlhalla):

| Campo | Valor |
|---|---|
| Programa | `C:\Program Files (x86)\Steam\steam.exe` |
| Argumentos | `-applaunch 291550` |
| Proceso a vigilar | `Brawlhalla.exe` |
| Monitor | Principal |
| Modo | 1440x1080 @ 144 Hz |

El número de `-applaunch` es el id de la app en Steam (sale en la URL de su página en la tienda).

Cancelar sale directo si no cambiaste nada; si hay cambios, pregunta antes.

## Comandos de verificación

En `src-tauri/`:

```powershell
cargo fmt --check
```

```powershell
cargo clippy -- -D warnings
```

```powershell
cargo clippy --features simulado -- -D warnings
```

```powershell
cargo test
```

```powershell
cargo test --features simulado
```

```powershell
cargo clippy --all-targets -- -D warnings
```

```powershell
cargo clippy --all-targets --features simulado -- -D warnings
```

En la raíz:

```powershell
npx tsc --noEmit
```

```powershell
npm run build
```

Los tests nunca cambian la resolución real ni abren o miran procesos: usan los adaptadores simulados y carpetas temporales.
