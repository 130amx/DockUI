# NodeX v2 — App propia, conectada con DockUI y con Claude

> Sustituye el enfoque de la sección 0 de [ARCHITECTURE.md](ARCHITECTURE.md)
> ("NodeX es una extensión de DockUI"). El resto de ese documento (diseño,
> guardado fiable, índice, editor, grafo, seguridad) sigue vigente.

## 1. Qué cambia

| Antes (Fase 2) | Ahora |
| --- | --- |
| NodeX vive dentro de DockUI | **NodeX es una app de escritorio propia** (`NodeX.exe`, instalador propio) |
| Solo DockUI abre el vault | NodeX, DockUI y Claude abren **el mismo vault** a la vez |
| — | Apartado **NodeX en DockUI** con vista completa (explorar, leer, editar, buscar) |
| — | Sección **Chats**: `DockUI` (Chat con Ollama) y `Claude` (Claude Code + claude.ai) |
| — | **Conexión con Claude**: servidor MCP + consulta automática antes de cada respuesta |

Lo ya hecho en la Fase 2 (vault, árbol, crear/renombrar/mover/borrar,
favoritos, Inicio) **no se tira**: se mueve a un núcleo compartido.

## 2. Arquitectura

```
                    ┌──────────────────────────┐
                    │  Vault (carpeta .md)     │  ← la verdad
                    │  .nodex/index.db (cache) │
                    └────────────┬─────────────┘
                                 │ lee/escribe
                    ┌────────────┴─────────────┐
                    │  nodex-core (crate Rust) │  vault, índice, chats, búsqueda
                    └───┬──────────┬───────────┬┘
          ┌─────────────┘          │           └──────────────┐
   ┌──────┴──────┐        ┌────────┴───────┐        ┌─────────┴─────────┐
   │ NodeX app   │        │ DockUI         │        │ nodex-mcp (CLI)   │
   │ (Tauri)     │        │ apartado NodeX │        │ · servidor MCP    │
   └─────────────┘        └────────────────┘        │ · hook de Claude  │
                                                     └───────────────────┘
          UI compartida: packages/nodex-ui (React)
```

- **Repositorio**: monorepo con un *workspace* de Cargo y de npm.
  ```
  DockUI/
  ├─ src-tauri/            DockUI (usa nodex-core)
  ├─ src/                  DockUI frontend (usa nodex-ui)
  ├─ nodex/
  │  ├─ core/              crate nodex-core
  │  ├─ app/               NodeX: src-tauri + src (usa nodex-core y nodex-ui)
  │  ├─ mcp/               binario nodex-mcp
  │  └─ ui/                paquete nodex-ui (componentes React)
  ```
  Al publicar en GitHub se puede separar en dos repos sin reescribir nada.
- **Vault común**: la ruta se guarda en `%APPDATA%\NodeX\config.json`, que leen
  las tres piezas. Cambiarlo en una se ve en las demás.
- **Varias apps a la vez**: los archivos son la verdad y se escriben de forma
  atómica; cada app vigila la carpeta (`notify`) y se refresca sola. El índice
  SQLite usa WAL, que admite varios procesos.
- **DockUI sin NodeX instalado**: el apartado funciona igual (usa el núcleo
  directamente) y ofrece "Abrir en NodeX" solo si la app está instalada.

## 3. Chats

Se guardan como notas Markdown normales, así se buscan, se enlazan y Claude
los puede leer:

```
Chats/
├─ DockUI/
│  └─ 2026-12-12 Cómo configurar nginx.md
└─ Claude/
   ├─ Claude Code/
   │  └─ DockUI/2026-12-11 NodeX fase 2.md      ← una carpeta por proyecto
   └─ claude.ai/
      └─ 2026-11-03 Ideas para el TFG.md
```

Cada nota lleva cabecera (`fuente`, `id`, `modelo`, `proyecto`, fechas) para
poder actualizarla sin duplicar.

- **DockUI**: cada conversación del Chat se guarda al terminar cada respuesta
  (activable en Ajustes). Las ya existentes se pueden importar con un botón.
- **Claude Code**: se leen los `.jsonl` de `%USERPROFILE%\.claude\projects`.
  Sincronización incremental (solo lo nuevo, por id de sesión y fecha) al abrir
  NodeX y con un botón "Sincronizar". Se guardan tus mensajes y mis respuestas
  en texto; los resultados de herramientas se resumen en una línea para no
  llenar el vault de ruido.
- **claude.ai / app de Claude**: sus chats no están en tu PC. Se importan desde
  el ZIP de exportación de claude.ai (Ajustes → Privacidad → Exportar datos).
  Reimportar un ZIP más nuevo actualiza sin duplicar.
- **Privacidad**: todo queda en tu PC. Puedes excluir proyectos concretos, y se
  avisa de que los chats pueden contener datos sensibles (claves que hayas
  pegado, etc.).

## 4. Conexión con Claude

1. **Servidor MCP `nodex`** (stdio), con herramientas para que yo pueda:
   `search` (texto completo), `read_note`, `list_notes`, `recent`,
   `create_note`, `append_to_note`, `list_chats`. Escribir notas solo crea o
   añade, nunca borra.
2. **Consulta automática**: un *hook* `UserPromptSubmit` de Claude Code ejecuta
   `nodex-mcp hook` con tu pregunta, busca en el índice y me pasa las 3–5 notas
   más relevantes (fragmentos cortos, con su ruta) antes de responder. Si no hay
   nada relevante, no añade nada. Tiempo máximo ~300 ms para no frenarte.
3. **Instalación con un botón** en NodeX (Ajustes → Claude): registra el MCP y
   el hook en tu configuración de usuario de Claude Code (`~/.claude.json` y
   `~/.claude/settings.json`), con copia de seguridad y botón para quitarlo.

## 5. Fases

Cada fase termina con pruebas y resumen, y espera tu validación.

| Fase | Contenido |
| --- | --- |
| **A. Separación** | Workspace, `nodex-core` (mover lo de la Fase 2 + tests), `nodex-ui`, app NodeX funcionando con explorador e inicio, apartado NodeX de DockUI usando lo mismo, config de vault común, refresco al cambiar archivos |
| **B. Editor e índice** | Editor CodeMirror con guardado automático, índice SQLite FTS5, búsqueda global, `[[wikilinks]]`, `#etiquetas`, enlaces entrantes |
| **C. Chats** | Sección Chats con DockUI y Claude; guardado del Chat de DockUI; sincronización de Claude Code; importación del ZIP de claude.ai |
| **D. Claude** | `nodex-mcp` (servidor + hook), instalación/desinstalación desde NodeX, prueba real conmigo en Claude Code |
| **E. Resto** | Grafo, plantillas, paleta de comandos, ajustes, instaladores de NodeX y DockUI |

## 6. Riesgos

- **Formato de los `.jsonl` de Claude Code**: no es una API pública y puede
  cambiar. El importador ignora lo que no entiende y nunca falla en bloque.
- **Hook lento o roto**: si falla o tarda, no bloquea tu pregunta (sale sin
  añadir contexto).
- **Dos apps escribiendo la misma nota**: el editor detecta el cambio externo y
  pregunta antes de sobrescribir.
- **Tamaño**: con muchos chats el vault crece; el índice lo aguanta, y la
  sincronización se puede limitar por fecha o proyecto.
