# ResLaunch

Aplicación de escritorio para Windows (Tauri 2 + React) que cambia la resolución de un monitor de forma **temporal** (p. ej. a 1440x1080 estirado), abre un juego y, cuando el juego se cierra, restaura el modo original.

## Estado

**En desarrollo.** Lo que ya funciona:

- Lista los monitores ("Pantalla 1" es siempre el principal) y sus modos. Si Windows da el nombre del monitor (el que viene en su EDID, p. ej. "AOC 24G2"), también se ve el modelo. Muchas pantallas de laptop y monitores genéricos no lo traen y salen sin modelo.
- Aplica un modo y lo restaura. Antes de cambiar nada guarda el modo original en `sesion.json`.
- **JUGAR:** aplica el perfil del juego, abre el exe (o su launcher, por ejemplo Steam) y vigila el proceso. Cuando el juego se cierra, restaura la pantalla sola. Si el juego no aparece en 120 s, también restaura.
- **Juegos de Steam sin escribir el proceso:** si el programa es `steam.exe` con `-applaunch <id>` y dejas el proceso a vigilar vacío, ResLaunch encuentra solo el juego mirando los `.exe` de su carpeta instalada, aunque el launcher se cierre al arrancar. Así no hace falta saber el nombre del `.exe` del juego.
- **DETENER:** restaura la pantalla sin cerrar el juego.
- Al arrancar, si quedó una sesión vieja (la app se cerró o la mataron), la limpia o restaura.
- Si el monitor de la sesión ya no existe (cambió el driver o se desconectó), restaura en el principal.
- **Biblioteca de juegos:** agregar, editar y borrar juegos desde la app (con el diálogo de Windows para elegir el `.exe`). Se guardan en `games.json` (ver más abajo).
- **Agregar fácil (NOOB) o completo (PRO):** el editor tiene un interruptor **NOOB / PRO**. En NOOB se elige el juego de la lista de Steam (con su portada) o con **BUSCAR .EXE**, y la pantalla se deja en **ESTIRADA 4:3** o **NORMAL**, sin escribir rutas, argumentos ni procesos. En PRO están todos los campos, más **DETECTAR** para elegir el proceso a vigilar de entre las ventanas abiertas. El interruptor solo cambia qué se ve: los dos editan el mismo juego y la app recuerda cuál usaste la última vez.
- No se puede editar ni borrar el juego que se está jugando (`JUEGO_EN_USO`).
- **PROBAR PERFIL** desde el editor: aplica el modo elegido para verlo antes de jugar; se vuelve atrás con **RESTAURAR**.
- Barra de sesión debajo del encabezado (en el editor solo aparece si tiene algo que decir), con confirmaciones para no dejar el juego "cortado".
- **Atajo de emergencia `Ctrl+Alt+Shift+R`:** restaura la pantalla desde cualquier lado (también dentro de un juego en pantalla completa), sin preguntar y sin cerrar el juego.
- **Ícono en la bandeja del sistema**, siempre. Durante una sesión de juego, la X oculta la ventana en la bandeja en vez de cerrar la app.
- Si `sesion.json` está dañado, la app vuelve la pantalla al modo de Windows en lugar de quedarse trabada (ver más abajo).
- **Portadas:** cada juego puede tener una imagen PNG, JPG o WebP de hasta 2 MB, que se elige desde el editor y se ve en la biblioteca (ver [Portadas](#portadas)).
- Ícono propio de la app (ventana, `.exe` y bandeja).
- Aspecto tipo terminal, rojo sobre negro, con la letra JetBrains Mono incluida en la app (solo los caracteres latinos; lo demás sale de Cascadia Mono o Consolas). De fondo, en todas las pantallas, cae una lluvia de caracteres que se puede apagar.

Comandos del backend: `listar_monitores`, `listar_modos`, `aplicar_modo`, `restaurar`, `estado_sesion`, `estado_atajo`, `listar_juegos`, `guardar_juego`, `borrar_juego`, `elegir_exe`, `elegir_imagen`, `poner_portada`, `quitar_portada`, `leer_portada`, `listar_juegos_steam`, `leer_portada_steam`, `poner_portada_steam`, `listar_ventanas`, `jugar`, `detener`, `estado_inicio`, `poner_inicio` y `salir`.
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

Todo es falso y en memoria: pantalla, sesión, juegos, procesos y los diálogos para elegir el exe y la imagen. **No toca la resolución real**, no escribe `sesion.json` ni `games.json` y no abre ningún programa ni ventana de Windows.

- Hay dos monitores falsos: "Pantalla 1" (principal, 1920x1080 @ 60 Hz con 1440x1080 disponible, modelo "Monitor Simulado 24") y "Pantalla 2" (1280x1024 @ 60 Hz, sin modelo).
- El atajo de emergencia es falso: no se registra en Windows (`estado_atajo` dice que sí, pero no hay forma de pulsarlo). El ícono de la bandeja sí aparece.
- Trae tres juegos de ejemplo: "Juego de prueba", que "aparece" a los ~4 s y "se cierra" solo a los ~20 s (la pantalla vuelve unos 2 s después); "Juego sin exe", que da `EXE_NO_EXISTE` al jugar o al guardar; y "Juego de Steam (demo)", que simula un lanzamiento con Steam sin proceso a vigilar y recorre el mismo flujo (esperando → detectado → cerrado → restaurado).
- **BUSCAR…** / **BUSCAR .EXE** devuelve siempre `C:\Juegos\Demo\demo.exe` (la ruta del "Juego de prueba").
- **Lista de Steam (NOOB):** trae tres juegos de ejemplo (Portal y Half-Life 2 con portada, Baldur's Gate 3 sin portada). La variable `RESLAUNCH_SIM_STEAM` cambia el estado sin recompilar: `sin_steam` (no se encontró Steam), `vacio` (Steam sin juegos) y `fallo` (`FALLO_STEAM` con **REINTENTAR**). Sin la variable, los tres juegos.
- **DETECTAR (PRO):** muestra siempre tres ventanas de ejemplo (Bloc de notas · `notepad.exe`, Calculadora · `ApplicationFrameHost.exe`, Juego de prueba · `demo.exe`).
- Elegir una imagen de portada devuelve siempre `C:\Imagenes\portada-demo.png`, un PNG de 1×1 que existe solo en memoria. Cualquier otra ruta da `IMAGEN_INVALIDA`.
- Los juegos que se crean o editan, y sus portadas, se pierden al cerrar la app.

```powershell
npm run tauri dev -- --features simulado
```

### Modo real

> ⚠️ **Advertencia:** el modo real **cambia la resolución de tu pantalla** cuando se aplica un modo. El cambio es temporal (no se guarda en la configuración de Windows) y se deshace con **RESTAURAR** o **DETENER** en la barra. Si algo sale mal, cerrar sesión o reiniciar Windows vuelve a la resolución configurada.

```powershell
npm run tauri dev
```

En el modo real, la sesión se guarda en `%APPDATA%\com.reslaunch.app\sesion.json`, los juegos en `%APPDATA%\com.reslaunch.app\games.json` y las portadas en `%APPDATA%\com.reslaunch.app\portadas\`.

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
- **`proceso_vigilar`**: el proceso real del juego, que es el que se vigila (por ejemplo, `Brawlhalla.exe` y no `steam.exe`). No importan las mayúsculas. Si está vacío hay dos casos: con un juego de Steam (`steam.exe` y `-applaunch <id>` en los argumentos), ResLaunch mira los `.exe` de la carpeta instalada del juego y detecta solo cuál es el juego; en cualquier otro caso se vigila el propio `ruta_exe` por su nombre de archivo.
- **`portada`**: la pone la app (`"portadas/<id>.png"`, `.jpg` o `.webp`, relativa a la carpeta de la app) o `null`. Al guardar un juego desde el editor se conserva la que tenía. Una ruta absoluta o con `..` escrita a mano cuenta como "sin portada".
- **`perfil`**: el modo que se aplica al jugar. Conviene `"monitor_id": "principal"`: el `DeviceName` (`\\.\DISPLAY1`) puede cambiar al reinstalar el driver de video.
- Pueden faltar `argumentos`, `proceso_vigilar`, `portada`, `creado` y `actualizado`. `creado` y `actualizado` los pone la app (ISO 8601 UTC), y el `id` de un juego nuevo es un UUID.
- Cuando la app escribe el archivo, lo hace de forma atómica (un temporal en la misma carpeta que después se renombra) y con todos los campos de cada juego. Un archivo escrito a mano queda con los mismos juegos y valores, pero con otro formato: sin BOM, con todos los campos y sin campos extra.
- Si el archivo no se puede leer (JSON roto o `version_esquema` distinta de 1), la app da `DATOS_INVALIDOS`, **no lo toca** (tampoco al guardar o borrar) y guarda una copia en `games.json.dañado`. Si un juego tiene datos inválidos (`id` vacío o repetido, `ruta_exe` vacía, `ancho`/`alto`/`hz` en 0), el error dice cuál es, y no se puede guardar ni borrar hasta corregirlo.

## Portadas

- Se aceptan **PNG, JPG y WebP de hasta 2 MB** (2 097 152 bytes). El tipo se reconoce por el contenido del archivo, no por la extensión: un `.png` que en realidad es texto da `IMAGEN_INVALIDA`.
- La imagen elegida se **copia** a `portadas\<id>.<png|jpg|webp>` (la extensión sale del tipo real); el archivo original no se toca. Cambiar de PNG a JPG borra la copia anterior.
- Se puede poner o quitar la portada aunque el juego se esté jugando.
- Quitar la portada o borrar el juego borra su copia en `portadas\`. La app solo borra archivos `portadas\<id>.*`, nunca otra ruta escrita a mano en `games.json`.
- La ventana la recibe como `data:image/...;base64,...` (por eso la CSP permite `img-src 'self' data:`); no hace falta acceso a archivos ni red.
- La ventana pide las portadas de a una y recuerda las últimas 40 que mostró; mientras llegan, cada juego muestra su inicial.

Desde el editor:

- **CAMBIAR** abre el diálogo para elegir la imagen y **QUITAR** la saca.
- En un juego que ya existe, los dos **se guardan al momento** (no esperan a **GUARDAR**, y **CANCELAR** no los deshace).
- En un juego nuevo, antes de guardar solo se ve el nombre del archivo elegido; la portada se pone al darle **GUARDAR**. Si el juego se guarda pero la imagen no sirve, el juego queda guardado sin portada y el editor sigue abierto con el error, para elegir otra.
- Si la imagen no sirve se ve `✕ IMAGEN_INVALIDA :: …` debajo de la portada, y la que había queda igual.

## Ícono de la app

Sale de `app-icon.png` (1024x1024) en la raíz. Para regenerarlo después de cambiar esa imagen:

```powershell
npm run tauri icon app-icon.png
```

Escribe los íconos en `src-tauri\icons\` (`icon.ico` es el del `.exe`, la ventana y la bandeja). Las carpetas `android\` e `ios\` que también crea no se usan y se pueden borrar. La próxima compilación toma el ícono nuevo sola.

## `sesion.json`

Lo escribe la app cuando aplica un modo o abre un juego (el modo original, el aplicado y, cuando aparece el juego, su `pid`) y lo borra al restaurar. No hace falta tocarlo.

Si está **dañado** (JSON roto, otra forma, o una sesión activa sin `monitor_id` o sin `modo_original`):

- Mientras tanto, `estado_sesion`, aplicar, jugar, guardar y borrar juegos dan `DATOS_INVALIDOS` y no escriben nada.
- Al arrancar la app, con **RESTAURAR**, **DETENER**, el atajo, la bandeja o al cerrar la app, se hace una **salida de emergencia**: todos los monitores vuelven al modo guardado en Windows, se guarda una copia en `sesion.json.dañado` (solo si no existe o es distinta) y se borra `sesion.json`. El aviso es `modo-restaurado` con motivo `sesion_danada`, y en la consola queda "Se restauró la pantalla porque los datos de la sesión estaban dañados".
- Si no se puede volver al modo de Windows, da `FALLO_RESTAURAR` y el archivo no se toca.
- Si el archivo no se puede ni abrir (bloqueado por otro programa o sin permisos), no cuenta como dañado: sigue `DATOS_INVALIDOS` sin tocar nada.

## Uso

### Encabezado

Arriba de todo, el encabezado muestra el modo actual del monitor principal; con una sesión, el modo aplicado (en rojo). A la derecha, el botón **AJUSTES** abre la pantalla de ajustes; aparece solo en la lista de juegos (no en el editor ni dentro de Ajustes, donde está **VOLVER**).

### Ajustes

Con el botón **AJUSTES** del encabezado. Por ahora tiene el switch **INICIAR CON WINDOWS** (ver [Iniciar con Windows](#iniciar-con-windows)). **VOLVER** regresa a la lista.

### Barra de sesión

Debajo del encabezado:

- Muestra el estado: `> SIN CAMBIOS`, `> APLICANDO…`, `> MODO APLICADO`, `> ESPERANDO EL JUEGO…`, `> JUGANDO`, `> RESTAURANDO…` o `> ERROR`.
- Si hay una sesión activa, la barra se ilumina en rojo y muestra el juego y `original 1920x1080@60 → aplicado 1440x1080@144`.
- Los errores se ven como `✕ CODIGO :: mensaje`.
- También muestra el último error, incluidos los que llegan solos, como `PROCESO_NO_DETECTADO` y `FALLO_RESTAURAR`. El error de **JUGAR** aparece dentro de la tarjeta de ese juego.
- En una sesión de juego aparece **[ DETENER ]** (con el aviso "No cierres ResLaunch mientras juegas…"), en la barra y en la tarjeta del juego. **DETENER** pregunta antes ("¿Detener con el juego abierto?") solo si el juego ya apareció.
- Después de **PROBAR PERFIL** aparece **[ RESTAURAR ]**.
- Cuando la pantalla vuelve a la normal, dice por qué: el juego se cerró, DETENER, el atajo, el ícono de la bandeja, un error o datos de la sesión dañados.
- Con una sesión recuerda el atajo de emergencia (`emergencia :: Ctrl+Alt+Shift+R`). Si el atajo no está disponible, lo avisa siempre.
- En el editor, la barra solo aparece si tiene algo que decir (una sesión, un error o un aviso).
- Si los datos de la sesión (`sesion.json`) están dañados, muestra el error y **RESTAURAR**: vuelve a la resolución configurada en Windows. Hasta entonces no se puede **JUGAR** ni **PROBAR PERFIL**.
- Al volver a la ventana, la barra se actualiza sola.

### Atajo de emergencia: `Ctrl+Alt+Shift+R`

Funciona aunque ResLaunch esté oculta o el juego esté en pantalla completa exclusiva:

- Con una sesión de juego hace lo mismo que **DETENER**: restaura la pantalla y deja de vigilar el juego. **No cierra el juego** (queda en la resolución normal, posiblemente cortado).
- Después de **PROBAR PERFIL** hace lo mismo que **RESTAURAR**.
- Sin sesión, no hace nada.
- No pregunta. Apretarlo dos veces seguidas restaura una sola vez.
- Si otra app ya usa esa combinación, ResLaunch funciona igual pero sin atajo (`estado_atajo` dice `registrado: false`).

### Bandeja del sistema

El ícono de ResLaunch está siempre en la bandeja (junto al reloj; puede estar dentro de la flechita de íconos ocultos).

- **Clic** en el ícono: muestra la ventana.
- **Clic derecho**: **Mostrar**, **Detener** (con un juego) o **Restaurar pantalla** (después de **PROBAR PERFIL**; sin sesión aparece deshabilitado) y **Salir**.
- **Salir** sin sesión cierra la app. Con una sesión activa muestra la ventana y pregunta **Salir** / **Cancelar**. Con un juego avisa que el juego no se cierra y que, si está en pantalla completa, se puede ver cortado. Al salir, la pantalla se restaura; Cancelar no hace nada.
- **La X durante una sesión de juego oculta la ventana** en la bandeja: la app sigue vigilando el juego y el atajo sigue activo. Sin una sesión de juego, la X cierra la app como siempre.

### Biblioteca

- Cada juego muestra su portada (o su inicial en rojo si no tiene), el nombre, el perfil (`1440x1080 @ 144Hz · principal`, `· DISPLAY2` o `· no conectado`) y los botones **JUGAR**, **EDITAR** y **BORRAR**.
- El juego de la sesión brilla en rojo, con `● ESPERANDO` (hasta que aparece) o `● EN CURSO`, y solo tiene **[ DETENER ]**.
- Mientras hay una sesión (de un juego o de **PROBAR PERFIL**), o mientras se aplica o se restaura, los demás juegos y **+ AGREGAR** quedan deshabilitados. ResLaunch nunca cierra el juego: mientras siga abierto, la sesión sigue activa.
- Con los datos de la sesión dañados, **JUGAR** queda deshabilitado hasta darle **RESTAURAR**.
- Sin juegos, se ve `SIN JUEGOS TODAVÍA` con **+ AGREGAR JUEGO**.
- **BORRAR** pregunta antes. Solo quita el juego de ResLaunch (y la copia de su portada); no toca el juego en el disco.
- Si `games.json` está dañado, se muestra el error y no se puede agregar hasta corregirlo.
- En una ventana de 600 px de ancho o menos, los botones de cada juego bajan a su propia fila y el editor pasa a una columna.

### Lluvia

- Cae detrás de todas las pantallas. El botón `lluvia: ON/OFF` (abajo a la derecha) la apaga, y la app lo recuerda.
- Durante una sesión de juego se queda quieta en el último cuadro, sin gastar nada. También se para con la ventana oculta o minimizada.
- Si en Windows están desactivados los "Efectos de animación", se ve un cuadro quieto (el botón sigue funcionando).

### Agregar un juego

**+ AGREGAR** (o **+ AGREGAR JUEGO** con la biblioteca vacía) abre el editor. Arriba, el interruptor **NOOB / PRO** elige qué tan completo es. La **Portada** (opcional, **CAMBIAR** para elegir la imagen, ver [Portadas](#portadas)) y el **Nombre** están en los dos. **GUARDAR** guarda; **CANCELAR** sale directo si no cambiaste nada y, si hay cambios, pregunta antes.

#### NOOB (lo fácil)

1. **Juego**: elígelo de la lista de tu biblioteca de **Steam** (con buscador y portada) o con **BUSCAR .EXE** si no está en Steam o no tienes Steam. Con un juego de Steam, el nombre se completa solo y no hay que escribir rutas ni procesos.
2. **Pantalla**: **ESTIRADA 4:3** (la resolución 4:3 con el mismo alto que tu pantalla, p. ej. 1440x1080 en una de 1080, o 1600x1200 en una de 1200) o **NORMAL** (deja tu resolución actual, sin estirar). Si tu pantalla no ofrece esa resolución 4:3, ESTIRADA avisa que hay que crearla como resolución personalizada en el panel de tu tarjeta gráfica (AMD Software, Panel de control de NVIDIA…).
3. Si tienes más de un monitor, aparece el selector de **Monitor**.

#### PRO (todo a mano)

1. **Programa**: escribe la ruta o usa **BUSCAR…**. Puede ser el juego o un launcher (p. ej. `steam.exe`).
2. **Argumentos** (opcional): la línea de comandos del programa.
3. **Proceso a vigilar** (opcional): el `.exe` real del juego. Debajo, una ayuda según el programa: con un juego de Steam puedes dejarlo vacío (ResLaunch lo detecta solo por la carpeta del juego); con otro launcher conocido conviene el `.exe` del juego o **DETECTAR**; con un exe normal, vacío = se vigila ese exe. **DETECTAR** abre la lista de ventanas abiertas (proceso y título) para elegir una con un clic; con eso solo se completa el proceso.
4. **Monitor**: `\\.\DISPLAY1 · Principal (modelo)` (lo normal) o `\\.\DISPLAYn · Secundario (modelo)`; sin el paréntesis si Windows no da el modelo. Debajo se ve el modo actual. Si el perfil apunta a un monitor que no está conectado, aparece como "No conectado" y se conserva.
5. **Modo**: viene preseleccionado el mismo que en NOOB (**ESTIRADA 4:3** de tu pantalla —p. ej. 1440x1080— o, si no existe, el modo actual), pero puedes elegir cualquier otro de la lista. Si una resolución no aparece, hay que crearla como resolución personalizada en el panel de tu tarjeta gráfica.

En los dos, **PROBAR PERFIL** (opcional) aplica el modo ahora para verlo; cuando termines, dale **RESTAURAR** en la barra. Si el programa no existe, el error aparece al **GUARDAR**, junto al campo.

> **Riot (Valorant, LoL):** si el programa es el cliente de Riot (`RiotClientServices.exe`), ResLaunch avisa que hay que darle JUGAR dentro del cliente de Riot en los primeros 120 s, o la pantalla se restaura sola.

Ejemplo en PRO con un juego de Steam (Brawlhalla) —en NOOB alcanza con elegirlo de la lista:

| Campo | Valor |
|---|---|
| Programa | `C:\Program Files (x86)\Steam\steam.exe` |
| Argumentos | `-applaunch 291550` |
| Proceso a vigilar | `Brawlhalla.exe` (o vacío) |
| Monitor | `\\.\DISPLAY1 · Principal` |
| Modo | 1440x1080 @ 144Hz |

El número de `-applaunch` es el id de la app en Steam (sale en la URL de su página en la tienda). Al ser un juego de Steam, el proceso a vigilar puede quedar vacío: ResLaunch lo detecta solo por la carpeta del juego.

## Iniciar con Windows

ResLaunch puede arrancar junto con Windows, al iniciar sesión en tu usuario. Viene **desactivado de fábrica**; se prende y se apaga con el switch **INICIAR CON WINDOWS** en **AJUSTES** (el botón arriba a la derecha).

- Cuando arranca así, lo hace **oculto**: solo aparece el ícono en la bandeja, sin abrir la ventana ni hacerla parpadear. La ventana se abre con un clic en ese ícono.
- Corre **una sola copia** a la vez. Si ResLaunch ya está abierto —incluso oculto en la bandeja— y lo vuelves a abrir, no se abre otra copia: se muestra la ventana de la que ya estaba.
- El inicio con Windows es solo para tu usuario y no necesita permisos de administrador.
- Si lo apagaste desde el **Administrador de tareas** (pestaña *Aplicaciones de arranque*), el switch se ve en **OFF** y en gris, con un aviso: Windows lo tiene apagado y hay que volver a prenderlo desde ahí (la app no puede hacerlo por ti).

## Armar la carpeta del paquete

Para repartir ResLaunch como paquete de Windows, primero se arma su carpeta con el script `msix\preparar.cmd`, que compila la app y copia el ejecutable, el manifiesto y los íconos en `dist-msix\`:

```powershell
msix\preparar.cmd release
```

Usa `debug` en vez de `release` para una versión de prueba. El script no empaqueta ni instala nada: a partir de esa carpeta, el paquete se arma con la herramienta winapp CLI.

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
cargo test --all-targets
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
