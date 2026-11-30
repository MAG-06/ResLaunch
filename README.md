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
- La lista de juegos se lee de `games.json` (ver más abajo). Por ahora se edita a mano.
- La interfaz sigue siendo la pantalla de prueba. Ya tiene una barra de sesión con eventos, Jugar y Detener con una lista de juegos de prueba, y confirmaciones para no dejar el juego "cortado". Falta la biblioteca de juegos (por ahora se usa una pantalla de prueba).

Comandos del backend: `listar_monitores`, `listar_modos`, `aplicar_modo`, `restaurar`, `estado_sesion`, `listar_juegos`, `jugar` y `detener`.
Eventos: `sesion-iniciada`, `juego-detectado`, `juego-cerrado`, `modo-restaurado` y `error`.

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

Todo es falso y en memoria: pantalla, sesión, juegos y procesos. **No toca la resolución real**, no escribe `sesion.json` ni `games.json` y no abre ningún programa. Trae dos juegos de ejemplo: "Juego de prueba", que "aparece" a los ~4 s y "se cierra" a los ~22 s, y "Juego sin exe", que da `EXE_NO_EXISTE`.

```powershell
npm run tauri dev -- --features simulado
```

### Modo real

> ⚠️ **Advertencia:** el modo real **cambia la resolución de tu pantalla** cuando se aplica un modo. El cambio es temporal (no se guarda en la configuración de Windows) y se deshace con "restaurar". Si algo sale mal, cerrar sesión o reiniciar Windows vuelve a la resolución configurada.

```powershell
npm run tauri dev
```

En el modo real, la sesión se guarda en `%APPDATA%\com.reslaunch.app\sesion.json` y los juegos en `%APPDATA%\com.reslaunch.app\games.json`.

Build portable (con consola al lado, donde se ven los mensajes del backend):

```powershell
npm run tauri build -- --debug --no-bundle
```

El exe queda en `src-tauri\target\debug\reslaunch.exe`.

## `games.json`

Se crea vacío la primera vez que la app lo necesita. Por ahora se edita a mano, con la app cerrada o abierta (se vuelve a leer cada vez):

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
- Pueden faltar `argumentos`, `proceso_vigilar`, `portada`, `creado` y `actualizado`.
- Si el archivo no se puede leer (JSON roto o `version_esquema` distinta de 1), la app da `DATOS_INVALIDOS`, **no lo toca** y guarda una copia en `games.json.dañado`. Si un juego tiene datos inválidos (`id` vacío o repetido, `ruta_exe` vacía, `ancho`/`alto`/`hz` en 0), el error dice cuál es.

## Pantalla de prueba

Al abrir la app aparece una pantalla de prueba temporal (más adelante la reemplaza la biblioteca de juegos):

- **Barra de sesión** (arriba, siempre visible):
  - Muestra el estado: `Sin cambios`, `Aplicando…`, `Modo aplicado`, `Esperando el juego…`, `Jugando`, `Restaurando…` o `Error`.
  - Si hay una sesión activa, muestra el juego activo y el modo original guardado.
  - También muestra el mensaje del último error, incluidos los que llegan por evento, como `PROCESO_NO_DETECTADO` y `FALLO_RESTAURAR`.
  - En una sesión de juego aparece **Detener**, junto con el aviso "No cierres ResLaunch mientras juegas…".
  - En una sesión de "Aplicar" aparece **Restaurar**.
- **Monitor**: muestra el nombre ("Pantalla 1") y el modo actual del monitor principal. Se vuelve a leer cada vez que la resolución pudo cambiar, ya sea por una acción, un evento o un error.
- **Cambiar modo**:
  - Un selector con los modos del monitor. Viene preseleccionado **1440x1080** con el Hz actual del monitor si existe y, si no, con el Hz más alto disponible.
  - Si el monitor no ofrece 1440x1080, avisa que hay que crearla como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…).
  - **Aplicar** se deshabilita si el modo elegido es el que ya está puesto, si hay una sesión activa o si hay una acción en curso.
- **Juegos (prueba)**:
  - Lista solo de lectura de `games.json`, con el nombre, el perfil (`1440x1080 @ 144`) y un botón **Jugar**. Jugar se deshabilita si hay una sesión activa.
  - Si no hay juegos, dice "No hay juegos en games.json". Si el archivo está dañado, muestra el mensaje de `DATOS_INVALIDOS`.
- **Confirmaciones**, con un modal propio:
  - **Detener** pregunta antes si el juego ya se detectó o si no se sabe. Si todavía se está esperando el juego, detiene sin preguntar.
  - **Cerrar la ventana** durante una sesión de juego pregunta "Cerrar igual" o "Cancelar".
  - Si algo falla en esa pregunta, la ventana se cierra igual.

En modo simulado, el monitor es un "Pantalla 1" falso a 1920x1080 @ 60 Hz con 1440x1080 disponible. Hay dos juegos:

- "Juego de prueba": aparece a los ~4 s y se cierra solo a los ~22 s.
- "Juego sin exe": da `EXE_NO_EXISTE`.

Se puede probar todo sin tocar la pantalla real.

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
