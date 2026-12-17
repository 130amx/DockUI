# NodeX — Fase 1: Arquitectura y planificación

> **Connect your knowledge.**

Documento de referencia para todas las fases de NodeX. Cualquier decisión que cambie lo que aquí se describe debe actualizar este archivo.

---

> **Revisado:** NodeX pasa a ser una app propia conectada con DockUI y con Claude. Ver [PLAN-v2.md](PLAN-v2.md).

## 0. Enfoque: NodeX es una extensión de DockUI

NodeX es el **espacio de conocimiento de DockUI**: notas en Markdown, enlaces entre notas y un grafo, con integración directa con los recursos Docker. Se activa en **Ajustes → Extensiones**, igual que Hugging Face.

**Por qué integrado y no como app aparte** (decidido el 11-12-2026):

- **Su diferencia es Docker.** Como app de notas genérica competiría con Obsidian, Notion o Logseq. Como "la documentación de tu infraestructura, conectada a tus contenedores", tiene identidad propia.
- **La integración es directa.** Una nota puede mostrar el estado real de su contenedor; la ficha de un contenedor puede mostrar sus notas; el grafo puede mezclar notas y recursos Docker. No hace falta ningún protocolo entre programas.
- **Hay un solo producto que mantener:** un instalador, una versión y un repositorio. DockUI es la base y lo demás son extensiones (Hugging Face, MCP, NodeX).

**Lo que se mantiene de la filosofía "independiente":**

- **Las notas son del usuario.** Son archivos `.md` en una carpeta que él elige, y se pueden abrir con Obsidian, VS Code o el Bloc de notas. Desinstalar DockUI no borra nada.
- **NodeX funciona sin Docker.** Sus rutas quedan fuera de `ConnectionGate`, que hoy bloquea toda la app cuando el Engine no responde. Con Docker apagado solo se desactivan las funciones de integración.
- **El código va aislado,** en un módulo propio (`src-tauri/src/extensions/nodex/`, `src/features/nodex/`) que solo usa lo común de DockUI (diseño, IPC, errores). Si algún día conviene separarlo como app propia, es mover carpetas, no reescribir.
- **Desactivar la extensión** oculta NodeX y detiene su vigilancia de archivos. Las notas y el índice quedan intactos en disco.

---

## 1. Arquitectura

```
┌─────────────────────────────── DockUI (Tauri 2) ───────────────────────────────┐
│  Frontend (WebView2) — React 19 + TypeScript                                    │
│  ┌──────── DockUI ───────┐   ┌───────────────────── NodeX ─────────────────────┐│
│  │ Dashboard, Contenedo- │   │ Inicio · Explorer · Editor (CodeMirror 6) ·     ││
│  │ res, Chat, Imágenes…  │◄─►│ Grafo (sigma WebGL) · Etiquetas · Plantillas ·  ││
│  │ (botón "Documentación"│   │ Búsqueda                                        ││
│  │  en cada recurso)     │   └─────────────────────────────────────────────────┘│
│  └───────────────────────┘     Paleta de comandos global (Ctrl+K): Docker + notas│
│          TanStack Query (caché de lecturas) · Zustand (estado de la UI)         │
├────────────────────────────── IPC (commands + Channel) ─────────────────────────┤
│  Backend (Rust)                                                                 │
│  docker/… (existente)        extensions/nodex/                                  │
│                              ┌────────┐ ┌─────────┐ ┌────────┐ ┌──────────┐     │
│                              │ vault  │→│ indexer │←│watcher │ │ backup   │     │
│                              │(escri- │ │(enlaces,│ │(notify)│ │(zip)     │     │
│                              │ tura   │ │etiquetas│ └────────┘ └──────────┘     │
│                              │atómica)│ │ docker:)│                             │
│                              └───┬────┘ └────┬────┘                             │
│                                  │           ▼                                  │
│                                  │   SQLite + FTS5 (.nodex/index.db) — caché    │
│                                  ▼                                              │
│                Carpeta del usuario (vault): .md reales, carpetas, adjuntos      │
└─────────────────────────────────────────────────────────────────────────────────┘
```

**Principio central: los archivos son la verdad y SQLite es una caché.**

