import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate } from "react-router";
import { AlertTriangle, BookOpen, Check, ExternalLink, FileX, Link2, Loader2, Pencil, Star } from "lucide-react";
import { Button, EmptyState, IconButton, Skeleton } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import { NodexError, nk, nodexApi } from "./api";
import { nodexPath } from "./base";
import { MarkdownEditor } from "./editor/MarkdownEditor";
import { MarkdownPreview } from "./editor/MarkdownPreview";
import { TOGGLE_MODE_EVENT } from "./events";
import { noteHref, useFavorites, useNodexActions, useNote, useVaultTree } from "./hooks";
import type { NoteContent, TreeEntry } from "./types";

const dateFmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const SAVE_DELAY = 700;

type Mode = "edit" | "read";
type SaveState = "saved" | "dirty" | "saving" | "conflict" | "error";

/** Los chats importados se regeneran al sincronizar: se abren para leer. */
const isChat = (path: string) => path.startsWith("Chats/");

/** Nota abierta: editor con guardado automático o lectura, y enlaces entrantes. */
export function NoteView() {
  const { search } = useLocation();
  const path = new URLSearchParams(search).get("path");
  const note = useNote(path);
  const navigate = useNavigate();

  if (!path) return null;
  if (note.isPending) {
    return (
      <div className="mx-auto max-w-3xl space-y-3 px-10 py-10">
        <Skeleton className="h-8 w-1/2" />
        <Skeleton className="h-4 w-full" />
        <Skeleton className="h-4 w-5/6" />
      </div>
    );
  }
  if (note.error || !note.data) {
    return (
      <EmptyState
        className="h-full"
        icon={<FileX size={18} />}
        title="No se pudo abrir la nota"
        description={note.error?.message ?? "La nota ya no existe."}
        action={<Button onClick={() => navigate(nodexPath())}>Ir al inicio</Button>}
      />
    );
  }
  // Un editor por nota: al cambiar de nota se empieza de cero.
  return <OpenNote key={path} disk={note.data} />;
}

