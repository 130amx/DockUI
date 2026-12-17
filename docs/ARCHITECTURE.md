# DockUI — Fase 1: Arquitectura y planificación

> *Container management, simplified.*

Documento de referencia para todas las fases. Cualquier decisión que cambie lo que aquí se describe debe actualizar este archivo.

---

## 0. Entorno verificado (11-12-2026)

| Componente | Estado |
|---|---|
| Windows 11 Pro (26300) | ✅ WebView2 incluido en el sistema |
| Docker CLI 29.9.2 | ✅ |
| Docker Engine 29.9.2 (Linux, vía Docker Desktop) | ✅ escuchando en `\\.\pipe\docker_engine` |
| Node.js 24.18 / npm 11.16 | ✅ |
| Visual Studio Build Tools 2026 (MSVC) | ✅ |
| **Rust (rustup / cargo)** | ❌ **No instalado — requisito para la Fase 2** |

---

## 1. Arquitectura

Aplicación de escritorio con dos procesos claramente separados:

```
┌──────────────────────────── DockUI.exe ─────────────────────────────┐
│                                                                     │
│  FRONTEND (WebView2)                    BACKEND (Rust, nativo)      │
│  React + TypeScript                     Tauri core                  │
│  ┌───────────────────────┐   invoke()   ┌────────────────────────┐  │
│  │ Páginas / features    │ ───────────▶ │ commands/  (fachada)   │  │
│  │ TanStack Query (caché)│ ◀─────────── │   validación, errores  │  │
│  │ Zustand (estado UI)   │   Result     ├────────────────────────┤  │
│  │ xterm.js (logs/tty)   │              │ docker/    (dominio)   │  │
│  └───────────────────────┘   Channel<T> │   bollard client       │  │
│            ▲                ◀────────── │   supervisor conexión  │  │
│            │   eventos/streams          │   streams: events,     │  │
│            └─────────────────────────── │   stats, logs, exec    │  │
│                                         └───────────┬────────────┘  │
└─────────────────────────────────────────────────────┼───────────────┘
                                                      │ HTTP sobre named pipe
                                                      ▼
                                   Docker Engine API  (\\.\pipe\docker_engine
                                                       o DOCKER_HOST / tcp)
```

**Principios**

1. **El frontend nunca habla con Docker.** Solo invoca comandos tipados del backend. El WebView no tiene acceso a red local, sistema de archivos ni shell.
2. **Backend en capas:** `commands/` (frontera IPC: serializa, valida, mapea errores) → `docker/` (lógica de dominio sobre bollard). Los comandos no contienen lógica Docker; el dominio no conoce Tauri. Esto permite testear `docker/` contra un Engine real sin UI.
3. **Un único cliente Docker compartido** en el estado de la app, gestionado por un *supervisor de conexión* que conoce en todo momento el estado del Engine.
4. **Dirigido por eventos, no por polling ciego:** el stream `/events` de Docker invalida la caché del frontend. El polling existe solo como respaldo y para métricas.
5. **Tipos compartidos:** los DTO de Rust generan sus tipos TypeScript (`ts-rs`) → una sola fuente de verdad, sin desajustes entre capas.
6. **Datos reales o estado explícito:** nunca hay datos de ejemplo. Sin conexión ⇒ pantalla de desconexión con diagnóstico.

---

## 2. Tecnologías y justificación