- Cada nota es un `.md` en una carpeta real. Se puede editar, sincronizar (OneDrive, Git…) o borrar fuera de DockUI.
- El índice (`.nodex/index.db`) se puede borrar en cualquier momento: se reconstruye leyendo los archivos.
- Lo que no cabe en un `.md` (favoritos, pestañas abiertas, colores del grafo) va en `.nodex/*.json`, legible y dentro del vault. Si copias la carpeta, te lo llevas todo.

---

## 2. Tecnologías y justificación

Se reutiliza todo el stack de DockUI: Tauri 2, React 19, TypeScript estricto, Vite, Tailwind v4, TanStack Query, Zustand y ts-rs. Lo nuevo es esto:

| Área | Elección | Por qué | Descartado |
|---|---|---|---|
| Editor | **CodeMirror 6** (`@codemirror/*` 6.4x) | Edita **Markdown puro**, sin conversión: lo que escribes es lo que se guarda. Es ligero (~150 kB), modular y aguanta documentos de miles de líneas. Trae autocompletado (`[[…]]`, `#…`, `/`), atajos, buscar y reemplazar y resaltado de código en +100 lenguajes. Permite una **vista previa en vivo** que oculta la sintaxis fuera de la línea del cursor. | **Monaco** (~5 MB, pensado para código), **TipTap/ProseMirror/Milkdown** (WYSIWYG: convertir a Markdown y de vuelta pierde formato y estropea archivos editados fuera) |
| Vista de lectura | **unified + remark-gfm + rehype-sanitize** | Markdown completo con tablas, tareas y notas al pie (GFM). El HTML se **sanea**: una nota descargada no puede ejecutar scripts. Los bloques de código se colorean con los mismos analizadores que el editor. | markdown-it (más difícil de extender con `[[enlaces]]` de forma segura) |
| Grafo | **sigma.js 4 + graphology + ForceAtlas2 en un Web Worker** | Dibuja con **WebGL**: decenas de miles de nodos con fluidez, frente a ~1–2 mil con Canvas/SVG. El cálculo de posiciones va en otro hilo y **se detiene al estabilizarse** (cero CPU en reposo). graphology resuelve el grafo local (vecinos a N saltos). | D3 + SVG (lento a partir de cientos de nodos), Cytoscape (Canvas), react-force-graph (three.js pesado y siempre animando) |
| Índice y búsqueda | **SQLite (rusqlite 0.44, incluido en el binario) + FTS5** | Búsqueda de texto completo en milisegundos sobre miles de notas, con ranking (BM25), sin acentos y con fragmentos resaltados. Las relaciones (enlaces, etiquetas, recursos Docker) se consultan con SQL. Un archivo, sin servidor. | Tantivy (más pesado), índice en memoria (RAM y arranque lento) |
| Parseo en el backend | **pulldown-cmark 0.13** | Extrae encabezados, enlaces, etiquetas y bloques de código ignorando correctamente lo que va dentro de código. Los `[[wikilinks]]` se reconocen con un paso propio probado con tests. | Expresiones regulares (fallan con código y casos límite) |
| Cambios externos | **notify 9** | Detecta ediciones, movimientos y borrados hechos fuera de DockUI (VS Code, Git, Explorador) y reindexa solo esos archivos. | Releer todo periódicamente (CPU) |
| Borrado | **trash 5** | Eliminar manda a la **Papelera de Windows**: se puede recuperar. | Borrado permanente |
| Copias | **zip 9** | Instantáneas `.zip` del vault con retención. Formato estándar, se abre sin DockUI. | Formato propio |
| Paleta de comandos | **cmdk 1.1** | Búsqueda difusa accesible con teclado y sin estilos impuestos. Será **global en DockUI**: busca notas y también ejecuta acciones de Docker. | Hacerla a mano |
| Diálogos de archivo | **@tauri-apps/plugin-dialog** | Elegir la carpeta del vault, importar adjuntos. | — |

**Impacto en DockUI:**
- **Instalador:** unos +2 MB (SQLite y parsers).
- **Descarga de la app:** el editor y el grafo se cargan solo al entrar en NodeX, gracias a la carga bajo demanda de la Fase 7 de DockUI. Quien no use NodeX no descarga ese código.
- **RAM:** con la extensión desactivada no hay índice ni vigilancia de archivos, así que el consumo extra es cero.