function OpenNote({ disk }: { disk: NoteContent }) {
  const path = disk.path;
  const qc = useQueryClient();
  const favorites = useFavorites();
  const actions = useNodexActions();
  const tree = useVaultTree();
  const fresh = useRef(Date.now() - disk.created < 5_000 && !disk.content);
  const [mode, setMode] = useState<Mode>(isChat(path) ? "read" : "edit");
  const [draft, setDraft] = useState(disk.content);
  const [state, setState] = useState<SaveState>("saved");
  const [error, setError] = useState<string | null>(null);

  // Lo último que sabemos que hay en disco, y el borrador actual (para los callbacks).
  const saved = useRef({ content: disk.content, modified: disk.modified });
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const timer = useRef<number | undefined>(undefined);
  const inFlight = useRef(false);

  const save = useCallback(
    async (force = false) => {
      window.clearTimeout(timer.current);
      const content = draftRef.current;
      if (content === saved.current.content && !force) {
        setState("saved");
        return;
      }
      if (inFlight.current) {
        timer.current = window.setTimeout(() => void save(force), 200);
        return;
      }
      inFlight.current = true;
      setState("saving");
      try {
        const res = await nodexApi.saveNote(path, content, force ? undefined : saved.current.modified);
        saved.current = { content, modified: res.modified };
        qc.setQueryData(nk.note(path), res);
        setError(null);
        setState(draftRef.current === content ? "saved" : "dirty");
        if (draftRef.current !== content) timer.current = window.setTimeout(() => void save(), SAVE_DELAY);
      } catch (e) {
        if (e instanceof NodexError && e.kind === "conflict") setState("conflict");
        else {
          setError((e as Error).message);
          setState("error");
        }
      } finally {
        inFlight.current = false;
      }
    },
    [path, qc],
  );

  const onChange = (v: string) => {
    setDraft(v);
    if (state === "conflict") return;
    if (v === saved.current.content) {
      window.clearTimeout(timer.current);
      setState("saved");
      return;
    }
    setState("dirty");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void save(), SAVE_DELAY);
  };

  // Cambios en disco hechos por otro (NodeX en otra ventana, Dockly, Claude, un editor externo).
  useEffect(() => {
    if (disk.modified === saved.current.modified) return;
    if (disk.content === saved.current.content) {
      saved.current.modified = disk.modified;
      return;
    }
    if (draftRef.current === saved.current.content) {
      saved.current = { content: disk.content, modified: disk.modified };
      setDraft(disk.content);
      setState("saved");
    } else {
      setState("conflict");
    }
  }, [disk.content, disk.modified]);

  // Al salir de la nota o cerrar la ventana, se guarda lo pendiente.
  useEffect(() => {
    const flush = () => {
      if (draftRef.current !== saved.current.content) void save();
    };
    window.addEventListener("beforeunload", flush);
    return () => {
      window.removeEventListener("beforeunload", flush);
      window.clearTimeout(timer.current);
      flush();
    };
  }, [save]);

  const useDisk = () => {
    saved.current = { content: disk.content, modified: disk.modified };
    setDraft(disk.content);
    setState("saved");
    void qc.invalidateQueries({ queryKey: nk.note(path) });
  };

  const onKey = (e: KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey)) return false;
    const k = e.key.toLowerCase();
    if (k === "s") {
      e.preventDefault();
      void save();
      return true;
    }
    if (k === "e") {
      e.preventDefault();
      setMode((m) => (m === "edit" ? "read" : "edit"));
      return true;
    }
    return false;
  };

  // Ctrl+E también en modo lectura, y desde la paleta de comandos.
  useEffect(() => {
    const toggle = () => setMode((m) => (m === "edit" ? "read" : "edit"));
    const h = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "e") {
        e.preventDefault();
        toggle();
      }
    };
    window.addEventListener("keydown", h);
    window.addEventListener(TOGGLE_MODE_EVENT, toggle);
    return () => {
      window.removeEventListener("keydown", h);
      window.removeEventListener(TOGGLE_MODE_EVENT, toggle);
    };
  }, []);

  const notes = useMemo(() => flattenNotes(tree.data), [tree.data]);
  const notesRef = useRef(notes);
  notesRef.current = notes;

  const fav = favorites.has(path);
  const crumbs = path.split("/").slice(0, -1);
  const words = draft.trim() ? draft.trim().split(/\s+/).length : 0;

  return (
    <article className="mx-auto flex min-h-full max-w-3xl flex-col px-10 pt-6 pb-6">
      <header className="mb-5">
        <div className="flex items-center gap-1.5">
          <p className="min-w-0 flex-1 truncate text-2xs text-fg-faint">{crumbs.length ? crumbs.join(" / ") : "Raíz del vault"}</p>
          <SaveBadge state={state} error={error} />
          <IconButton
            label={mode === "edit" ? "Leer (Ctrl+E)" : "Editar (Ctrl+E)"}
            onClick={() => setMode(mode === "edit" ? "read" : "edit")}
          >
            {mode === "edit" ? <BookOpen size={14} /> : <Pencil size={14} />}
          </IconButton>
          <IconButton label={fav ? "Quitar de favoritos" : "Añadir a favoritos"} onClick={() => actions.favorite.mutate({ path, on: !fav })}>
            <Star size={14} className={cn(fav && "fill-current text-knowledge")} />
          </IconButton>
          <IconButton label="Mostrar en el Explorador" onClick={() => void actions.reveal(path)}>
            <ExternalLink size={14} />
          </IconButton>
        </div>
        <h1 className="mt-1 text-2xl font-semibold tracking-tight text-fg">{disk.title}</h1>
      </header>

      {state === "conflict" && (
        <div className="mb-4 flex flex-wrap items-center gap-3 rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-fg">
          <AlertTriangle size={14} className="shrink-0 text-warning" />
          <span className="min-w-0 flex-1">Esta nota ha cambiado fuera de aquí mientras la editabas.</span>
          <Button size="sm" variant="ghost" onClick={useDisk}>
            Usar la del disco
          </Button>
          <Button size="sm" onClick={() => void save(true)}>
            Guardar la mía
          </Button>
        </div>
      )}
      {mode === "edit" && isChat(path) && (
        <p className="mb-4 rounded-lg bg-subtle px-3 py-2 text-xs text-fg-muted">
          Este chat se regenera al sincronizar y los cambios se perderían. Para anotar algo, mejor en otra nota que lo enlace.
        </p>
      )}

      <div className="flex-1">
        {mode === "edit" ? (
          <MarkdownEditor value={draft} onChange={onChange} notes={() => notesRef.current} autoFocus={fresh.current} onKey={onKey} />
        ) : draft.trim() ? (
          <MarkdownPreview path={path} content={draft} />
        ) : (
          <p className="text-sm text-fg-faint">Nota vacía. Pulsa Ctrl+E para escribir.</p>
        )}
      </div>

      <Backlinks path={path} />

      <footer className="mt-6 flex flex-wrap gap-x-4 gap-y-1 border-t border-line pt-3 text-2xs text-fg-faint">
        <span>{words} palabras</span>
        <span>{formatBytes(new Blob([draft]).size)}</span>
        {disk.created > 0 && <span>Creada {dateFmt.format(disk.created)}</span>}
        <span>Modificada {dateFmt.format(disk.modified)}</span>
      </footer>
    </article>
  );
}

