# Dockly y NodeX

> **Dockly**: Docker, simplificado. **NodeX**: conecta tu conocimiento.

Dos apps de escritorio para Windows que funcionan solas o juntas:

- **Dockly** es una interfaz para Docker: contenedores, imágenes, volúmenes, redes, logs, terminal y un chat con modelos de IA locales (Ollama).
- **NodeX** es una app de notas en Markdown, al estilo Obsidian. Incluye grafo, búsqueda, plantillas, nota diaria y el historial de tus chats con Claude y con Dockly. También puede conectarse a **Claude Code** para que Claude consulte tus notas antes de responder.

Si tienes las dos, Dockly muestra tus notas de NodeX en un apartado propio y guarda allí sus chats.

## Descargar e instalar

1. Ve a [**Releases**](../../releases/latest) y descarga lo que quieras:
   - `Dockly_x.y.z_x64-setup.exe`
   - `NodeX_x.y.z_x64-setup.exe`
2. Ejecuta el instalador. Se instala solo para tu usuario y no pide permisos de administrador.
3. **Aviso de Windows SmartScreen:** los instaladores aún no están firmados, así que Windows puede mostrar «Windows protegió tu PC». Pulsa **Más información → Ejecutar de todas formas**.

**Requisitos:**

| | Dockly | NodeX |
| --- | --- | --- |
| Windows 10 u 11 (64 bits) | ✔ | ✔ |
| [Docker Desktop](https://www.docker.com/products/docker-desktop/) | ✔ | — |
| [Claude Code](https://claude.com/claude-code) | — | Opcional, para la conexión con Claude |
| WebView2 | Viene con Windows 11. Si falta, el instalador lo descarga solo. | |

## Dockly

| Sección | Qué hace |
| --- | --- |
| **Dashboard** | Muestra el estado de Docker y el uso de CPU y memoria en directo. Si Docker Desktop está cerrado, lo arranca. |
| **Contenedores** | Iniciar, detener, reiniciar, pausar, crear y eliminar contenedores. Incluye logs en directo y una shell dentro del contenedor. |
| **Chat** | Conversa con tus modelos de IA locales (Ollama o Docker Model Runner). |
| **NodeX** *(extensión)* | Tus notas de NodeX dentro de Dockly. Necesita NodeX instalado. |
| **Hugging Face** *(extensión)* | Busca modelos GGUF y descárgalos a Ollama. |
| **Imágenes, Volúmenes, Redes, Terminal** *(avanzado)* | Gestión completa. Se activan en Ajustes → Opciones avanzadas. |

Todas las acciones destructivas piden confirmación. Dockly no guarda credenciales: habla con Docker por su conexión local y con Hugging Face solo con peticiones públicas.

## NodeX

- **Tus notas son tuyas.** Son archivos `.md` normales en la carpeta que elijas: puedes abrirlas con cualquier editor o sincronizarlas con OneDrive, Git, etc.
- **Editor** con guardado automático, `[[enlaces]]` entre notas, `#etiquetas`, modo lectura (Ctrl+E) y enlaces entrantes.
- **Búsqueda global** (Ctrl+K) y **paleta de comandos** (Ctrl+P).
- **Grafo** de tus notas con filtros, grupos de colores y fuerzas ajustables.
- **Plantillas** con variables (`{{title}}`, `{{date}}`…) y **nota diaria**.
- **Chats:** guarda tus conversaciones de Claude Code, de claude.ai (importando su exportación en ZIP) y del Chat de Dockly como notas.
- **Conexión con Claude Code:** pulsa *Conectar* en NodeX → Chats o en los Ajustes de NodeX. Entonces:
  - antes de cada pregunta, Claude recibe las notas relacionadas;
  - Claude tiene herramientas para buscar, leer y crear notas. Nunca borra ni reescribe las que ya tienes.

  *Desconectar* quita solo lo que añadió NodeX. Antes de cambiar la configuración de Claude, guarda una copia de seguridad.

## Desarrollo

Necesitas:

- Node.js 20 o superior y npm
- Rust estable (`rustup`, toolchain `stable-x86_64-pc-windows-msvc`)
- Visual Studio Build Tools (MSVC)
- Docker Desktop, para Dockly

```powershell
npm install            # dependencias del frontend
npm run tauri dev      # Dockly en modo desarrollo
npm run nodex          # NodeX en modo desarrollo
npm run typecheck      # comprobación de tipos
npm run gen:types      # regenera los tipos TypeScript desde Rust
cargo test --workspace # tests de Rust
npm run bundle         # instalador de Dockly (incluye nodex-mcp)
npm run nodex:bundle   # instalador de NodeX (incluye nodex-mcp)
```

Los instaladores quedan en `src-tauri/target/release/bundle/nsis/`. Los tests marcados `#[ignore]` usan el Docker real: crean y borran sus propios recursos. Se ejecutan con `cargo test -p dockly -- --ignored`.

### Estructura

| Carpeta | Contenido |
| --- | --- |
| `src-tauri/` | Backend de Dockly (Rust): Docker, extensiones y comandos |
| `src/` | Interfaz de Dockly (React + Tailwind) y sistema de diseño compartido |
| `nodex/core/` | Motor de NodeX: notas, índice de búsqueda, grafo, chats, plantillas y conexión con Claude |
| `nodex/ui/` | Interfaz de NodeX, compartida por la app NodeX y por Dockly |
| `nodex/app/` | La app de escritorio NodeX |
| `nodex/mcp/` | `nodex-mcp`: servidor MCP y hook de Claude Code |
| `docs/` | Arquitectura y planes |

Más detalle en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) y [docs/nodex/ARCHITECTURE.md](docs/nodex/ARCHITECTURE.md).

## Contribuir

Las issues y los pull requests son bienvenidos. Mira [CONTRIBUTING.md](CONTRIBUTING.md).

## Licencia

[MIT](LICENSE)