| Capa | Elección | Por qué | Descartado |
|---|---|---|---|
| Shell de escritorio | **Tauri 2** | Binario de ~8–15 MB, ~40–80 MB de RAM, usa WebView2 del sistema; backend nativo en Rust; modelo de *capabilities* que restringe qué puede invocar la UI; instalador NSIS/MSI integrado. | **Electron**: 150 MB+, 200 MB+ de RAM; contradice "rápida y ligera". **WPF/WinUI**: no reutiliza el ecosistema web para una UI tipo Linear/Vercel. |
| Cliente Docker | **bollard** (crate Rust) | Cliente asíncrono de la Docker Engine API, mantenido, soporta named pipe de Windows, `DOCKER_HOST`, TCP/TLS, negociación de versión de API, y streams (logs, stats, events, exec, pull). | **Invocar `docker` CLI y parsear su salida**: frágil, lento (un proceso por llamada), dependiente del formato de texto. **Llamar a la API desde JS**: el WebView no puede abrir el named pipe y expondría el Engine (equivale a root) a la capa web. |
| Runtime async | **tokio** | Requerido por bollard y Tauri; tareas para streams cancelables. | — |
| UI | **React 19 + TypeScript (strict)** | Ecosistema maduro para componentes accesibles, tipado estricto. | — |
| Build frontend | **Vite** | Plantilla oficial de Tauri, HMR rápido. | — |
| Estado de servidor | **TanStack Query** | Caché, deduplicación, `refetchInterval`, invalidación por eventos, estados de carga/error de serie. | Redux: mucho boilerplate para datos remotos. |
| Estado de UI | **Zustand** | Mínimo, sin providers; tema, sidebar, preferencias. | — |
| Routing | **React Router** (memory/hash) | Navegación entre secciones sin servidor. | — |
| Estilos | **Tailwind CSS v4 + tokens CSS** | Tokens como variables CSS (tema claro/oscuro sin recompilar), utilidades consistentes. | CSS-in-JS: coste en runtime. |
| Primitivas | **Radix UI** | Diálogos, menús, tooltips, selects accesibles y sin estilos propios. | Librerías con estética impuesta (MUI, Ant). |
| Iconos | **Lucide** | Trazo uniforme de 1.5 px, coherente, tree-shakeable. | — |
| Terminal / logs | **xterm.js** (+ fit, web-links, search) | Estándar de facto; soporta TTY real, ANSI, búsqueda. | — |
| Gráficas | **SVG propio** (sparklines) | El dashboard solo necesita líneas pequeñas; evita 100 KB+ de librería. | Recharts/Chart.js (se reevaluará si hiciera falta). |
| Tipografía | **Geist Sans / Geist Mono** (OFL, empaquetadas) | Moderna, legible a 13 px, funciona offline. | Fuentes por CDN (la app debe funcionar sin red). |
| Tipos compartidos | **ts-rs** | Genera `.ts` desde structs Rust. | — |
| Gestor de paquetes | **npm** | Ya instalado; evita una dependencia más. | — |
| Instalador | **Tauri bundler → NSIS (.exe)** (+ MSI opcional) | Instalación por usuario sin admin, bootstrapper de WebView2. | — |

---

## 3. Estructura de carpetas

```
DockUI/
├─ docs/
│  └─ ARCHITECTURE.md
├─ brand/                        # Identidad visual (fuente)
│  ├─ logo.svg                   # Marca sobre fondo transparente
│  └─ app-icon.svg               # Icono de aplicación (fuente de src-tauri/icons)
├─ src-tauri/                    # ── BACKEND ──
│  ├─ Cargo.toml
│  ├─ tauri.conf.json
│  ├─ capabilities/default.json  # Qué comandos puede invocar la ventana
│  ├─ icons/                     # Generados con `tauri icon`
│  └─ src/
│     ├─ main.rs                 # Entrada (solo llama a lib::run)
│     ├─ lib.rs                  # Builder de Tauri, registro de comandos y estado
│     ├─ error.rs                # AppError tipado → { kind, message } serializable
│     ├─ state.rs                # AppState: cliente Docker + supervisor
│     ├─ models/                 # DTOs serde (camelCase) + #[derive(TS)]
│     │  ├─ system.rs  containers.rs  images.rs  volumes.rs  networks.rs
│     ├─ docker/                 # Dominio (no depende de Tauri)
│     │  ├─ connection.rs        # Conexión, negociación de versión, endpoint
│     │  ├─ supervisor.rs        # Estado del Engine, reconexión con backoff
│     │  ├─ diagnostics.rs       # ¿Instalado? ¿Servicio parado? ¿Permisos?
│     │  ├─ events.rs            # Stream /events → notificaciones
│     │  ├─ stats.rs             # Agregación CPU/RAM
│     │  ├─ containers.rs  images.rs  volumes.rs  networks.rs
│     │  ├─ logs.rs  exec.rs     # Fase 6
│     └─ commands/               # Frontera IPC (#[tauri::command])
│        ├─ system.rs  containers.rs  images.rs  volumes.rs  networks.rs
│        └─ streams.rs           # Suscripciones vía Channel<T> + cancelación
├─ src/                          # ── FRONTEND ──
│  ├─ main.tsx
│  ├─ app/
│  │  ├─ App.tsx  router.tsx  providers.tsx
│  │  └─ shell/                  # Titlebar, Sidebar, ConnectionGate, CommandPalette
│  ├─ features/                  # Una carpeta por sección (páginas + componentes + hooks)
│  │  ├─ dashboard/
│  │  ├─ connection/             # Pantalla de desconexión + guía de solución
│  │  ├─ containers/  images/  volumes/  networks/
│  │  ├─ terminal/
│  │  └─ settings/
│  ├─ components/ui/             # Sistema de diseño: Button, Badge, Card, Table,
│  │                             # Dialog, ConfirmDialog, Input, Select, Tooltip,
│  │                             # Skeleton, Spinner, EmptyState, Toast, Kbd...
│  ├─ lib/
│  │  ├─ ipc/                    # Wrappers tipados de invoke() por dominio
│  │  ├─ query-keys.ts           # Claves de TanStack Query centralizadas
│  │  ├─ format.ts               # Bytes, porcentajes, fechas relativas
│  │  └─ cn.ts
│  ├─ hooks/                     # useDockerEvents, useVisibility, useStream
│  ├─ stores/                    # Zustand: ui.ts (tema, sidebar)
│  ├─ styles/                    # tokens.css, globals.css
│  ├─ types/generated/           # Salida de ts-rs (no editar a mano)
│  └─ assets/fonts/
├─ index.html  package.json  tsconfig.json  vite.config.ts
└─ README.md
```