---

## 3. Estructura de carpetas

```
src-tauri/src/extensions/nodex/
├─ mod.rs                  # estado de la extensión (vault abierto, índice, watcher); activar/desactivar
├─ vault.rs                # abrir/crear vault, rutas seguras (nunca fuera del vault)
├─ fs.rs                   # leer, escritura atómica, mover, renombrar, papelera
├─ attachments.rs          # copiar imágenes/archivos a la carpeta de adjuntos
├─ config.rs               # .nodex/*.json (favoritos, workspace, grafo)
├─ index/
│  ├─ db.rs                # esquema SQLite + migraciones
│  ├─ parse.rs             # Markdown → título, encabezados, enlaces, etiquetas, frontmatter
│  ├─ indexer.rs           # indexado inicial e incremental (por hash)
│  └─ search.rs            # FTS5, filtros, fragmentos resaltados
├─ watcher.rs              # notify + agrupación de eventos
├─ graph.rs                # nodos/aristas del grafo global y local
├─ templates.rs            # plantillas y variables
├─ backup.rs               # zip programado + retención
└─ docker_link.rs          # notas ↔ recursos Docker (frontmatter docker:)
src-tauri/src/models/nodex.rs      # tipos exportados a TS (ts-rs)
src-tauri/src/commands/nodex.rs    # frontera IPC

src/features/nodex/
├─ NodexLayout.tsx         # espacio NodeX: navegación interna, pestañas, panel de contexto
├─ home/                   # inicio: recientes, favoritos, etiquetas, estadísticas
├─ explorer/               # árbol, arrastrar y soltar, menú contextual
├─ editor/                 # CodeMirror: extensiones (wikilinks, tags, vista previa en vivo, /comandos)
├─ preview/                # vista de lectura (unified)
├─ graph/                  # sigma + worker de layout + panel de ajustes
├─ tags/ templates/ search/
└─ settings/               # tarjeta de NodeX dentro de Ajustes
src/features/palette/      # paleta de comandos global de DockUI
```

---

## 4. Diseño

NodeX usa el **sistema de diseño de DockUI** (tokens, componentes, tipografía Geist y temas oscuro y claro), así que todo se ve como un mismo producto. Su identidad propia está en el contenido, no en el marco.

### 4.1 Identidad

- **Nombre:** NodeX. **Eslogan:** Connect your knowledge.
- **Icono:** una "X" formada por dos aristas que se cruzan en un nodo central, con nodos en los extremos. Aparece en la barra lateral, en Ajustes → Extensiones y en las notas vinculadas a recursos Docker.
- **Color del conocimiento:** el acento de la interfaz sigue siendo el violeta de DockUI. Enlaces, etiquetas y grafo usan un **verde azulado** (`#5eead4` en oscuro, `#0f766e` en claro), así se distingue lo que es conocimiento de lo que es operación.

### 4.2 Tokens nuevos

| Token | Oscuro | Claro |
|---|---|---|
| `--link` (enlace interno) | `#5eead4` | `#0f766e` |
| `--link-broken` | `#f87171` subrayado punteado | `#dc2626` subrayado punteado |
| `--tag` | fondo `#2dd4bf14`, texto `#5eead4` | fondo `#0d948814`, texto `#0f766e` |
| `--graph-1…8` | 8 colores apagados del mismo brillo para grupos | variantes más oscuras |

**En el grafo:**
- Las notas huérfanas se atenúan.
- Los enlaces rotos son nodos "fantasma" sin relleno.
- Los recursos Docker son nodos cuadrados del color de su estado (en marcha o detenido).

### 4.3 Tipografía del editor

- **Texto:** Geist 15–16 px, interlineado 1.7 y ancho máximo ~72 caracteres (configurable). **Código:** Geist Mono.
- **Encabezados:** escala de 1.25 en peso medio. El editor tiene más aire que el resto de DockUI porque es para leer y escribir.

### 4.4 Layout

En la barra lateral de DockUI aparece **un único elemento, "NodeX"**, cuando la extensión está activa. Dentro, el espacio NodeX tiene su propia navegación:

