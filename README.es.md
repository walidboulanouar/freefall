<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-logo-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-logo-light.png">
    <img src="assets/freefall-logo-light.png" alt="Freefall" width="320">
  </picture>
</h1>

<p align="center">
  <a href="https://github.com/walidboulanouar/freefall/actions/workflows/ci.yml"><img src="https://github.com/walidboulanouar/freefall/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Licencia: MIT"></a>
  <img src="https://img.shields.io/badge/macOS-14%2B-black?logo=apple" alt="macOS 14 o posterior">
  <img src="https://img.shields.io/badge/Windows-preview-0078D4" alt="Vista previa de Windows">
  <img src="https://img.shields.io/badge/Linux-preview-555555" alt="Vista previa de Linux">
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.fr.md">Français</a> | <b>Español</b></p>

<p align="center"><b>La alternativa de código abierto n.º 1 a OpenAI Skydive. Habla y hace clic.</b></p>

<p align="center">
  <img src="assets/freefall-hook-talk-small.gif" alt="Freefall en acción: dices lo que quieres y el compañero Freefall vuela al lugar correcto de la pantalla y lo hace." width="420">
</p>

Freefall es un agente de voz y pantalla para Mac, Windows y Linux (Windows y Linux en vista previa) que funciona con cualquier modelo: OpenAI, Anthropic, Google Gemini, OpenRouter o un modelo que se ejecute en tu propia máquina. Transmite tu pantalla y tu voz de forma continua, empieza a actuar mientras sigues hablando y delega las decisiones rápidas a un modelo de decisión ágil para que el modelo grande solo tenga que planificar.

## Instalación