Regla: **una feature nueva = una carpeta en `features/` + un módulo en `docker/` + uno en `commands/`.** Nada más que tocar salvo el router y el sidebar. Así queda preparada para crecer (Compose, registros privados, contextos remotos…).

---

## 4. Sistema de diseño

### 4.1 Principios
- **Contenido primero:** los bordes sutiles separan; no se usan sombras pesadas ni gradientes decorativos.
- **Compacto pero respirable:** densidad tipo Raycast en listas, espaciado generoso entre bloques.
- **Un único color de acento**, usado con moderación (foco, selección, marca). El color con significado se reserva para estados.
- **El estado se entiende sin leer:** punto de color + etiqueta en cada contenedor.

### 4.2 Color (tokens semánticos, expuestos como variables CSS)

| Token | Oscuro (por defecto) | Claro | Uso |
|---|---|---|---|
| `--bg` | `#0A0A0B` | `#FFFFFF` | Fondo de la ventana |
| `--bg-subtle` | `#111113` | `#FAFAFA` | Sidebar, cabeceras de tabla |
| `--surface` | `#161618` | `#FFFFFF` | Tarjetas, paneles |
| `--surface-hover` | `#1C1C1F` | `#F4F4F5` | Hover de filas |
| `--border` | `#232326` | `#E4E4E7` | Bordes por defecto |
| `--border-strong` | `#2E2E32` | `#D4D4D8` | Inputs, separadores marcados |
| `--text` | `#EDEDEF` | `#18181B` | Texto principal |
| `--text-muted` | `#A1A1AA` | `#52525B` | Texto secundario |
| `--text-faint` | `#6B6B74` | `#A1A1AA` | Metadatos, placeholders |
| `--accent` | `#8B7CF6` | `#6D5DF0` | Marca, foco, elemento activo |
| `--accent-muted` | `#8B7CF61F` | `#6D5DF014` | Fondo de selección |
| `--success` | `#3DD68C` | `#16A34A` | Running |
| `--warning` | `#F5B544` | `#D97706` | Paused / restarting |
| `--danger` | `#F2555A` | `#DC2626` | Errores, acciones destructivas |
| `--neutral` | `#71717A` | `#A1A1AA` | Exited / created |

El acento violeta se eligió deliberadamente para **no evocar el azul de Docker**. El botón primario es neutro (texto sobre `--text`, estilo Vercel); el acento no se usa en botones.