```
┌────────┬─────┬─────────────┬────────────────────────────────────┬───────────┐
│ DockUI │ ⌂   │ Explorer    │ [nota 1] [nota 2] [+]               │ Contexto  │
│ sidebar│ ⎇   │ (árbol)     │                                    │ · Índice  │
│        │ ◉   │             │  Editor / Lectura                  │ · Enlaces │
│ ·NodeX │ #   │             │                                    │   entrantes│
│        │ ▤   │             │                                    │ · Grafo   │
│        │ ⌕   │             │ palabras · creada · modif. · guardado│ · Docker  │
└────────┴─────┴─────────────┴────────────────────────────────────┴───────────┘
```

- **Barra de iconos interna:** Inicio, Explorer, Grafo, Etiquetas, Plantillas y Búsqueda. Los ajustes de NodeX están en Ajustes de DockUI.
- **Panel derecho de contexto** plegable, con tabla de contenidos, **enlaces entrantes**, grafo local en miniatura, etiquetas y el **recurso Docker vinculado** (con su estado en directo).
- **Movimiento:** 120–180 ms con `ease-out`, respetando `prefers-reduced-motion`. El grafo solo se anima mientras se estabiliza o mientras interactúas.

---

## 5. Almacenamiento

### 5.1 El vault

- **Vault:** una carpeta elegida por el usuario. Por defecto `Documentos\NodeX`, que se crea con una nota de bienvenida. Su ruta se guarda en el `settings.json` de DockUI.
- **Notas:** `nombre.md` en UTF-8. El nombre del archivo es el título.
- **Frontmatter YAML opcional.** Solo se escribe si el usuario lo usa o si lo necesita una función:
  ```yaml
  ---
  tags: [docker, produccion]
  created: 2026-12-11T18:30:00
  docker: { container: web, image: nginx:1.27, volume: web-data }
  ---
  ```
- **Adjuntos:** `attachments/` en la raíz del vault (configurable). Al pegar o arrastrar una imagen se copia allí y se inserta `![](attachments/captura-2026-12-11.png)`, Markdown estándar.
- **Configuración del vault:** `.nodex/` (oculta), con `workspace.json` (pestañas y paneles), `favorites.json`, `graph.json` e `index.db` (caché).

### 5.2 Guardado fiable

- **Escritura atómica.** Se escribe en `nota.md.tmp`, se fuerza a disco y se renombra sobre el original. Un corte de luz deja el archivo anterior o el nuevo, nunca uno a medias.
- **Guardado automático** 600 ms después de dejar de escribir, más al cambiar de pestaña o de sección y al cerrar. El cierre de la ventana **espera** a los guardados pendientes.
- **Conflictos:** si el archivo cambió fuera mientras tenías cambios sin guardar, no se sobrescribe en silencio. Se ofrece conservar tu versión, la externa o las dos.
- Indicador discreto en la barra de estado: "Guardado" o "Guardando…".

### 5.3 Índice SQLite

```sql
notes(id, path UNIQUE, title, created, modified, size, words, hash)
headings(note_id, level, text, slug, line)
links(source_id, target_path, target_heading, line, resolved_id NULL)   -- NULL = roto
tags(note_id, tag)                                                      -- admite #anidadas/etiquetas
docker_refs(note_id, kind, name)                                        -- container|image|volume|network|compose
note_fts USING fts5(title, body, tags, code, tokenize='unicode61 remove_diacritics 2')
```

- **Indexado inicial en segundo plano,** con progreso visible. Después solo se reindexan los archivos cuyo `hash` cambia.
- **Resolución de enlaces:** primero por ruta exacta y después por nombre de archivo en cualquier carpeta. Renombrar una nota **ofrece actualizar** los enlaces que apuntan a ella.

### 5.4 Copias de seguridad

- Un `.zip` del vault cada N horas (por defecto 24) en una carpeta configurable fuera del vault, conservando las últimas N (por defecto 10).
- Se puede **crear una copia ahora** y **restaurar** una copia, que se extrae a una carpeta nueva y nunca sobrescribe el vault.

---

## 6. Editor

