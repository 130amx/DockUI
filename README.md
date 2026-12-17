# DockUI y NodeX

> **DockUI**: Docker, simplificado. **NodeX**: conecta tu conocimiento.

> DockUI antes se llamaba **Dockly**. Si lo tenías instalado, instala DockUI: quita el Dockly antiguo y conserva tus ajustes y chats. En NodeX, los chats pasan solos de `Chats/Dockly` a `Chats/DockUI`.

Dos apps de escritorio para Windows que funcionan solas o juntas:

- **DockUI** es una interfaz para Docker: contenedores, imágenes, volúmenes, redes, logs, terminal y un chat con modelos de IA locales (Ollama). Detecta tu gráfica NVIDIA y la usa para que los modelos vayan rápido.
- **NodeX** es una app de notas en Markdown, al estilo Obsidian. Incluye grafo, búsqueda, plantillas, nota diaria y el historial de tus chats con Claude y con DockUI. También puede conectarse a **Claude Code** para que Claude consulte tus notas antes de responder.

Si tienes las dos, DockUI muestra tus notas de NodeX en un apartado propio y guarda allí sus chats.

## Descargar e instalar

1. Ve a [**Releases**](../../releases/latest) y descarga lo que quieras:
   - `Dockly_x.y.z_x64-setup.exe`
   - `NodeX_x.y.z_x64-setup.exe`
2. Ejecuta el instalador. Se instala solo para tu usuario y no pide permisos de administrador.
3. **Aviso de Windows SmartScreen:** los instaladores aún no están firmados, así que Windows puede mostrar «Windows protegió tu PC». Pulsa **Más información → Ejecutar de todas formas**.

**Requisitos:**