### 4.3 Tipografía
- **Geist Sans** para la interfaz, **Geist Mono** para IDs, puertos, tamaños, logs y terminal.
- Base **13 px** (densidad de app de escritorio). Escala: 11 · 12 · 13 · 14 · 16 · 20 · 24 · 32.
- Pesos: 400 texto, 500 etiquetas y navegación, 600 títulos. Números con `font-variant-numeric: tabular-nums` (métricas no "bailan" al actualizarse).

### 4.4 Espaciado, forma y elevación
- Rejilla de **4 px**: 4 · 8 · 12 · 16 · 24 · 32 · 48.
- Radios: 6 px (inputs, botones), 8 px (tarjetas), 12 px (diálogos).
- Elevación por **borde + capa**, no por sombra; los diálogos usan una sombra suave y un overlay al 60 %.
- Altura de fila en tablas: 40 px; controles: 32 px (compacto 28 px).

### 4.5 Movimiento
- Duraciones: 120 ms (hover/press), 180 ms (popovers), 240 ms (diálogos, paneles).
- Curva: `cubic-bezier(0.16, 1, 0.3, 1)` (salida suave).
- Solo `opacity` y `transform` (sin layout thrashing). Respeta `prefers-reduced-motion`.
- Cambios de estado de un contenedor: transición de color del punto de estado, sin parpadeos.

### 4.6 Layout y ventana
- **Barra de título propia** (sin decoraciones nativas) con controles de ventana estilo Windows 11 y zona arrastrable.
- **Sidebar** 224 px con secciones: Dashboard, Contenedores, Imágenes, Volúmenes, Redes, Terminal · Ajustes abajo. Se colapsa a 56 px (solo iconos) bajo 1000 px de ancho o manualmente.
- Contenido con ancho máximo legible y tablas con **columnas por prioridad** (se ocultan las menos importantes al estrechar).
- Ventana mínima: 880 × 560.
- **Paleta de comandos** (`Ctrl+K`, inspirada en Raycast) prevista en la arquitectura para acciones rápidas.

### 4.7 Componentes base (Fase 2 crea los necesarios, el resto se añade por fase)
Button (primary/secondary/ghost/danger), IconButton, Badge/StatusDot, Card, StatCard, Table, Dialog, **ConfirmDialog** (obligatorio en operaciones destructivas, con el nombre del recurso), Input, Select, Tooltip, Skeleton, Spinner, EmptyState, Toast, Kbd.

### 4.8 Identidad
Logotipo en `brand/`: una **"D" formada por tres contenedores apilados** — la barra central, más larga, crea la curva de la letra. Comunica orden (apilado), contenedores (bloques) y la inicial de la marca, sin parecerse a la ballena de Docker. Monocromo con la barra central en el acento.

---

## 5. Comunicación con Docker Engine

### 5.1 Conexión
- Endpoint por orden de prioridad: **ajuste del usuario** → variable `DOCKER_HOST` → **named pipe `npipe:////./pipe/docker_engine`** (Docker Desktop en Windows).
- bollard **negocia la versión de API** con el Engine al conectar (compatible con versiones antiguas y nuevas).
- Soportado en el futuro sin cambios de arquitectura: TCP/TLS (Engine remoto, WSL sin Docker Desktop), contextos de Docker.

### 5.2 Supervisor de conexión y diagnóstico
Una tarea de fondo mantiene el estado `EngineStatus` y lo emite al frontend:

| Estado | Detección | Qué ve el usuario |
|---|---|---|
| `connected` | `ping` OK | App normal + versión del Engine |
| `connecting` | primer intento / reintento | Indicador discreto |
| `notInstalled` | pipe ausente y sin `docker.exe` ni Docker Desktop en rutas/registro | Guía de instalación |
| `notRunning` | Docker instalado pero el pipe no existe / no responde | Guía: abrir Docker Desktop, comprobar el servicio, botón *Reintentar* |
| `permissionDenied` | acceso denegado al pipe | Guía: grupo `docker-users`, cerrar sesión |
| `error` | otro fallo | Mensaje técnico + copiar detalles |

