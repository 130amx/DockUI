import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as D from "@radix-ui/react-dialog";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate } from "react-router";
import {
  BookOpen,
  CalendarDays,
  ChevronLeft,
  ChevronsDownUp,
  ExternalLink,
  FilePlus2,
  FileText,
  FolderTree,
  Home,
  LayoutTemplate,
  MessagesSquare,
  RefreshCw,
  Search,
  Settings,
  Star,
  Waypoints,
} from "lucide-react";
import { toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";
import { nodexPath } from "../base";
import { TOGGLE_MODE_EVENT } from "../events";
import { noteHref, useFavorites } from "../hooks";
import { parent } from "../paths";
import { useNodexUi } from "../store";

interface Command {
  id: string;
  label: string;
  icon: ReactNode;
  shortcut?: string;
  /** Devuelve "templates" para pasar a la lista de plantillas. */
  run: () => void | "templates" | Promise<void>;
}

/** Paleta de comandos (Ctrl+P): todas las acciones de NodeX en un sitio. */
export function CommandPalette() {
  const open = useNodexUi((s) => s.palette);
  const setOpen = useNodexUi((s) => s.setPalette);
  return (
    <D.Root open={open} onOpenChange={setOpen}>
      <D.Portal>
        <D.Overlay className="fixed inset-0 z-40 bg-overlay animate-[fade-in_120ms_ease-out]" />
        <D.Content
          aria-describedby={undefined}
          className="fixed top-[12vh] left-1/2 z-50 flex max-h-[70vh] w-[min(560px,92vw)] -translate-x-1/2 flex-col overflow-hidden rounded-xl border border-line bg-surface shadow-2xl animate-[fade-in_120ms_ease-out]"
        >
          <D.Title className="sr-only">Comandos de NodeX</D.Title>
          {open && <PaletteBody onClose={() => setOpen(false)} />}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}

function PaletteBody({ onClose }: { onClose: () => void }) {
  const navigate = useNavigate();
  const { pathname, search } = useLocation();
  const qc = useQueryClient();
  const ui = useNodexUi();
  const favorites = useFavorites();
  const [page, setPage] = useState<"commands" | "templates">("commands");
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const list = useRef<HTMLUListElement>(null);

  const notePath = pathname.endsWith("/note") ? new URLSearchParams(search).get("path") : null;
  const here = notePath ? parent(notePath) : "";

  const openNote = (p: string) => navigate(noteHref(p));
  const fail = (what: string) => (e: unknown) => toast.error(what, (e as Error).message);

  const commands = useMemo<Command[]>(() => {
    const c: Command[] = [
      {
        id: "new",
        label: "Nueva nota",
        icon: <FilePlus2 size={15} />,
        run: () => nodexApi.createNote(here).then(openNote, fail("No se pudo crear la nota")),
      },
      { id: "template", label: "Nueva nota desde plantilla…", icon: <LayoutTemplate size={15} />, run: () => "templates" },
      {
        id: "daily",
        label: "Abrir la nota diaria de hoy",
        icon: <CalendarDays size={15} />,
        run: () => nodexApi.dailyNote().then(openNote, fail("No se pudo abrir la nota diaria")),
      },
      { id: "search", label: "Buscar en las notas", icon: <Search size={15} />, shortcut: "Ctrl K", run: () => ui.openSearch() },
      { id: "home", label: "Ir a Inicio", icon: <Home size={15} />, run: () => navigate(nodexPath()) },
      { id: "graph", label: "Abrir el grafo", icon: <Waypoints size={15} />, run: () => navigate(nodexPath("graph")) },
      { id: "chats", label: "Abrir Chats", icon: <MessagesSquare size={15} />, run: () => navigate(nodexPath("chats")) },
      { id: "settings", label: "Abrir los ajustes de NodeX", icon: <Settings size={15} />, run: () => navigate(nodexPath("settings")) },
      {
        id: "explorer",
        label: ui.explorerOpen ? "Ocultar el explorador" : "Mostrar el explorador",
        icon: <FolderTree size={15} />,
        run: () => ui.toggleExplorer(),
      },
      { id: "collapse", label: "Contraer todas las carpetas", icon: <ChevronsDownUp size={15} />, run: () => ui.collapseAll() },
      {
        id: "sync",
        label: "Sincronizar los chats de Claude Code",
        icon: <RefreshCw size={15} />,
        run: () =>
          nodexApi.syncClaudeCode().then((r) => {
            toast.success("Claude Code sincronizado", `${r.created} nuevas · ${r.updated} actualizadas`);
            void qc.invalidateQueries({ queryKey: nk.all });
          }, fail("No se pudo sincronizar")),
      },
    ];
    if (notePath) {
      const fav = favorites.has(notePath);
      c.splice(
        3,
        0,
        {
          id: "mode",
          label: "Cambiar entre editar y leer",
          icon: <BookOpen size={15} />,
          shortcut: "Ctrl E",
          run: () => void window.dispatchEvent(new Event(TOGGLE_MODE_EVENT)),
        },
        {
          id: "fav",
          label: fav ? "Quitar la nota de favoritos" : "Añadir la nota a favoritos",
          icon: <Star size={15} />,
          run: () =>
            nodexApi.setFavorite(notePath, !fav).then(() => void qc.invalidateQueries({ queryKey: nk.favorites }), fail("No se pudo cambiar")),
        },
        {
          id: "reveal",
          label: "Mostrar la nota en el Explorador de Windows",
          icon: <ExternalLink size={15} />,
          run: () => nodexApi.reveal(notePath).catch(fail("No se pudo abrir el Explorador")),
        },
      );
    }
    return c;
  }, [notePath, here, ui.explorerOpen, favorites]); // eslint-disable-line react-hooks/exhaustive-deps

  const templates = useQuery({ queryKey: nk.templates, queryFn: nodexApi.templates, enabled: page === "templates" });

  type Row = { key: string; label: string; icon: ReactNode; shortcut?: string; run: () => void };
  const rows = useMemo<Row[]>(() => {
    if (page === "templates") {
      return (templates.data ?? [])
        .filter((t) => fuzzy(t.name, q) !== null)
        .map((t) => ({
          key: t.path,
          label: t.name,
          icon: <FileText size={15} />,
          run: () => {
            onClose();
            void nodexApi.createFromTemplate(here, null, t.path).then(openNote, fail("No se pudo crear la nota"));
          },
        }));
    }
    return commands
      .map((c) => ({ c, s: fuzzy(c.label, q) }))
      .filter((x) => x.s !== null)
      .sort((a, b) => a.s! - b.s!)
      .map(({ c }) => ({
        key: c.id,
        label: c.label,
        icon: c.icon,
        shortcut: c.shortcut,
        run: () => {
          const r = c.run();
          if (r === "templates") {
            setPage("templates");
            setQ("");
            return;
          }
          onClose();
        },
      }));
  }, [page, q, commands, templates.data]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => setActive(0), [q, page]);
  useEffect(() => {
    list.current?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <>
      <label className="flex items-center gap-3 border-b border-line px-4 py-3">
        {page === "templates" ? (
          <button onClick={() => setPage("commands")} aria-label="Volver a los comandos" className="text-fg-faint hover:text-fg">
            <ChevronLeft size={16} />
          </button>
        ) : (
          <span className="font-mono text-sm text-fg-faint">&gt;</span>
        )}
        <input
          autoFocus
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, rows.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              rows[active]?.run();
            } else if (e.key === "Backspace" && !q && page === "templates") {
              setPage("commands");
            }
          }}
          placeholder={page === "templates" ? "Elige una plantilla…" : "Escribe un comando…"}
          className="min-w-0 flex-1 bg-transparent text-[15px] text-fg outline-none placeholder:text-fg-faint"
        />
      </label>
      <ul ref={list} className="min-h-0 flex-1 overflow-y-auto py-1.5">
        {rows.map((r, i) => (
          <li key={r.key}>
            <button
              data-i={i}
              onMouseMove={() => setActive(i)}
              onClick={r.run}
              className={cn("flex w-full items-center gap-3 px-4 py-2 text-left text-sm", i === active ? "bg-surface-hover text-fg" : "text-fg-muted")}
            >
              <span className="shrink-0 text-fg-faint">{r.icon}</span>
              <span className="min-w-0 flex-1 truncate">{r.label}</span>
              {r.shortcut && <kbd className="rounded border border-line px-1.5 font-mono text-2xs text-fg-faint">{r.shortcut}</kbd>}
            </button>
          </li>
        ))}
        {page === "templates" && templates.data?.length === 0 && (
          <li className="px-4 py-6 text-center text-xs leading-relaxed text-fg-faint">
            No hay plantillas. Crea notas en la carpeta de plantillas (Ajustes de NodeX) y usa variables como {"{{title}}"} o {"{{date}}"}.
          </li>
        )}
        {page === "commands" && rows.length === 0 && <li className="px-4 py-6 text-center text-sm text-fg-faint">Ningún comando coincide</li>}
      </ul>
    </>
  );
}

/** Coincidencia aproximada: las letras de `q` en orden. Menor = mejor; null = no coincide. */
function fuzzy(text: string, q: string): number | null {
  const t = text.toLocaleLowerCase();
  const n = q.trim().toLocaleLowerCase();
  if (!n) return 0;
  const direct = t.indexOf(n);
  if (direct >= 0) return direct;
  let pos = -1;
  let gaps = 0;
  for (const ch of n) {
    if (ch === " ") continue;
    const next = t.indexOf(ch, pos + 1);
    if (next < 0) return null;
    gaps += next - pos - 1;
    pos = next;
  }
  return 100 + gaps;
}