function SaveBadge({ state, error }: { state: SaveState; error: string | null }) {
  const map: Record<SaveState, { icon: React.ReactNode; text: string; cls: string }> = {
    saved: { icon: <Check size={11} />, text: "Guardado", cls: "text-fg-faint" },
    dirty: { icon: <span className="size-1.5 rounded-full bg-fg-faint" />, text: "Sin guardar", cls: "text-fg-faint" },
    saving: { icon: <Loader2 size={11} className="animate-spin" />, text: "Guardando…", cls: "text-fg-faint" },
    conflict: { icon: <AlertTriangle size={11} />, text: "Conflicto", cls: "text-warning" },
    error: { icon: <AlertTriangle size={11} />, text: "No se pudo guardar", cls: "text-danger" },
  };
  const m = map[state];
  return (
    <span className={cn("mr-1 flex items-center gap-1 text-2xs", m.cls)} title={error ?? undefined}>
      {m.icon}
      {m.text}
    </span>
  );
}

function Backlinks({ path }: { path: string }) {
  const navigate = useNavigate();
  const q = useQuery({ queryKey: nk.backlinks(path), queryFn: () => nodexApi.backlinks(path), staleTime: 5_000 });
  const list = q.data ?? [];
  if (list.length === 0) return null;
  return (
    <section className="mt-10">
      <h2 className="mb-2 flex items-center gap-1.5 text-xs font-medium text-fg-muted">
        <Link2 size={13} /> Enlaces entrantes <span className="text-fg-faint tabular">{list.length}</span>
      </h2>
      <ul className="space-y-1">
        {list.map((b) => (
          <li key={b.path}>
            <button
              onClick={() => navigate(noteHref(b.path))}
              className="w-full rounded-md px-2.5 py-1.5 text-left transition-colors hover:bg-surface-hover"
            >
              <span className="block truncate text-sm text-fg">{b.title}</span>
              <span className="block truncate text-2xs text-fg-faint">{b.context}</span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function flattenNotes(tree?: TreeEntry[]): { name: string; path: string }[] {
  const out: { name: string; path: string }[] = [];
  const walk = (es: TreeEntry[]) =>
    es.forEach((e) => {
      if (e.kind === "folder") walk(e.children);
      else if (e.kind === "note") out.push({ name: e.name, path: e.path });
    });
  walk(tree ?? []);
  return out;
}