Reconexión con *backoff* (1 s → 2 s → 5 s → máx. 10 s). Al reconectar, el frontend invalida toda la caché. Mientras el estado no sea `connected`, el `ConnectionGate` muestra la pantalla de desconexión en lugar de las secciones (nunca datos simulados ni datos antiguos sin aviso).

### 5.3 Patrones IPC
1. **Comandos request/response** (`invoke`) para lecturas y acciones: `list_containers`, `start_container`, `remove_image`… Devuelven `Result<T, AppError>`; `AppError` se serializa como `{ kind, message }` (`notFound`, `conflict`, `engineUnavailable`, `invalidInput`, `docker`…) para mostrar mensajes claros.
2. **Streams con `tauri::ipc::Channel<T>`** para flujos continuos: eventos, estadísticas, logs, progreso de `pull` y sesiones `exec`. Cada suscripción devuelve un id; `unsubscribe(id)` cancela la tarea tokio en el backend. Al desmontar un componente se cancela su stream.

### 5.4 Estrategia de actualización (evitar consumo innecesario)

| Dato | Mecanismo | Coste |
|---|---|---|
| Lista de contenedores, imágenes, volúmenes, redes | Fetch al entrar en la vista; **invalidación por evento** de Docker (agrupado 250 ms); respaldo cada 30 s | Mínimo |
| Estado del Engine | Stream de eventos activo = vivo; si cae, supervisor hace `ping` | Mínimo |
| CPU / RAM agregados (dashboard) | Backend lee stats de contenedores en ejecución y emite un agregado **cada 2 s**, **solo mientras haya un suscriptor** | Medio, acotado |
| Uso de espacio (`system df`) | **Bajo demanda** y cacheado (es una llamada costosa) | Puntual |
| Ventana minimizada/oculta | Se pausan stats y polling; los eventos siguen y se aplican al volver | Casi nulo |

### 5.5 Seguridad
- Capabilities de Tauri: la ventana solo puede invocar los comandos de DockUI; sin plugin de shell genérico ni acceso libre a FS.
- CSP estricta, sin recursos remotos (fuentes e iconos empaquetados).
- Validación de entradas en `commands/` (nombres, puertos, rutas de bind mount).
- **Credenciales de registro:** DockUI no las guarda. Para pulls privados (Fase 4) se delega en los *credential helpers* de Docker (`docker-credential-desktop` / `wincred`, Administrador de credenciales de Windows). Las descargas públicas de Docker Hub no requieren credenciales.
- La consola de comandos (Fase 6) lanza el binario `docker` directamente con argumentos (sin pasar por `cmd`/PowerShell), evitando inyección de comandos de shell: `;`, `&&` o `|` llegan a docker como texto. No usa pseudo-terminal, así que los comandos interactivos (`-it`) se rechazan y se remite a la pestaña Shell. Los subcomandos que borran o detienen (`rm`, `rmi`, `prune`, `kill`, `stop`, `down`…) piden confirmación.

---

## 6. Plan por fases

| Fase | Entregable | Validación |
|---|---|---|
| 1 | Este documento + identidad visual | Revisión del usuario |
| 2 | Scaffold Tauri, shell (titlebar, sidebar, tema), supervisor de conexión, pantalla de desconexión, dashboard con datos reales y stats en vivo | Arrancar/parar contenedores desde CLI y ver el dashboard reaccionar; cerrar Docker Desktop y ver la desconexión y reconexión |
| 3 | Contenedores: lista, acciones, formulario de creación, inspección | Cada operación contra el Engine real · **validada** |
| 4 | Imágenes: lista, pull con progreso, eliminar, crear contenedor desde imagen | Pull real desde Docker Hub · **validada** |
| 5 | Volúmenes y redes | CRUD real y relaciones con contenedores · **hecha** (`docker/volumes.rs`, `docker/networks.rs`) |
| 6 | Logs en tiempo real, shell en contenedor, terminal de comandos Docker | Sesiones TTY reales · **hecha** (`docker/logs.rs`, `docker/shell.rs` con exec + xterm.js, `docker/cli.rs`) |
| 7 | Pulido, rendimiento, instalador NSIS | Instalación limpia en Windows · **hecha**: secciones cargadas bajo demanda, pantalla de error por sección, v1.0.0, instalador NSIS por usuario (español/inglés) |
| **Nueva** | **Chat con modelos de IA detectados en Docker** (pestaña Chat + selector de modelo) | Conversación real con un modelo de Ollama en contenedor |