> **Seguridad:** las únicas descargas oficiales son los archivos de versión en [https://github.com/walidboulanouar/freefall/releases](https://github.com/walidboulanouar/freefall/releases) y el instalador de una sola línea en [https://walidboulanouar.github.io/freefall](https://walidboulanouar.github.io/freefall/) (el comando `install.sh` de abajo) o [freefall.run](https://freefall.run). Verifica cada descarga contra el archivo `SHA256SUMS` de la versión antes de instalarla. Las copias de este README en otros sitios pueden apuntar a otros archivos: informa sobre cualquier repositorio o sitio imitador en [una issue](https://github.com/walidboulanouar/freefall/issues).

La versión 0.3.0 (17 dic 2026) está disponible para Mac, Windows y Linux. Mac: macOS 14 o posterior en Apple silicon; los Mac Intel no son compatibles ([ver más abajo](#intel-mac)). Windows y Linux están en vista previa: un instalador MSI de Windows (aún sin firmar) y un AppImage de Linux están en la [página de versiones](https://github.com/walidboulanouar/freefall/releases/latest).

<p>
  <a href="https://github.com/walidboulanouar/freefall/releases/latest/download/Freefall-macOS.dmg"><img src="https://img.shields.io/badge/Download-Freefall%20for%20macOS-black?style=for-the-badge&logo=apple" alt="Descargar Freefall para macOS (DMG)"></a>
</p>

<p align="center">
  <sub>Agradecimiento especial a</sub><br>
  <a href="https://looot.ai/?utm_source=freefall&utm_medium=readme&utm_campaign=sponsor&utm_content=readme-top">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/sponsors/looot-banner-dark.png">
      <source media="(prefers-color-scheme: light)" srcset="assets/sponsors/looot-banner-light.png">
      <img src="assets/sponsors/looot-banner-light.png" width="640" alt="looot: Dale una cartera a tu agente. Más de 4.500 API donde usarla. Empieza con 2 $ gratis.">
    </picture>
  </a><br>
  <a href="https://github.com/loootai/looot">Dale una estrella a looot en GitHub</a>
</p>

Una línea en la Terminal (verifica el SHA-256 antes de instalar nada, sin sudo):

```bash
curl -fsSL https://walidboulanouar.github.io/freefall/install.sh | sh
```

Homebrew aún no está publicado. Usa el instalador de una sola línea o el DMG anterior.

Desde el código fuente (requiere Command Line Tools, `xcode-select --install`, sin Xcode, y Python 3.11+ o [uv](https://docs.astral.sh/uv/)):

```bash
git clone https://github.com/walidboulanouar/freefall && cd freefall
make app                      # Python brain in .venv + Freefall.app, one command
open app/build/Freefall.app
```

**Primera apertura del DMG.** Freefall aún no está firmado con un Apple Developer ID, por lo que macOS bloquea la primera apertura:

1. Arrastra Freefall a Aplicaciones y ábrelo una vez. macOS dirá que no puede verificarlo.
2. Abre Ajustes del Sistema > Privacidad y seguridad y haz clic en **Abrir de todos modos** (en macOS 14 puedes hacer clic derecho en la aplicación y elegir **Abrir**).

Basta con hacerlo una vez. El instalador de una sola línea omite este paso: primero comprueba la descarga contra el `SHA256SUMS` de la versión y solo entonces elimina la marca de cuarentena de Freefall.app.

La aplicación inicia su propio cerebro (`brain`). Antes de elegir nada, **See it work first** en la primera página ejecuta «scroll down» en modo simulación (`dry run`): sin modelo, sin clave y sin permisos; no se captura nada y nada sale de tu Mac. Luego, el asistente inicial solicita tres permisos, te permite elegir un modelo y pegar su clave (guardada en tu Llavero de inicio de sesión Keychain), te explica claramente qué se enviará y a quién (ver [Qué sale de tu ordenador](#qué-sale-de-tu-ordenador)), y ejecuta una **simulación (`dry run`)**: Freefall planifica pasos en tu pantalla real y muestra dónde actuaría, sin hacer clic en nada. ¿Aún no tienes clave? Elige **Demo**, un modelo guiado que no requiere clave ni red.

### Instalar con un agente de IA

Puedes pedirle a un agente de programación de IA que instale Freefall. El agente puede descargarlo y compilarlo; solo tú puedes conceder los permisos de macOS, y deben otorgarse a **Freefall**, no a la terminal ni al editor del agente. Un permiso concedido a Terminal, iTerm, Ghostty, Cursor o VS Code no sirve para Freefall.app.

Pasos para el agente:

```bash
curl -fsSL https://walidboulanouar.github.io/freefall/install.sh | sh      # checks the SHA-256, installs Freefall.app, opens it
# or, from source:
git clone https://github.com/walidboulanouar/freefall && cd freefall && make app && open app/build/Freefall.app
```

Pasos para ti, en la ventana de Freefall que se abre:

1. Elige un modelo y pega su clave, o elige **Demo** (sin clave) o **Local** (Ollama en este Mac).
2. Lee qué se envía y a quién, y acepta.
3. Activa **Freefall** en Ajustes del Sistema > Privacidad y seguridad > Grabación de pantalla y audio del sistema, luego Accesibilidad (en macOS 27.3 y posteriores esta página se llama System & App Protection Override) y luego Micrófono. Tras Grabación de pantalla, elige **Salir y volver a abrir**.
4. Mantén pulsado el atajo para hablar (⌃Space por defecto) y habla, o haz clic en el icono de la barra de menús y escribe.

Después, el agente comprueba qué le falta a la propia Freefall.app:

```bash
cat ~/Library/Application\ Support/Freefall/readiness.json   # an empty problems list when ready
make doctor                                                  # source checkout only
```

La aplicación escribe `readiness.json` al abrirse y en cada solicitud (permisos, si la clave del modelo está guardada, el atajo para hablar; nunca una clave ni tu texto). En `make doctor`, la sección **Freefall.app's own permissions** es la que importa; los permisos de arriba pertenecen a la terminal y solo cuentan para `freefall run` ejecutado allí. Si una solicitud no hace nada, la tarjeta de respuesta indica el permiso que falta y dónde activarlo.

**Vista previa de Linux x86_64.** El instalador de una sola línea coloca el AppImage en `~/.local/bin/freefall`. Ejecutarlo sin argumentos comprueba la conexión y sale. Para un AppImage descargado, ejecuta `chmod +x Freefall-linux-x86_64.AppImage` y sustituye `freefall` más abajo por `./Freefall-linux-x86_64.AppImage`.

Para probar la demo sin conexión con una pantalla simulada, usa dos terminales. Empieza sin ningún otro cerebro Freefall en ejecución.

1. Ejecuta `freefall brain --provider fake:demo --decider local` en la primera terminal. Espera a ver `brain listening` y comprueba que indique `provider=fake:demo`.
2. Ejecuta `freefall client --fake --mode dry-run --text hi` en la segunda. Busca `ok=true` y un mensaje de simulación (`dry-run`). El indicador `--fake` simula el escritorio. El primer comando selecciona el modelo sin conexión.
3. Pulsa Ctrl+C en la primera terminal para detener el cerebro.

**CLI de Python.** Con la CLI de Python instalada, ejecuta `freefall run --provider fake:demo --decider local --text hi`. Si el clic habitual de la demo cae fuera de la captura de pantalla, utiliza el centro en su lugar.

Solo terminal, sin aplicación:

```bash
make demo                     # scripted dry run, no key needed
make doctor                   # what is missing, and how to fix it, in plain words
```

Para probar el acceso a los proveedores, ejecuta `freefall doctor --ping`. Esto envía una breve solicitud de texto a cada proveedor compatible con una clave y puede generar cargos. Usa tu modelo configurado para un proveedor de texto coincidente y los valores predeterminados para los demás. Para probar solo un modelo, usa `freefall doctor --ping --ping-spec gemini:YOUR_MODEL_ID`. Un ping que no devuelve texto en 20 tokens no es concluyente sobre el acceso al modelo y aparece como comprobación fallida.

## Cómo funciona

<p align="center">
  <img src="assets/freefall-feature-how-it-works.png" alt="Cómo funciona Freefall: el flujo de pantalla y la voz alimentan a un modelo planificador que escribe un comando por línea, un modelo de decisión rápido responde preguntas breves, cada línea pasa por una barrera de seguridad y va al ejecutor en tu Mac, y regresan fotogramas nuevos. Esc dos veces detiene todo; tocar el ratón o el teclado lo pausa.">
</p>

```mermaid
flowchart LR
    S[Flujo de pantalla<br/>filtrado por cambios, con marca de tiempo] --> P
    V[Voz<br/>transcripciones parciales] --> D
    D{Modelo de decisión<br/>¿para mí? ¿hecho? ¿riesgoso?} --> P
    P[Modelo planificador<br/>un comando por línea] -->|cada línea al escribirse| G
    D --> G
    G[Barrera de seguridad<br/>reglas, riesgo, confirmación] --> E[Ejecutor<br/>ratón y teclado]
    E --> M[Tu Mac]
    M -->|fotogramas nuevos| S
    U[Tú: Esc dos veces,<br/>ratón o teclado] -.->|detener o pausar| E
```

## Características

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-readme-hero-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-readme-hero-light.png">
    <img src="assets/freefall-readme-hero-light.png" alt="Habla y hace clic. Una petición de voz, «Find Jev in Directory», y el cursor de Freefall moviéndose al campo de búsqueda de una app de contactos en un Mac.">
  </picture>
</p>

- **Aplicación nativa de macOS.** Una aplicación en la barra de menús con pulsar para hablar (mantén el atajo para hablar, ⌃Space por defecto), un compañero en pantalla que muestra dónde va a actuar y cuatro modos de entrada: Dry-run, Background (actúa dentro de otra app mientras tu puntero no se mueve), Drive y Guide (explica, señala y dibuja, nunca actúa). Ver [La aplicación de macOS](#la-aplicación-de-macos).
- **Respuestas habladas, desactivadas por defecto.** Las respuestas se escriben en pantalla. Activa Speak replies (Settings > Voice) y cada respuesta se lee en voz alta conforme llega, en tu Mac sin clave y sin red. Una voz de OpenAI es opcional. El atajo para hablar (⌃Space por defecto) o Esc la detiene al instante.
- **Cualquier modelo.** Una sola cadena `vendor:model` elige el planificador: OpenAI, Anthropic, Gemini, OpenRouter, Ollama, LM Studio, vLLM o cualquier servidor compatible con OpenAI. O tu plan de ChatGPT, sin clave de API, mediante la CLI de Codex con la que ya iniciaste sesión. Sin SDK de proveedores; cada adaptador es un cliente HTTP ligero.
- **El mejor modelo por defecto.** En el primer arranque, Freefall elige el mejor modelo funcional del benchmark público ([BENCHMARKS.md](BENCHMARKS.md)), uno que haya superado todas las comprobaciones de seguridad, y conserva esa selección. Un modelo que elijas siempre tiene prioridad.
- **Iniciar sesión con ChatGPT (Mac).** Un clic ejecuta el inicio de sesión de Codex y cambia a tu plan de ChatGPT, con el aviso habitual antes.
- **Voz Live full-duplex (opcional).** `gemini-live-duplex-1` de Google escucha mientras habla: habla encima y su voz y las acciones en curso se detienen; di «stop» y el trabajo se detiene. Ver [Modo Live (vista previa)](#modo-live-vista-previa).
- **Consentimiento antes del primer fotograma en Windows y Linux.** El cliente nombra cada servicio alojado que recibe tu pantalla y no envía nada hasta que aceptes.
- **Pantalla continua.** Captura con ScreenCaptureKit que solo envía fotogramas modificados, reescalados y con marca de tiempo. Compatible con Retina y múltiples monitores. Oculta cualquier aplicación de la captura con `--exclude-app <bundle id>`.
- **Entrada de voz.** Micrófono en vivo o archivo WAV. Las transcripciones parciales se revisan mientras hablas, y el agente empieza en cuanto la petición está completa.
- **Voz que permanece en tu Mac.** `--stt whisper-local` (Settings > Voice > «Voice stays on this Mac») convierte voz en texto en un servidor Whisper local en `127.0.0.1`; otros hosts, redirecciones y proxies son rechazados. Ver [Voz que permanece en tu Mac](#voz-que-permanece-en-tu-mac).
- **Habla tu idioma.** `--stt-language es` (o `fr`, `de`, `pt-BR`, `ar`, `hi`, `zh`, `ja`, `ko`, `ru`...) se envía al reconocimiento de voz y le indica al planificador cómo leerte; los comandos siguen en inglés.
- **Comandos instantáneos, sin modelo.** «Scroll down», «next tab», «zoom in», «press cmd+t», «click», «type hello», «open Safari», y «again» o «a little more» tras un desplazamiento se ejecutan en aproximadamente un milisegundo sin llamadas al modelo ni clave, pasando por la misma barrera de seguridad y modo que todo lo demás. Todo lo demás va al modelo. Ver [Gramática de comandos](#gramática-de-comandos).
- **Los comandos se ejecutan conforme se transmiten.** El planificador escribe un comando por línea (`click`, `type`, `press`, `drag`, `scroll`, ...) y cada línea se ejecuta en cuanto se completa.
- **Modelo de decisión rápido.** Preguntas acotadas (¿esta voz es para mí?, ¿el paso terminó?, ¿esta acción es riesgosa?, ¿el plan está obsoleto?) van a un backend de decisión tipado: OpenAI Decisions, salida estructurada de cualquier proveedor, TypeSafe o una heurística sin conexión.
- **Modelos en tiempo real y computer-use.** OpenAI Realtime, Gemini Live y Gemini Computer Use son proveedores compatibles.
- **Modo Live (vista previa).** Una sesión continua de voz y pantalla: un modelo en tiempo real te escucha, observa la pantalla y actúa mediante herramientas mientras hablas. Ver [Modo Live (vista previa)](#modo-live-vista-previa).
- **Seis relojes.** Cada acción registra tiempos de observación, transporte, inferencia, despacho, respuesta de la aplicación y retroalimentación en un JSONL local. `freefall replay` muestra la tabla; `freefall bench` mide la latencia de captura y del proveedor.
- **Servidor MCP.** `freefall mcp` permite que otros agentes (Claude Code, Codex, Cursor) vean la pantalla, inicien tareas y envíen comandos a través de la misma barrera de seguridad. Ver [Usarlo desde otros agentes (MCP)](#usarlo-desde-otros-agentes-mcp).
- **Servidor brain.** `freefall serve` ejecuta el planificador, el modelo de decisión, la barrera de seguridad y la lista de tareas detrás de un WebSocket local. La aplicación de macOS le transmite fotogramas y audio.
- **Sin estorbar.** La aplicación actúa en modo Background por defecto y solo pregunta antes de enviar, borrar, pagar o introducir contraseñas. Esc dos veces detiene todo. La línea de comandos permanece en simulación (`dry-run`) salvo que pases `--live`. Ver [Seguridad](#seguridad).

## Línea de comandos

`make app` (o `make brain-only` para omitir la aplicación) instala el comando `freefall` en `.venv`. Para instalar manualmente en su lugar:

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install -e ".[dev]"            # add ,voice for the microphone: ".[dev,voice]"
```

Solo para la línea de comandos, concede Grabación de pantalla, Accesibilidad y Monitorización de entrada a la terminal desde la que la ejecutes (la app de Mac los necesita en la propia Freefall), luego verifica tu configuración. `doctor` muestra los permisos de la terminal y los de Freefall.app, qué claves API puede ver (solo nombres, nunca valores), el modelo seleccionado y si su clave está disponible (aquí y en la app), y qué modelos responden; después lista lo que falta en lenguaje claro, con la página exacta de Ajustes del Sistema que abrir:

```bash
freefall doctor
```

Simulación (`dry run`) en tu pantalla real. Imprime los comandos y los eventos del sistema operativo que provocarían, y no inyecta nada:

```bash
export OPENROUTER_API_KEY=...       # and OPENAI_API_KEY for the decision model
freefall run --dry-run --text "search for Jev in the browser" \
  --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

Cuando la simulación se vea bien, pasa a modo real. Freefall te pide confirmación primero. Pulsa **Esc dos veces** en menos de un segundo para detenerlo todo; tocar el ratón o el teclado pausa el agente.

```bash
freefall run --live --text "search for Jev in the browser" \
  --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

Habla en lugar de escribir:

```bash
freefall run --voice --provider gemini:gemini-3.1-flash-lite           # microphone
freefall run --voice-file hello.wav --provider gemini:gemini-3.1-flash-lite
freefall run --voice-file hola.wav --stt whisper-local --stt-language es   # voice stays on this Mac (below)
freefall replay runs/                                                  # timing table of the last run
```

### Voz que permanece en tu Mac

`--stt whisper-local` (en la app: Settings > Voice > «Voice stays on this Mac») convierte voz en texto en un servidor Whisper en este Mac. Freefall envía el audio solo a una dirección loopback literal (`127.0.0.1` o `::1`), nunca sigue redirecciones, ignora la configuración de proxy para esta llamada y no envía ninguna clave. El modo Live se rechaza mientras esté activo, porque Live transmite el micrófono a su modelo. El texto de tu petición sí se sigue enviando al modelo que elegiste. No se incluye ningún modelo; instala el servidor una vez (probado con whisper.cpp v1.9.5, commit `d1be6fde11ac6e0407606b4e42fe72d34add8037`):

```bash
git clone --depth 1 --branch v1.9.5 https://github.com/ggml-org/whisper.cpp
cmake -S whisper.cpp -B whisper.cpp/build -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_SERVER=ON -DWHISPER_SDL2=OFF -DWHISPER_CURL=OFF
cmake --build whisper.cpp/build -j 8 --target whisper-server
curl -L --fail -o whisper.cpp/models/ggml-base.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.bin
shasum -a 256 whisper.cpp/models/ggml-base.bin   # 60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe
whisper.cpp/build/bin/whisper-server --host 127.0.0.1 --port 8178 \
  --inference-path /v1/audio/transcriptions -l auto -m whisper.cpp/models/ggml-base.bin
freefall doctor --stt whisper-local --stt-language es   # does the local server answer?
```

Usa un modelo multilingüe (no `.en`) para otros idiomas, y `-l auto` (el predeterminado del servidor es inglés). Otro puerto: `FREEFALL_WHISPER_LOCAL_BASE_URL=http://127.0.0.1:PORT/v1`. `--stt-language` acepta un código ISO 639-1 (`es`, `fr`, `de`, `pt-BR`, `ar`, `hi`, `zh`, `ja`, `ko`, `ru`...).

Las notas por aplicación son instrucciones que el modelo sigue únicamente en una aplicación. Solo se envían con una petición cuando esa aplicación es el objetivo o está al frente, nunca para otras apps, y nunca desactivan las confirmaciones. Hasta 10 aplicaciones, 5 notas cada una; guardadas en `~/.freefall/app-notes.json`. En la app: Settings > Privacy > Notes for one app, que muestra las apps en ejecución con los nombres que les da tu Mac (por ejemplo, en un Mac en francés, Mail aparece como Courrier). Configura `app_notes = false` en la configuración para no enviarlas nunca:

```bash
freefall notes add Mail "Sign emails with 'Best, Sam'"
freefall notes                                                         # list them
freefall notes remove Mail                                             # or: freefall notes clear
```

## Modo Live (vista previa)

El modo Live mantiene conectado un modelo multimodal en tiempo real: te escucha continuamente, ve la pantalla a medida que cambia (aproximadamente un fotograma por segundo mientras hablas, menos en reposo) y actúa mediante llamadas a herramientas mientras sigues hablando. Es independiente del indicador `--live`, que solo desactiva `dry-run`.

- **Herramientas.** `act` ejecuta líneas de comando, `find` resuelve un objetivo descrito primero desde el árbol de accesibilidad de la aplicación objetivo y recurre a un modelo de localización (`grounding`) como respaldo, `check` pregunta al modelo de decisión si algo terminó, `say` muestra texto en el globo de diálogo y `task` deriva trabajos más largos de varios pasos al planificador normal.
- **La misma seguridad.** Cada acción pasa por la misma barrera que el resto de Freefall: confirmación para envíos, eliminaciones, pagos y credenciales, los modos Dry-run, Background y Drive, y Esc dos veces. Las coordenadas sin procesar solo se aceptan cerca de algo que haya devuelto `find`.
- **Privacidad.** Live transmite tu voz y toda la pantalla al modelo Live mientras está activo. En el modo Private solo se captura y lee la aplicación que elijas: las consultas de accesibilidad leen únicamente esa app y todo lo que queda fuera de sus ventanas se enmascara en los fotogramas. Los valores de campos de contraseña nunca se leen en ninguno de los dos modos.
- **Proveedores.** `live_provider` en `freefall.toml`: `gemini-live:<model>` (predeterminado) o `openai-realtime:<model>`. `qwen:<model>` (Qwen Omni realtime) es experimental y no está probado: la CLI puede usarlo, pero la app nunca lo ofrece. `fake:fixture` funciona sin conexión para pruebas.

Actívalo con **Live** en la ventana desplegable (`popover`) de la aplicación, o sin interfaz con `app/build/freefall-client connect --target-app FixtureApp --mode background --live`. El cliente sin interfaz no envía audio de micrófono: Live ve la pantalla pero no te escucha, por lo que sirve para pruebas y benchmarks, y su superposición opcional nunca muestra Listening. Para hablar con Live, usa la aplicación. `freefall bench live` compara el modo Live con el bucle del planificador en `FixtureApp`. Informa las ejecuciones, la tasa de éxito y las latencias mediana y p95. Para la primera acción también divide el tiempo en: de la captura a la respuesta del modelo, de la respuesta del modelo a la entrada enviada, y de la entrada enviada al resultado recibido. Añade `--clients headless,overlay` para ejecutar las mismas peticiones con la superposición del compañero que muestra la app. Cada ejecución, fallos incluidos, se guarda en `results.json`.

El modo Live es una vista previa. Los resultados con modelos reales aún se están midiendo, y el backend OpenAI Realtime todavía no se ha ejecutado contra la API en vivo.

## La aplicación de macOS

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/freefall-app-popover-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/freefall-app-popover-light.png">
    <img src="assets/freefall-app-popover-light.png" alt="La ventana de la barra de menús de Freefall: un campo para pedirle algo a Freefall con la pista Control-Espacio, el selector de modo Dry-run, Background y Drive, y una tarea en curso, Search for Jev, con sus pasos terminados, un paso Press Search esperando 3 segundos y un botón Stop." width="360">
  </picture>
  <img src="assets/freefall-app-onboarding-light.png" alt="Asistente inicial de Freefall, paso 4 de 6: Elegir un modelo, con un menú de proveedor, el nombre del modelo, un campo para pegar la clave en el Llavero y un enlace para usar el modelo Demo en su lugar." width="440">
</p>

Freefall para Mac es una aplicación de barra de menús en `app/` (Swift, macOS 14 o posterior). Captura la pantalla, la transmite junto con tu voz al cerebro de Freefall y ejecuta los comandos del cerebro. Compílala con Command Line Tools; no hace falta Xcode.

```bash
make app                             # .venv brain + app/build/Freefall.app, ad-hoc signed
make app-debug                       # same with a faster debug build
```

Cada compilación ad-hoc tiene una firma nueva, y macOS vincula Grabación de pantalla, Accesibilidad, Monitorización de entrada y Micrófono a ella, así que tras recompilar esos permisos dejan de funcionar silenciosamente (Ajustes del Sistema los sigue mostrando activados, pero para la compilación anterior). Si recompilas con frecuencia, usa `make app-stable`: crea una identidad de firma autofirmada en su propio llavero la primera vez (`app/scripts/local-identity.sh`) y firma cada compilación posterior con ella, para que los permisos que concedas una vez se mantengan. La identidad permanece en tu Mac y no es un Developer ID. Cambiar una instalación ad-hoc existente a `make app-stable` requiere conceder los permisos una última vez.

Cuando nada responde en la URL del cerebro (`ws://127.0.0.1:8765/v1/session` por defecto), la aplicación inicia el cerebro desde el `.venv` de esta carpeta (o con `uv run`) usando el modelo que elegiste, y lo detiene al salir. La clave que pegas en el asistente o en Ajustes se guarda en tu Llavero de inicio de sesión (Keychain) y se entrega únicamente a ese proceso del cerebro, como parte de su entorno: nunca por la red, ni en archivos ni registros. Guardar una clave o elegir otro modelo reinicia ese cerebro, de modo que una clave pegada funciona de inmediato. Si falta algo, la ventana desplegable indica qué ejecutar. El registro del cerebro es `~/Library/Logs/Freefall/brain.log`.

Para ejecutar el cerebro tú mismo (otro puerto, equipo remoto, tus propias claves del entorno), inícialo primero y la app lo usará tal cual, o desactiva «Start the brain automatically» en Ajustes. Las claves guardadas en la app no se envían a un cerebro iniciado por ti; expórtalas antes de `freefall serve`:

```bash
freefall serve --provider openrouter:anthropic/claude-haiku-5.5 --decider openai:gpt-6-luna
```

**Hablar: mantén pulsado ⌃Space** (Control y Espacio) desde cualquier aplicación y suéltalo cuando termines. El valor predeterminado es ⌃⇧Space (Control+Mayús+Espacio) en un Mac con más de una distribución de teclado, porque macOS cambia la fuente de entrada con ⌃Space allí. O escribe en la ventana desplegable. El atajo se muestra en la última pantalla del asistente inicial, bajo el campo de consulta de la ventana desplegable y en Settings > Shortcuts. Antes de tener clave de modelo, prueba un comando instantáneo como «scroll down» desde la simulación del asistente inicial.

Si los clips cortos de pulsar para hablar se transcriben en el idioma equivocado, añade un código de idioma ISO 639-1 (como `fr` para francés o `zh` para chino) en el nivel superior de `~/.config/freefall/config.toml`:

```toml
stt_language = "fr"
```

Reinicia el cerebro para que el cambio surta efecto (sal y vuelve a abrir la aplicación si inicia el cerebro por ti). Para un cerebro que inicies tú mismo, también puedes definir `FREEFALL_STT_LANGUAGE=fr`. El código se envía al reconocimiento de voz (OpenAI, Groq, un servidor compatible, whisper-local o Gemini) y le dice al planificador cómo leerte; el modo Live detecta el idioma por sí mismo. Déjalo sin definir o vacío para mantener la detección automática de idioma.

El modelo integrado Canary usa este ajuste para inglés (`en`), francés (`fr`), alemán (`de`) y español (`es`). Con `auto` u otro idioma, Canary mantiene su preferencia de idioma habitual. Los modelos integrados Parakeet y Whisper siguen detectando el idioma por sí solos.

**Permisos.** El asistente inicial te guía por cada uno y abre la página correcta de Ajustes del Sistema.

| Permiso | Por qué |
|---|---|
| Screen Recording | fotogramas para el modelo |
| Accessibility | pulsar botones, enfocar campos e insertar texto; enviar entradas; detectar cuándo tocas el ratón o el teclado |
| Microphone | pulsar para hablar, abierto solo mientras se mantiene el atajo para hablar (⌃Space por defecto) |
| Input Monitoring | solo si macOS rechaza el interceptor de entrada de solo lectura sin él |

Si la captura de pantalla no puede iniciarse, la superposición indica por qué. Revisa Screen Recording para Freefall en Ajustes del Sistema > Privacidad y seguridad; tras concederlo, sal y vuelve a abrir Freefall, ya que macOS aplica el permiso solo en un nuevo inicio. En modo Private, selecciona una aplicación y mantén su ventana visible en el escritorio actual, luego vuelve a conectarte. El modo Private nunca cambia a compartir toda la pantalla.

**Cuatro modos.** Elige uno en la ventana desplegable.

<p align="center">
  <img src="assets/freefall-feature-modes.png" alt="Tres modos. Dry-run muestra lo que haría y no hace clic en nada. Background actúa dentro de la app objetivo sin mover tu puntero. Drive usa tu ratón y teclado reales, y te mueves para tomar el control. Esc dos veces detiene todo.">
</p>

| Modo | Qué hace | Tu puntero | Cuando tocas el ratón o el teclado |
|---|---|---|---|
| Dry-run | Planifica la entrada y muestra el compañero en el objetivo. No envía nada. | intacto | el comando actual se detiene |
| Background (por defecto en la app) | Actúa en la aplicación objetivo mediante Accesibilidad (pulsar, enfocar, insertar texto), si no envía la entrada solo a esa aplicación. Otra app puede permanecer al frente. | nunca se mueve | nada: sigue trabajando en otras apps |
| Drive | Usa el ratón y el teclado reales, como una persona. Requiere «Allow Drive mode» en Ajustes. | se mueve | tomas el control: el comando se detiene y las teclas/botones pulsados se liberan |
| Guide | Responde «¿cómo hago...?» en voz alta, luego lleva al compañero al lugar correcto con una etiqueta y puede rodear, resaltar o dibujar una flecha. Nunca hace clic ni escribe: la app rechaza cualquier comando de acción en este modo. | nunca se mueve | nada: la idea es que sigas las indicaciones |

En los modos Drive y Dry-run, mover el ratón o escribir puede interrumpir una petición mientras el modelo todavía está planificando. Usa el aviso de confirmación normalmente cuando Freefall pida aprobación.

En todos los modos, **Esc dos veces** en menos de un segundo detiene todo. Las acciones que requieren tu confirmación muestran una píldora de cuenta atrás con Cancel y Now:

<p align="center">
  <img src="assets/freefall-app-confirm-light.png" alt="Una píldora de confirmación sobre una ventana de Directory: Press Search in 30 seconds, con los botones Cancel y Now, mientras el compañero Freefall en pausa espera en el botón Search." width="600">
</p>

El compañero muestra lo que hace Freefall de un vistazo:

<p align="center">
  <img src="assets/freefall-app-states-dark.png" alt="El compañero Freefall en siete estados: Idle sigue tu cursor, Listening muestra anillos que siguen tu voz, Thinking brilla, Working vuela y deja estela, Paused es ámbar e inmóvil, Error tiembla una vez con un mensaje claro, Done ha aterrizado y verificado.">
</p>

En el modo Background, Freefall comprueba que Cmd+A haya seleccionado todo el campo de texto antes de reemplazar su contenido.

El modo Background está probado de extremo a extremo contra `FixtureApp`, una pequeña app de prueba incluida en el paquete: Freefall escribió en su campo de búsqueda y pulsó Search, la etiqueta de resultado devolvió «Results for Jev» mediante Accesibilidad y la aplicación en primer plano siguió siendo la misma.

Para scripts y CI existe un cliente sin interfaz con la misma pila tecnológica y sin UI:

```bash
app/build/freefall-client doctor           # permissions, displays, keyboard layout
app/build/freefall-client connect --brain ws://127.0.0.1:8765 --mode background --target-app FixtureApp
```

Las pruebas de Swift se ejecutan sin conexión (sin captura, sin micrófono, sin entrada enviada; una prueba inicia el cerebro desde `.venv` en un puerto local libre cuando existe):

```bash
cd app && ./scripts/test.sh                # use this rather than plain `swift test` with only the Command Line Tools
```

## Usarlo desde otros agentes (MCP)

`freefall mcp` sirve MCP sobre stdio. Para HTTP, establece `FREEFALL_MCP_TOKEN` con un secreto aleatorio generado con `openssl rand -hex 32`, inicia `freefall mcp --http 127.0.0.1:8766` y envía `Authorization: Bearer <token>` en cada solicitud a `http://127.0.0.1:8766/mcp`. Pon tus claves de proveedor en el entorno donde inicia el servidor. Si un cliente no encuentra `freefall`, usa la ruta completa obtenida con `command -v freefall`.

Claude Code:

```bash
claude mcp add freefall -- freefall mcp
```

Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.freefall]
command = "freefall"
args = ["mcp"]
```

Cursor (`.cursor/mcp.json`):

```json
{ "mcpServers": { "freefall": { "command": "freefall", "args": ["mcp"] } } }
```

Herramientas:

| Herramienta | Qué hace |
|---|---|
| `freefall_observe` | Último fotograma de pantalla con etiqueta, modo y tareas |
| `freefall_run_task` | Inicia una tarea (`text`, `mode`, `provider` y `decider` opcionales); devuelve un ID de tarea |
| `freefall_task_status`, `freefall_tasks` | Sigue una tarea o lístalas |
| `freefall_act` | Envía líneas de comando, validadas y pasadas por la barrera de seguridad |
| `freefall_decide` | Hace preguntas tipadas al modelo de decisión sobre el fotograma actual |
| `freefall_point` | Entrega un paso de ratón (`Click the "Apply" button`) a la vía de puntero opcional |
| `freefall_stop` | Detiene el planificador y cancela los comandos pendientes |
| `freefall_set_mode` | Cambia entre `dry-run`, `background`, `drive` y `guide` en reposo |

Ejecuta `freefall serve` con la aplicación conectada y el servidor MCP controla la aplicación mediante el mismo cerebro. Sin ninguna aplicación conectada, captura la pantalla por sí mismo y funciona solo en `dry-run`.

## Usar cualquier modelo

| Cadena de proveedor | Usa |
|---|---|
| `openai:<model>` | API OpenAI Responses, en streaming |
| `openai-realtime:<model>` | OpenAI Realtime por WebSocket |
| `anthropic:<model>` | API Anthropic Messages, en streaming |
| `gemini:<model>` | Google Gemini, en streaming |
| `gemini-live:<model>` | API Gemini Live (audio y fotogramas de entrada) |
| `gemini-computer-use:<model>` | Gemini Computer Use, acciones convertidas en comandos |
| `openrouter:<model id>` | cualquier modelo en OpenRouter, ej. `openrouter:anthropic/claude-haiku-5.5` |
| `deepseek:<model>` | DeepSeek Chat Completions, en streaming con pensamiento desactivado (`thinking off`), ej. `deepseek:deepseek-flash` (`deepseek-v4-pro` no puede leer imágenes) |
| `ollama:<model>`, `lmstudio:<model>`, `vllm:<model>`, `openai-compatible:<model>` | servidores locales o autoalojados |
| `chatgpt:` o `chatgpt:<model>` | tu plan de ChatGPT, sin clave de API: ejecuta la CLI de Codex que instalaste y con la que iniciaste sesión (`codex login`), bloqueada (sin shell, apps, búsqueda web ni servidores MCP, solo lectura, efímera) a una sola herramienta que devuelve líneas de comando. En la app: Settings > Models > Use my ChatGPT plan |

Modelos de decisión (`--decider`): `openai:gpt-6-luna` (API OpenAI Decisions), `structured:<provider string>` (respuestas JSON de cualquier proveedor anterior), `jev` (TypeSafe), `jev:openrouter:typesafe/jev-1.14` (Jev a través de la API Decisions de OpenRouter, la misma clave de OpenRouter que el planificador), `nemotron` (NVIDIA Nemotron 3.5 Decision 8B en tu propio servidor vLLM o SGLang, sin clave, solo texto: no se envían fotogramas, la barrera de seguridad mantiene su comprobación sin conexión como base, una respuesta vacía o malformada pregunta en lugar de ejecutar, y la herramienta `check` del modo Live y `decide` de MCP no funcionan; `FREEFALL_NEMOTRON_BASE_URL`, por defecto `http://127.0.0.1:8000/v1`), `local` (heurísticas sin conexión, usado cuando no hay clave).

Con `run --voice`, Freefall sigue escuchando si falla el reconocimiento de voz o si el modelo de decisión no puede saber si te dirigías a él. Mientras espera la primera petición, informa de cada tipo de fallo una vez y te remite a `--stt` o `--decider`.

Con `run --voice-file`, el modelo de decisión comprueba si te dirigías a Freefall. Si el modelo no responde, Freefall omite esa locución y sigue escuchando. Cuando el archivo termina sin una petición aceptada, el comando sale con código 3 si falló la transcripción o una decisión, o código 1 si solo hubo silencio o voz de fondo.

Reconocimiento de voz (`--stt`) para pulsar para hablar: `openai:gpt-4o-mini-transcribe` por defecto, `deepseek:asr`, `gemini:<model>`, o en este ordenador, sin clave (tabla abajo). `freefall serve` y la app usan `deepseek:asr` por sí mismos cuando DeepSeek es el modelo y no hay clave de OpenAI configurada.

| Modelo | Descarga | Notas |
|---|---|---|
| `parakeet:v3` | 670 MB | recomendado, 25 idiomas europeos |
| `canary:180m-flash` | 580 MB | inglés, francés, alemán o español, seleccionado con `stt_language` o tu preferencia del sistema |
| `whisper:small` | 250 MB | 99 idiomas, más débil en palabras sueltas |
| `whisper:turbo` | 1.1 GB | 99 idiomas, lento en Mac Intel |

En la app, descarga y elige uno en Settings > Voice. Desde la línea de comandos: `freefall speech-model install parakeet:v3`, y luego `freefall serve --stt parakeet:v3`. El motor de voz (ONNX Runtime, unos 121 MB) viene con Freefall.dmg; una instalación desde código fuente lo añade cuando su Python es 3.12 o 3.13 (`make app`, o `pip install -e '.[local-stt]'`). No se instalan paquetes de Python más adelante: Settings > Voice solo descarga el modelo. Mientras se usa un modelo de esta tabla, tu voz permanece en este Mac y el modo Live queda desactivado. Los archivos provienen de Hugging Face, fijados a una revisión y verificados con SHA-256; si Handy ya descargó una copia, se reutiliza. Después, la transcripción es sin conexión. Parakeet y Canary son de NVIDIA (CC BY 4.0) y Whisper de OpenAI; los archivos ONNX son de istupakov y onnx-community.

Para eliminar un modelo descargado, ejecuta `freefall speech-model remove <model>`, por ejemplo `freefall speech-model remove parakeet:v3`. Si Windows indica que un archivo está en uso, cierra el programa que usa el modelo y vuelve a intentarlo. El comando imprime `missing` cuando la carpeta del modelo desaparece.

Las claves se leen de variables de entorno (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`, ...) en el momento de la llamada y nunca se escriben en disco. Usa otro nombre de variable con `--key-env anthropic=MY_CLAUDE_KEY`. Ver `.env.example`.

Vía de puntero (opcional): con `FREEFALL_POINTER=dexter` y `FREEFALL_DEXTER_URL=ws://host:port/ws` apuntando a un servidor Dexter-1 activo, el planificador puede escribir `point "Click the \"Apply\" button"` y un pequeño modelo de puntero encuentra el objetivo. Los clics, desplazamientos y arrastres que devuelve pasan por la misma barrera de seguridad y modos. Solo ve fotogramas de la única app que apunta el cliente. En un M1 Pro (MLX) un paso tarda unos 0,95 s; una GPU clase 4090 está pensada para unos 0,13 s. `freefall doctor` comprueba la conexión. El texto de la instrucción y los fotogramas de la app se envían a ese servidor: para uno remoto usa `wss://` o un túnel SSH y define `DEXTER_SERVER_KEY` (servidor) y `FREEFALL_DEXTER_KEY` (Freefall); `ws://` a otro host se rechaza salvo que `FREEFALL_DEXTER_ALLOW_CLEARTEXT=1`.

## Por qué se siente rápido

- **Pantalla continua, no turnos de capturas.** Los fotogramas llegan conforme cambia la pantalla, así que el planificador siempre ve una imagen reciente sin esperar a capturarla.
- **Comandos despachados línea por línea.** El primer clic se ejecuta mientras el modelo sigue escribiendo la segunda línea.
- **Juicios rápidos en un modelo de decisión.** Las preguntas de sí/no y de elección única van a un modelo diseñado para ellas en lugar del planificador. En una captura de pantalla, cinco juicios tipados tardaron 736 ms en la API OpenAI Decisions frente a 2.619 ms hasta el primer texto en la API Responses (una sola ejecución, no un benchmark).
- **Comprobaciones de riesgo superpuestas al streaming.** Cada comando se evalúa en cuanto llega su línea, para que la seguridad no espere a toda la respuesta.

### Latencia

Desde que se sueltan las teclas para hablar hasta la primera acción confirmada, 20 ejecuciones cada una en un Apple M1 Pro, sin conexión, con una aplicación simulada que confirma en 20 ms:

| Petición | Freefall solo (el modelo responde al instante) | Con tiempos medidos del modelo |
|---|---:|---:|
| Comando instantáneo («scroll down»), sin modelo | 23 ms p50, 27 ms p95 | 24 ms p50, 33 ms p95 |
| Escribir en un campo (comando de elemento) | 46 ms p50, 56 ms p95 | 1.232 ms p50, 1.408 ms p95 |
| Hacer clic en un píxel (espera la decisión de seguridad) | 45 ms p50, 49 ms p95 | 1.678 ms p50, 1.816 ms p95 |

El modelo añade su tiempo hasta el primer token: 1,2 s de mediana para Gemini 3.1 Flash Lite a través de OpenRouter en nuestras ejecuciones en vivo. Un clic de píxel también espera una decisión de seguridad, unos 0,4 s de mediana en la API OpenAI Decisions; escribir una línea normal en un campo de texto corriente se comprueba localmente, en microsegundos. El reconocimiento de voz no está incluido: añade el tiempo del modelo de voz que elijas. El modo Live (Gemini Live por defecto) escucha, ve y responde en una sola sesión y no entra en estas cifras. Ejecuciones sin procesar y tablas completas: [BENCHMARKS.md](BENCHMARKS.md), «Push to talk».

Medido desde el final del habla hasta el aviso visual, la primera acción y la primera respuesta: [BENCHMARKS.md](BENCHMARKS.md). El benchmark se ejecuta sin conexión, sin modelo ni red (`make bench-speed`), y la página se genera a partir de las ejecuciones en bruto guardadas.

## Freefall comparado

<p align="center">
  <img src="assets/freefall-feature-compare.png" alt="Freefall comparado con los dos productos de la tabla siguiente en código abierto, modelos, plataformas y precio. Freefall: MIT, cualquier modelo, macOS, gratis aparte del uso de tu modelo.">
</p>

| | Freefall | OpenAI Skydive | HeyClicky |
|---|---|---|---|
| Código abierto | Sí, MIT | No | No (existe una antigua copia MIT) |
| Modelos | Cualquiera: OpenAI, Anthropic, Gemini, OpenRouter, local | Solo OpenAI | Elegidos por el proveedor |
| Plataformas | macOS, Windows y Linux (Windows y Linux en vista previa) | macOS | macOS y Windows |
| Precio | Gratis, pagas solo tu uso de modelos | ChatGPT Pro, desde 100 $ al mes | Nivel gratuito, planes de 20 $ y 100 $ |

Detalles de otros productos a fecha de diciembre de 2026.

## Gramática de comandos

```
move X Y            click X Y [left|right|middle] [xN]     double X Y
drag X1 Y1 X2 Y2    scroll X Y DX DY                        type "text"
press KEY[+KEY]     hold KEY | release KEY                  wait MS
hold mouse [left|right|middle] | release mouse
inspect X Y W H     say "short spoken reply"                done "summary"
task add "..." | task activate ID | task done ID | note "..."
point "Click the \"Apply\" button"   (pointer lane, when configured)
press #N            type #N "text"      focus #N             (accessibility element N)
open "Safari"       open "Downloads"                        (open an app or a folder)
open "https://example.com"   open "mailto:hello@example.com"  (Mac app, web page or mail draft)
point X Y ["label"] | point #N ["label"]                     (Guide mode: show, never act)
circle X Y R        arrow X1 Y1 X2 Y2   highlight X Y W H    clear   (ink on the overlay)
```

**Comandos instantáneos.** Estas peticiones se saltan el modelo: el cerebro las reconoce primero y envía las líneas anteriores por la misma barrera de seguridad y modo.

| Di o escribe | Ejecuta |
|---|---|
| scroll up / down [N], scroll down a bit | `scroll` en el puntero (pulsar para hablar) o en el centro de la pantalla |
| next tab, previous tab | `press control+tab`, `press control+shift+tab` |
| zoom in, zoom out | `press cmd+=`, `press cmd+-` |
| press cmd+t, press return | `press ...` |
| click, double click, right click | en el puntero cuando sueltas el atajo para hablar (⌃Space por defecto) |
| type hello, type "see you at 5, ok" | `type "..."` (pon entre comillas el texto que parezca una tarea) |
| open Safari, open the Downloads folder | `open "..."`: Background abre sin quitar el foco, Drive la trae al frente, Dry-run solo comprueba el nombre |
| open example.com, open github.com/trending | La app de Mac añade `https://` a un dominio sin esquema con un TLD real y lo abre en el navegador predeterminado. Un punto final hablado se descarta («Open Amazon.com.»); un nombre de app como «Open Notes.» sigue abriendo la app. El modo Private requiere el navegador compartido. |
| open mailto:hello@example.com?subject=Hello%20there | Inicia un borrador en la app de correo predeterminada. Solo se admiten `subject` y `body`. El modo Private rechaza borradores de correo. |
| again, a little more | repite el último desplazamiento (o la mitad) en los siguientes 15 segundos |

En macOS, `open` puede usar el nombre para mostrar localizado de una app incluso cuando el Mac usa otro idioma. Tras probar nombres de archivo y apps en ejecución, Freefall comprueba nombres e identificadores de paquete (`bundle identifiers`) en las carpetas Applications habituales. Un nombre traducido nunca gana frente al nombre de archivo, identificador de paquete o nombre Info.plist de otra app. Si varias apps instaladas coinciden al mismo nivel, no se abre nada: usa el nombre de archivo exacto o el identificador de paquete. En modo Private, `open` sigue abriendo solo la app compartida, sea cual sea el nombre que uses.

Las coordenadas son píxeles de captura de pantalla; el ejecutor los convierte a puntos de pantalla. Cuando la app se limita a una sola aplicación objetivo, cada turno lista también los elementos de accesibilidad de esa app como `#N`, y el modelo puede actuar sobre un elemento por su número en lugar de adivinar píxeles. La app vuelve a comprobar el elemento justo antes de actuar y se niega si ha cambiado.

Para modelos que usan una cuadrícula 0–1000, Guide escala cada punto de un trazo de lápiz o marcador a la captura de pantalla. Recorta los límites de cajas, resaltados, elipses y trazos de borrador al fotograma. Si ambos extremos de una línea o flecha caen en el mismo píxel, Guide la rechaza.

## Qué sale de tu ordenador

Mientras Freefall se ejecuta, transmite tu pantalla al modelo que eliges, igual que otros agentes de pantalla. La primera vez, una pantalla lo indica antes de enviar ningún fotograma: «Freefall sends your screen, your voice and the text of the app you are using to <provider>, while it is running.» Lo aceptas una vez. Mientras está conectado, la barra de menús muestra qué va a dónde: «Screen → OpenAI» mientras trabaja para ti, «Shared with OpenAI when you ask» cuando está inactivo y «OpenRouter (Google model)» cuando un enrutador reenvía tu petición.

Las vistas previas de Windows y Linux hacen lo mismo en la terminal. Una ejecución con `--text` imprime los servicios alojados que informa el cerebro y espera a que pulses Intro antes del primer fotograma; `--yes` acepta desde la línea de comandos. La respuesta se guarda en `~/.freefall/client-consent.json`, y una ejecución que nombre un servicio que no hayas aceptado volverá a preguntar. Una ejecución sin `--text` solo comprueba la conexión y no envía ningún fotograma. `--fake` envía una imagen de prueba, nunca tu pantalla, y no pregunta.

| Qué | Pantalla completa (predeterminado) | Modo Private (una aplicación) |
|---|---|---|
| Fotogramas de pantalla | Todas las ventanas de la pantalla que usas | Solo las ventanas de esa aplicación, el resto en negro |
| Voz | Mientras mantienes pulsado el atajo para hablar (⌃Space por defecto), o siempre mientras Live está activo | Igual |
| Texto de accesibilidad | La app en la que se actúa; nunca campos de contraseña | Solo esa app; nunca campos de contraseña |

| Quién lo recibe | Qué | Con qué frecuencia |
|---|---|---|
| Tu modelo (OpenRouter, OpenAI, Anthropic, Google, DeepSeek) | Fotograma más reciente, tarea, texto de accesibilidad, tus notas para la app en uso | Una vez por turno de planificación |
| Modelo Live (Google por defecto, u OpenAI) | Voz y pantalla | Mientras Live está activo: alrededor de 1 fotograma por segundo mientras hablas |
| DeepSeek, si es tu modelo, no hay clave de OpenAI guardada y no hay modelo de voz en este Mac seleccionado | Audio de pulsar para hablar | Por cada pulsación |
| OpenAI, si su clave está guardada | Audio de pulsar para hablar, salvo que haya un modelo de voz en este Mac seleccionado; la acción y el fotograma para la comprobación de seguridad | Por cada pulsación; por cada clic o texto escrito |

Un modelo local lo mantiene todo en tu Mac. Settings > Privacy permite cambiar entre pantalla completa y modo Private.

## Seguridad

Freefall actúa por ti sin molestar, y siempre puedes detenerlo:

- **Background por defecto en la app.** Actúa en tus aplicaciones mientras tu puntero permanece quieto. Dry-run (planifica, no envía nada) y Drive (ratón y teclado reales, con su propia activación en Ajustes) están a un clic. La línea de comandos sigue en simulación (`dry-run`) salvo que pases `--live` y confirmes.
- **Solo pide permiso antes de lo irreversible.** Enviar un mensaje o correo, borrar, compras y pagos, e introducir credenciales preguntan primero, al igual que salir de una aplicación y cerrar una ventana o pestaña. Settings > Safety desactiva estas confirmaciones; los inicios de sesión, firmas y pagos siguen preguntando siempre, igual que los atajos de teclado para salir de una app o cerrar una ventana o pestaña (Cmd+Q y Cmd+W; en Windows y Linux Alt+F4, Ctrl+F4, Ctrl+W y Ctrl+Q). La regla de preguntar siempre en inicios de sesión, firmas y pagos llegó en la v0.3.1 (23 dic 2026).
- **Esc dos veces detiene todo.** Púlsalo dos veces en menos de un segundo; se sueltan las teclas pulsadas. `--live` se niega a iniciarse si no puede escuchar esta combinación.
- **Tu entrada siempre manda.** En la CLI y en los modos Drive y Dry-run de la app, mover el ratón o escribir detiene al agente. En modo Background sigues trabajando en otras apps mientras actúa, y Esc dos veces sigue deteniéndolo. Con un mando, puntero de cabeza u otro puntero de asistencia, ajusta Settings > Safety > Pointer tolerance a Assistive: la deriva del puntero ya no cuenta como tomar el control, aunque un movimiento deliberado, un clic o una tecla sí lo hacen.
- **Las contraseñas quedan fuera.** Los valores de campos de contraseña y campos seguros nunca se leen ni se envían. La app de Mac y los clientes de Windows y Linux X11 oscurecen en negro la parte visible de las apps de gestores de contraseñas (1Password, Bitwarden, KeePassXC, Dashlane, LastPass, Proton Pass, Keychain Access y las ventanas de contraseña del sistema) en los fotogramas que envían, salvo que lo desactives. Las ventanas emergentes de extensiones de navegador y Linux Wayland no están cubiertas.
- **El texto escrito no se registra.** Lo que escribe Freefall (una contraseña, un número de tarjeta, una respuesta) queda en memoria para la tarea en curso; cada registro e historial guarda solo su longitud y tipo, como `[typed 12 chars: password]`.
- **Sin telemetría.** Los registros de tiempos se quedan en tu equipo en `runs/`. Los fotogramas solo van a los proveedores de modelos que elijas; usa un modelo local si eso no es aceptable.
- **MCP sigue siendo local.** HTTP se enlaza a `127.0.0.1` y requiere un token bearer. Cualquiera con el token puede usar el mismo cerebro y ver imágenes de pantalla. Compártelo solo con clientes de confianza.

Informa sobre vulnerabilidades en privado; ver [SECURITY.md](SECURITY.md).

## Preguntas frecuentes (FAQ)

**¿Necesito una clave de API?** No para probarlo: el modelo Demo está guionizado y se ejecuta sin conexión, y un modelo local mediante Ollama no requiere clave. Para uso real, una sola clave de OpenRouter te da la mayoría de los modelos; las claves de OpenAI, Anthropic y Gemini funcionan directamente.

**¿Adónde van mis claves?** La aplicación las guarda en tu Llavero de inicio de sesión (Keychain) y pasa las que necesita el cerebro (la clave de tu modelo, la del modelo Live y la de OpenAI para la voz) al cerebro que inicia, como variables de entorno de ese único proceso. Un cerebro que inicias tú mismo y la línea de comandos leen tu entorno en su lugar. Las claves nunca se escriben en archivos ni registros, y los errores del proveedor que devuelven una clave se depuran antes de mostrarse o registrarse.

**Mi endpoint compatible con Ollama requiere una clave Bearer.** Define `OLLAMA_API_KEY` en el entorno del proceso que inicia el cerebro, y la URL de la pasarela en la configuración del cerebro (`~/.config/freefall/config.toml`):

```toml
[base_urls]
ollama = "http://127.0.0.1:12345/v1"
```

Sustituye la URL de ejemplo por la URL de tu pasarela; para una pasarela en otro host, usa HTTPS. La clave solo va a esa dirección, y `openai-compatible:<model>` mantiene su propia `OPENAI_COMPATIBLE_API_KEY`. Para leer la clave desde otra variable, nómbrala en `[keys]`, por ejemplo `ollama = "OPENAI_COMPATIBLE_API_KEY"`. El cerebro que inicia Freefall.app solo recibe las claves guardadas en la app, que aún no tiene campo para clave de Ollama: usa un cerebro iniciado por ti y desactiva «Start the brain automatically» en Settings > Brain.

**¿Qué sale de mi Mac?** Toda tu pantalla mientras Freefall se ejecuta (o las ventanas de una app en modo Private), tu voz mientras mantienes pulsado el atajo para hablar (⌃Space por defecto) o mientras Live está activo, y el texto de la app que usas, enviados a los proveedores que elegiste. Ver [Qué sale de tu ordenador](#qué-sale-de-tu-ordenador). No hay telemetría. Elige un modelo local si nada debe salir de la máquina.

**¿Tomará el control de mi ratón?** Solo en modo Drive, que debes habilitar en Ajustes. Dry-run no envía nada y Background actúa en tus apps mientras tu puntero permanece quieto. Esc dos veces detiene todo en todos los modos.

**¿Qué significa `network (cache write failed)` en `freefall models`?** La lista es reciente, pero Freefall no pudo guardarla para uso sin conexión. Comprueba que la carpeta `catalog` bajo tu `data_dir` configurado tenga permisos de escritura, y vuelve a intentarlo con `--refresh`.

**¿Necesito Xcode?** No. Las Command Line Tools compilan y prueban todo.

**La app dice que no encuentra su cerebro.** Ejecuta `make app` en la carpeta Freefall (registra dónde vive el cerebro) y luego haz clic en Retry. `make doctor` explica cualquier otra cosa que falte.

**¿Windows o Linux?** Sí, en vista previa. Junto a la app de Mac, la v0.3.1 incluye un instalador de Windows (un MSI, aún sin firmar) y un AppImage de Linux (X11 y Wayland), en la [página de versiones](https://github.com/walidboulanouar/freefall/releases/latest). En ambos, no se captura ni se envía nada antes de que aceptes los servicios nombrados. Ambos siguen necesitando más pruebas en equipos reales, así que es de esperar algún detalle sin pulir y agradecemos que informes lo que encuentres.

<a id="intel-mac"></a>**¿Mac Intel?** No compatible ni probado; Freefall lo indica claramente en lugar de fallar. `Freefall-macOS.dmg` está compilado solo para Apple silicon. Una instalación desde código fuente (`make app`) se detiene en el paquete `cryptography`: desde la versión 49 no incluye wheel precompilada para Mac Intel, así que pip la compila, lo que requiere una toolchain de Rust y OpenSSL 3 (macOS solo tiene LibreSSL). Freefall no fija una versión anterior de `cryptography` porque esas versiones tienen avisos de seguridad conocidos. Para intentarlo de todos modos, bajo tu propio riesgo: instala Rust con [rustup](https://rustup.rs) y OpenSSL 3 (por ejemplo la fórmula `openssl@3` de Homebrew), luego ejecuta `export OPENSSL_DIR="$(brew --prefix openssl@3)"` y `make app` (la [documentación de instalación de cryptography](https://cryptography.io/en/latest/installation/#building-cryptography-on-macos) tiene los detalles). Otras partes podrían seguir sin funcionar en un Mac Intel.

## Hoja de ruta

- Descargas de la app firmadas y notarizadas, para que no necesites compilarla tú mismo.
- Servidor MCP: más herramientas y cerebros remotos.
- Más proveedores y backends de decisión.
- Más modelos en los benchmarks. [BENCHMARKS.md](BENCHMARKS.md) incluye tasa de éxito y tiempo mediano de tarea para tres planificadores y las pruebas de velocidad sin conexión, con las ejecuciones en bruto; las rutas Anthropic, Gemini, ChatGPT y Ollama aún no están medidas.

## Contribuir

Las pull requests son bienvenidas. Las pruebas se ejecutan sin conexión, sin red y sin entrada real. Lee [CONTRIBUTING.md](CONTRIBUTING.md) para la configuración y las reglas que mantienen este proyecto seguro en los equipos de las personas.

**Cómo revisamos las contribuciones.** Cada cambio es revisado por el mantenedor antes de integrarse. Desde el 15 de diciembre de 2026, las pull requests externas no se fusionan tal cual: portamos el cambio a nuestro propio árbol con sus pruebas, nombramos la pull request en el commit y añadimos a su autor como coautor. Nada entra a menos que `make ci` pase (todas las pruebas sin conexión, escaneo de secretos, auditoría de dependencias, política de flujos de trabajo). La barrera de seguridad sigue pidiendo confirmación antes de envíos, eliminaciones, compras, pagos y credenciales, y la falta de respuesta significa no. Detalles en [CONTRIBUTING.md](CONTRIBUTING.md#how-we-review-contributions).

```bash
make test                     # Python tests, then Swift tests (CI runs the same on macOS)
```

## Licencia

MIT. Ver [LICENSE](LICENSE).

La vía de puntero opcional se comunica con [Dexter-1 0.8B](https://huggingface.co/SteelmanLabs/Dexter-1-0.8B) de Steelman Labs, cuyo modelo y [código de servidor](https://github.com/Steelman-Labs/dexter) están bajo licencia Apache 2.0. Ninguno de los dos está incluido; tú ejecutas el servidor por tu cuenta.