- **Tres modos:** Edición (Markdown con sintaxis coloreada), **Vista previa en vivo** (por defecto: oculta `**`, `#` o `[[ ]]` fuera de la línea del cursor y muestra imágenes, casillas y tablas) y Lectura (HTML renderizado). Se cambia con `Ctrl+E`.
- **Autocompletado:**
  - `[[`: notas con búsqueda difusa, más "Crear «X»".
  - `[[Nota#`: encabezados de esa nota.
  - `#`: etiquetas.
  - `/`: inserciones (tabla, código, casilla, plantilla, **recurso Docker**).
- **Enlaces:**
  - `Ctrl+clic` abre el enlace y `Ctrl+Shift+clic` lo abre en una pestaña nueva.
  - Los enlaces rotos aparecen en rojo punteado; al hacer clic se ofrece crear la nota.
- **Atajos:** negrita, cursiva, código, enlace, encabezado ±, lista o tarea, mover línea, buscar y reemplazar.
- **Barra de estado:** palabras, caracteres, tiempo de lectura, creada, modificada y estado de guardado.
- **Pestañas:** varias notas abiertas, reordenables y fijables, que se restauran al abrir la app.

---

## 7. Grafo

- **Datos:** el backend envía los nodos (notas, nodos fantasma de enlaces rotos y, opcionalmente, etiquetas y recursos Docker) y las aristas. Al editar enlaces solo se envía la diferencia.
- **Grafo global:** toda la base. **Grafo local:** la nota activa y sus vecinos con **profundidad de 1 a 5**.
- **Interacción:**
  - Zoom y desplazamiento.
  - Pasar el ratón resalta el nodo y sus vecinos.
  - Clic abre la nota (o el recurso Docker).
  - Arrastrar fija el nodo.
  - Buscar un nodo centra la vista en él.
  - Al pasar el ratón se muestra una ficha con título, etiquetas y número de enlaces.
- **Ajustes:** color por carpeta o etiqueta, tamaño según enlaces, distancia, grosor de aristas, filtro por etiquetas, mostrar u ocultar huérfanas, adjuntos y recursos Docker.
- **Rendimiento:** WebGL, layout en worker que se detiene al estabilizarse, y etiquetas de texto solo por encima de cierto zoom. Se medirá con un vault sintético de **5 000 notas**, generado en la carpeta temporal solo para el test.

---

## 8. Búsqueda, plantillas y paleta

- **Búsqueda (`Ctrl+Shift+F`):** títulos, contenido, etiquetas, nombres de archivo y bloques de código.
  - Filtros como `tag:docker`, `path:proyectos/`, `in:code` o `"frase exacta"`.
  - Fragmentos con la coincidencia resaltada y navegación con ↑/↓/Enter.
- **Paleta de comandos global de DockUI (`Ctrl+K`):** buscar notas, nueva nota, abrir el grafo y cambiar de sección o de tema. Con la integración también ejecuta acciones de Docker ("reiniciar web", "logs de ollama"). Todas las acciones se registran en un **único registro de comandos**, del que salen la paleta, los atajos y los menús, sin duplicar código.
- **Plantillas:** archivos `.md` en `Templates/` dentro del vault, editables como cualquier nota.
  - Variables: `{{title}}`, `{{date}}`, `{{time}}`, `{{cursor}}` y, en las de Docker, `{{container}}`, `{{image}}`, `{{ports}}`, `{{volumes}}`…, que se rellenan con datos reales del recurso.
  - Plantillas iniciales (se crean si el usuario lo acepta): Docker, Contenedor, Imagen, Volumen, Red, Servidor, Máquina virtual, Linux, Windows Server, Redes informáticas, Programación, Proyecto, Configuración, Comando e Incidencia técnica.

---

## 9. Integración con Docker (Fase 7)

Al ser la misma app, la integración es directa:

- **Botón "Documentación"** en contenedores, imágenes, volúmenes, redes y proyectos compose de DockUI.
  - Si ya hay una nota vinculada, la abre.
  - Si no, crea una con la plantilla correspondiente **rellenada con datos reales** (imagen, puertos, volúmenes, variables sin valores secretos, redes) y la vincula.