### Requisitos añadidos durante la Fase 2

- **Arranque automático de Docker** *(implementado en la Fase 2)*: si el Engine no responde al abrir DockUI y Docker Desktop está instalado, se abre una vez por sesión. Desactivable en Ajustes → Docker (`settings.json` en la carpeta de configuración del usuario).
- **Modo simple por defecto** *(implementado)*: la barra lateral muestra solo Dashboard y Contenedores (y Chat). Imágenes, Volúmenes, Redes y Terminal aparecen al activar Ajustes → Opciones avanzadas; sus rutas redirigen al Dashboard si están ocultas. Preferencia de interfaz guardada en `localStorage`.
- **Extensión Hugging Face** *(implementada: `src-tauri/src/extensions/huggingface.rs`, `src/features/huggingface/`)*: paquete opcional que se activa en Ajustes → Extensiones. Si no hay Ollama, ofrece crearlo (ollama/ollama, puerto 11434, volumen `ollama`). Avisa si una versión puede no caber en la memoria de Docker, omite los GGUF partidos (Ollama no los admite) y permite borrar modelos instalados con confirmación. HTTPS con el TLS nativo de Windows (schannel). Busca modelos GGUF con la API pública de Hugging Face (`/api/models?filter=gguf`) y los descarga a través de Ollama (`POST /api/pull` con `hf.co/{repo}:{cuantización}`), mostrando el progreso. Los modelos privados o con acceso restringido necesitarían un token, que se guardaría en el Administrador de credenciales de Windows y nunca en texto plano.
- **Extensión NodeX** *(Fase 1 de planificación hecha: ver [nodex/ARCHITECTURE.md](nodex/ARCHITECTURE.md))*: espacio de conocimiento integrado (notas Markdown locales, enlaces, grafo) conectado a los recursos Docker. Funciona aunque Docker esté apagado.
- **Servidor MCP** *(propuesto por el equipo, pendiente de diseño)*: expone herramientas de DockUI (listar, iniciar y detener contenedores, ver logs…) para que Claude pueda usarlas. Las operaciones destructivas siguen necesitando confirmación.
- **Pestaña Chat** *(implementada)*: `docker/ai.rs` (detección + streaming), `commands/chat.rs`, `src/features/chat/`. Conversaciones guardadas en `localStorage` (máx. 50); los tokens se aplican agrupados cada 50 ms.: detección de modelos en Docker y chat con ellos.
  - **Detección**: contenedores cuya imagen es `ollama/*` con un puerto publicado → `GET /api/tags` del contenedor; además Docker Model Runner (`localhost:12434/engines/v1/models`, API compatible con OpenAI) cuando esté activado.
  - **Selector de modelo** junto al campo de mensaje (desplegable con el nombre del modelo, el origen y el tamaño).
  - **Streaming de la respuesta**: el backend hace la petición HTTP y reenvía los tokens por `Channel<T>` (la interfaz no sale a la red y la CSP se mantiene estricta).
  - Historial de conversaciones en local. Sin claves de API: solo modelos locales en Docker.

---

## 7. Riesgos conocidos

| Riesgo | Mitigación |
|---|---|
| Rust no instalado | Instalar `rustup` (toolchain `stable-x86_64-pc-windows-msvc`) antes de la Fase 2. MSVC ya está presente. |
| Docker Engine 29 con API reciente | bollard negocia versión; se probará en Fase 2 contra el Engine real. |
| Engine en WSL sin Docker Desktop (sin named pipe) | Ajuste de endpoint TCP en Ajustes; el diagnóstico lo indica. |
| Modo "Windows containers" de Docker Desktop | Se muestra el `OSType` en el dashboard; las funciones son las mismas vía API. |
| Coste de las estadísticas con muchos contenedores | Agregado único en backend, cadencia de 2 s, solo con suscriptor; límite configurable. |
| Ventana sin decoraciones nativas (snap layouts de Win11) | Validar en Fase 2; si se degrada la experiencia, usar `decorations: true` con barra superpuesta. |