| | DockUI | NodeX |
| --- | --- | --- |
| Windows 10 u 11 (64 bits) | ✔ | ✔ |
| [Docker Desktop](https://www.docker.com/products/docker-desktop/) | ✔ (si no lo tienes, DockUI lo instala) | — |
| [Claude Code](https://claude.com/claude-code) | — | Opcional, para la conexión con Claude |
| WebView2 | Viene con Windows 11. Si falta, el instalador lo descarga solo. | |
| Gráfica NVIDIA con driver actualizado | Opcional, para acelerar la IA (Docker Desktop con WSL 2) | — |

## DockUI

| Sección | Qué hace |
| --- | --- |
| **Dashboard** | Muestra el estado de Docker y el uso de CPU y memoria en directo. Si Docker Desktop está cerrado, lo arranca; si no está instalado, lo descarga e instala (instalador oficial, con la firma comprobada); y avisa cuando hay una versión nueva para actualizarlo con un botón. |
| **Gráfica** | Detecta tu gráfica NVIDIA y muestra su memoria (VRAM), uso, temperatura y consumo, qué contenedores la usan y cuánto de cada modelo cabe en ella. Si un contenedor de IA no la usa, la activa con un clic sin perder datos. |
| **Contenedores** | Iniciar, detener, reiniciar, pausar, crear y eliminar contenedores. Incluye logs en directo y una shell dentro del contenedor. Al crearlos, «Usar la gráfica» se activa sola con imágenes de IA (Ollama, vLLM, ComfyUI…). |
| **IA local** | Detecta las herramientas de IA local de tu equipo (Ollama en Docker o en Windows, LM Studio, Jan, GPT4All, Docker Model Runner, LocalAI, vLLM, llama.cpp, Open WebUI) y, según tu gráfica, tu RAM y tu procesador, te recomienda cuál usar y qué tamaño de modelo, con el siguiente paso a un clic: crear Ollama con la gráfica, arrancarlo, activarle la gráfica o descargar el modelo. |
| **Chat** | Conversa con tus modelos de IA locales (Ollama o Docker Model Runner). Adjunta imágenes (modelos con visión, como qwen3.5) y archivos de texto o código con el clip, arrastrándolos o pegándolos. Ajusta sola la memoria (contexto) que necesita cada conversación, hasta el máximo que admite cada modelo. Muestra qué parte del modelo va en la gráfica. Con NodeX, consulta tus notas antes de responder y te dice cuáles usó. |
| **Modo herramientas** *(Chat)* | Comprueba si un modelo sabe usar herramientas antes de darle acceso a tu PC. Le ofrece 23 (archivos, PC, Docker y NodeX) y muestra cuál elige, con qué datos y su nivel de riesgo (solo lee, pediría permiso, peligrosa). Son simuladas: no se ejecuta nada. |
| **NodeX** *(extensión)* | Tus notas de NodeX dentro de DockUI. Necesita NodeX instalado. |
| **Hugging Face** *(extensión)* | Busca modelos GGUF y descárgalos a Ollama, con un apartado de descargas (progreso, velocidad y descargas cortadas, también las que no lanzó DockUI). Si no tienes Ollama, lo crea con un clic, ya con tu gráfica. |
| **Imágenes, Volúmenes, Redes, Terminal** *(avanzado)* | Gestión completa. Se activan en Ajustes → Opciones avanzadas. |

Todas las acciones destructivas piden confirmación. DockUI no guarda credenciales: habla con Docker por su conexión local y con Hugging Face solo con peticiones públicas.

## NodeX

- **Tus notas son tuyas.** Son archivos `.md` normales en la carpeta que elijas: puedes abrirlas con cualquier editor o sincronizarlas con OneDrive, Git, etc.
- **Editor** con guardado automático, `[[enlaces]]` entre notas, `#etiquetas`, modo lectura (Ctrl+E) y enlaces entrantes.
- **Búsqueda global** (Ctrl+K) y **paleta de comandos** (Ctrl+P).
- **Grafo** de tus notas con filtros, grupos de colores y fuerzas ajustables. Los chats de Claude Code, la app de Claude y DockUI salen en zonas separadas.
- **Plantillas** con variables (`{{title}}`, `{{date}}`…) y **nota diaria**.
- **Chats:** todo lo que hablas con Claude y con DockUI queda como notas, solo:
  - **Claude Code:** se copia cada minuto mientras NodeX o DockUI están abiertos.
  - **Chat de DockUI:** se guarda al terminar cada respuesta.
  - **App de Claude / claude.ai:** sus chats viven en la nube. Con NodeX conectado, Claude guarda un resumen de cada conversación; y si descargas la exportación oficial (Ajustes → Privacidad → Exportar datos) en tu carpeta Descargas, NodeX la importa sola con el historial completo, también cuando llega en varios ZIP (`conversations-000.zip`, …). Trae además tus proyectos, la memoria de Claude, la lista de artefactos y **los archivos que Claude creó en cada chat** (HTML, scripts, apuntes…), guardados junto a su conversación.
  - **Temas:** cada chat se enlaza con los temas de los que trata (Docker, Linux, Python…), con una nota por tema en `Chats/Temas`. Los temas y sus palabras clave se editan en `.nodex/temas.json`.
- **Conexión con Claude:** pulsa *Conectar* en NodeX → Chats o en los Ajustes de NodeX. Funciona con Claude Code y con la app de Claude de escritorio (reiníciala después). Entonces:
  - antes de cada pregunta, Claude Code recibe las notas relacionadas;
  - Claude tiene herramientas para buscar, leer y crear notas. Nunca borra ni reescribe las que ya tienes;
  - en la app de Claude, además, guarda un resumen de cada conversación.

  *Desconectar* quita solo lo que añadió NodeX. Antes de cambiar la configuración de Claude, guarda una copia de seguridad.

## Desarrollo

Necesitas:

- Node.js 20 o superior y npm
- Rust estable (`rustup`, toolchain `stable-x86_64-pc-windows-msvc`)
- Visual Studio Build Tools (MSVC)
- Docker Desktop, para DockUI

```powershell
npm install            # dependencias del frontend
npm run tauri dev      # DockUI en modo desarrollo
npm run nodex          # NodeX en modo desarrollo
npm run typecheck      # comprobación de tipos
npm run gen:types      # regenera los tipos TypeScript desde Rust
cargo test --workspace # tests de Rust
npm run bundle         # instalador de DockUI (incluye nodex-mcp)
npm run nodex:bundle   # instalador de NodeX (incluye nodex-mcp)
```

Los instaladores quedan en `src-tauri/target/release/bundle/nsis/`. Los tests marcados `#[ignore]` usan el Docker real: crean y borran sus propios recursos. Se ejecutan con `cargo test -p dockui -- --ignored`.

### Estructura

| Carpeta | Contenido |
| --- | --- |
| `src-tauri/` | Backend de DockUI (Rust): Docker, extensiones y comandos |
| `src/` | Interfaz de DockUI (React + Tailwind) y sistema de diseño compartido |
| `nodex/core/` | Motor de NodeX: notas, índice de búsqueda, grafo, chats, plantillas y conexión con Claude |
| `nodex/ui/` | Interfaz de NodeX, compartida por la app NodeX y por DockUI |
| `nodex/app/` | La app de escritorio NodeX |
| `nodex/mcp/` | `nodex-mcp`: servidor MCP y hook de Claude Code |
| `docs/` | Arquitectura y planes |

Más detalle en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) y [docs/nodex/ARCHITECTURE.md](docs/nodex/ARCHITECTURE.md).

## Contribuir

Las issues y los pull requests son bienvenidos. Mira [CONTRIBUTING.md](CONTRIBUTING.md).

## Licencia

[MIT](LICENSE)