- **Vinculación** mediante el frontmatter `docker:`, indexado en `docker_refs`. Se puede vincular a mano escribiendo `/docker` en el editor.
- **En la nota:** el panel de contexto muestra el recurso vinculado con su estado en directo y acciones rápidas (iniciar, detener, logs).
- **En el grafo:** los recursos Docker aparecen como nodos conectados a sus notas, y los contenedores, a sus volúmenes y redes reales.
- **Guardar configuración:** "Guardar en NodeX" exporta la configuración de un contenedor (equivalente a `docker inspect`, sin secretos) como bloque de código en su nota.
- **Variables de entorno:** las que parecen secretos (`*PASSWORD*`, `*TOKEN*`, `*KEY*`, `*SECRET*`) se exportan **enmascaradas** por defecto, para cumplir el requisito de no almacenar credenciales de forma insegura.
- **Con Docker apagado,** NodeX sigue funcionando y los recursos aparecen como "no disponible".

---

## 10. Seguridad

- Las rutas de la UI se normalizan y se rechaza cualquier ruta fuera del vault (`..`, enlaces simbólicos o rutas absolutas).
- El HTML de la vista previa se sanea: sin `<script>`, `on*=` ni `javascript:`. La CSP de DockUI se mantiene. Las imágenes externas en notas son opcionales y se pueden desactivar.
- Los enlaces externos se abren en el navegador del sistema, nunca dentro de la app.
- Borrar manda a la Papelera, y las operaciones destructivas piden confirmación.

---

## 11. Plan por fases

| Fase | Entregable | Cómo se valida |
|---|---|---|
| **1** | Este documento | Tu revisión |
| **2** | Extensión NodeX en Ajustes; elemento en la barra lateral; NodeX fuera de `ConnectionGate`; elegir o crear vault; layout NodeX (navegación interna y panel de contexto); **Explorer** con árbol real (crear, renombrar, mover, borrar a la Papelera, favoritos y filtro); **Inicio** con datos reales | Abrir una carpeta con `.md` existentes; operar desde NodeX y comprobarlo en el Explorador de Windows; usar NodeX con Docker apagado |
| **3** | Editor CodeMirror, vista previa en vivo y de lectura, guardado automático atómico, adjuntos, pestañas básicas, índice SQLite y watcher | Escribir y cerrar sin perder nada; editar en el Bloc de notas y verlo actualizado; matar el proceso mientras guarda |
| **4** | `[[enlaces]]` con autocompletado, encabezados, enlaces rotos, enlaces entrantes, etiquetas y renombrado con actualización de enlaces | Tests de parseo y resolución, más una prueba en un vault real |
| **5** | Grafo global y local, filtros, personalización y rendimiento | 5 000 notas sintéticas: fluido y sin CPU en reposo |
| **6** | Búsqueda global, plantillas, paleta de comandos global, pestañas completas y atajos | Búsqueda en menos de 50 ms con 5 000 notas |
| **7** | Integración con Docker: botón Documentación, plantillas rellenadas, vinculación, estado en directo, recursos en el grafo y guardar configuración | Documentar un contenedor real (ollama) desde DockUI y navegar entre nota y contenedor |
| **8** | Revisión, rendimiento, persistencia y copias; DockUI 1.1.0 con NodeX e instalador NSIS | Instalación limpia y vault conservado al actualizar |

Al final de cada fase: resumen, archivos, pruebas y problemas pendientes, **y no avanzo sin tu validación**.

---

## 12. Riesgos

| Riesgo | Mitigación |
|---|---|
| Vista previa en vivo compleja (tablas, imágenes en CodeMirror) | Se construye por partes con decoraciones. Si una parte no queda bien, se mantiene en Edición o Lectura en lugar de entregarla a medias. |
| Vaults grandes (10 000+ notas) | Indexado incremental por hash, índice en disco y grafo en WebGL con layout en worker. |
| Ediciones externas simultáneas | Watcher con detección de conflictos; nunca se sobrescribe en silencio. |
| OneDrive o Dropbox (archivos bloqueados o temporales) | Reintentos en la escritura atómica; se ignoran `*.tmp` y los archivos ocultos del proveedor. |
| DockUI crece demasiado | Todo NodeX se carga bajo demanda y su backend solo arranca con la extensión activada. Se medirá el arranque y la RAM antes y después. |
| Perder trabajo al hacer cambios grandes | Antes de la Fase 2, convertir la carpeta en un repositorio git (lo necesitarás igualmente para GitHub). |
