import { useEffect, useMemo, useRef, useState } from "react";
import * as D from "@radix-ui/react-dialog";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { FileText, MessagesSquare, Search } from "lucide-react";
import { Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";
import { noteHref, useVaultTree } from "../hooks";
import { useNodexUi } from "../store";
import type { SearchHit, TreeEntry } from "../types";

interface Item {
  path: string;
  title: string;
  /** Carpeta (por nombre) o fragmento (por contenido). */
  detail: string;
  chat: boolean;
  kind: "name" | "text";
}

/** Búsqueda global (Ctrl+K): primero por nombre, luego dentro de las notas. */
export function SearchDialog() {
  const { open, query: initial } = useNodexUi((s) => s.search);
  const close = useNodexUi((s) => s.closeSearch);
  return (
    <D.Root open={open} onOpenChange={(o) => !o && close()}>
      <D.Portal>
        <D.Overlay className="fixed inset-0 z-40 bg-overlay animate-[fade-in_120ms_ease-out]" />
        <D.Content
          aria-describedby={undefined}
          className="fixed top-[12vh] left-1/2 z-50 flex max-h-[70vh] w-[min(640px,92vw)] -translate-x-1/2 flex-col overflow-hidden rounded-xl border border-line bg-surface shadow-2xl animate-[fade-in_120ms_ease-out]"
        >
          <D.Title className="sr-only">Buscar en NodeX</D.Title>
          {open && <SearchBody initial={initial} onClose={close} />}
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}

function SearchBody({ initial, onClose }: { initial: string; onClose: () => void }) {
  const navigate = useNavigate();
  const [q, setQ] = useState(initial);
  const [debounced, setDebounced] = useState(initial);
  const [active, setActive] = useState(0);
  const tree = useVaultTree();
  const list = useRef<HTMLUListElement>(null);

  useEffect(() => {
    const t = window.setTimeout(() => setDebounced(q.trim()), 140);
    return () => window.clearTimeout(t);
  }, [q]);

  const text = useQuery({
    queryKey: nk.search(debounced),
    queryFn: () => nodexApi.search(debounced, 30),
    enabled: debounced.length >= 2,
    staleTime: 10_000,
    placeholderData: (prev) => prev,
  });

  const items = useMemo<Item[]>(() => {
    const needle = q.trim().toLocaleLowerCase();
    if (!needle) return recentNotes(tree.data);
    const byName = notesOf(tree.data)
      .filter((n) => n.name.toLocaleLowerCase().includes(needle))
      .sort((a, b) => score(a.name, needle) - score(b.name, needle))
      .slice(0, 6)
      .map<Item>((n) => ({ path: n.path, title: n.name, detail: folder(n.path), chat: n.path.startsWith("Chats/"), kind: "name" }));
    const seen = new Set(byName.map((i) => i.path));
    const byText = (debounced.length >= 2 ? (text.data ?? []) : [])
      .filter((h: SearchHit) => !seen.has(h.path))
      .map<Item>((h) => ({ path: h.path, title: h.title, detail: h.snippet, chat: !!h.source, kind: "text" }));
    return [...byName, ...byText];
  }, [q, debounced, tree.data, text.data]);

  useEffect(() => setActive(0), [debounced]);
  useEffect(() => {
    list.current?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const open = (i: Item | undefined) => {
    if (!i) return;
    onClose();
    navigate(noteHref(i.path));
  };

  const firstText = items.findIndex((i) => i.kind === "text");

  return (
    <>
      <label className="flex items-center gap-3 border-b border-line px-4 py-3">
        <Search size={16} className="shrink-0 text-fg-faint" />
        <input
          autoFocus
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, items.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              open(items[active]);
            }
          }}
          placeholder="Buscar notas y chats…"
          className="min-w-0 flex-1 bg-transparent text-[15px] text-fg outline-none placeholder:text-fg-faint"
        />
        {text.isFetching && <Spinner />}
      </label>

      <ul ref={list} className="min-h-0 flex-1 overflow-y-auto py-1.5">
        {!q.trim() && items.length > 0 && <Heading>Recientes</Heading>}
        {items.map((it, i) => (
          <li key={`${it.kind}:${it.path}`}>
            {i === firstText && <Heading>En el contenido</Heading>}
            <button
              data-i={i}
              onMouseMove={() => setActive(i)}
              onClick={() => open(it)}
              className={cn("flex w-full items-start gap-3 px-4 py-2 text-left", i === active && "bg-surface-hover")}
            >
              {it.chat ? (
                <MessagesSquare size={14} className="mt-0.5 shrink-0 text-fg-faint" />
              ) : (
                <FileText size={14} className="mt-0.5 shrink-0 text-fg-faint" />
              )}
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm text-fg">{it.title}</span>
                {it.detail && (
                  <span className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-fg-faint">
                    {it.kind === "text" ? <Highlighted text={it.detail} /> : it.detail}
                  </span>
                )}
              </span>
            </button>
          </li>
        ))}
        {q.trim() && items.length === 0 && !text.isFetching && (
          <li className="px-4 py-8 text-center text-sm text-fg-faint">Sin resultados para «{q.trim()}»</li>
        )}
      </ul>

      <footer className="flex gap-4 border-t border-line px-4 py-2 text-2xs text-fg-faint">
        <span>↑↓ moverse</span>
        <span>↵ abrir</span>
        <span>Esc cerrar</span>
      </footer>
    </>
  );
}

function Heading({ children }: { children: React.ReactNode }) {
  return <p className="px-4 pt-2 pb-1 text-2xs font-medium tracking-wide text-fg-faint uppercase">{children}</p>;
}

/** Fragmento con las coincidencias marcadas («así»). */
function Highlighted({ text }: { text: string }) {
  const parts = text.split(/«|»/);
  return (
    <>
      {parts.map((p, i) =>
        i % 2 === 1 ? (
          <mark key={i} className="rounded-sm bg-knowledge/20 px-0.5 text-fg">
            {p}
          </mark>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </>
  );
}

function notesOf(tree?: TreeEntry[]): TreeEntry[] {
  const out: TreeEntry[] = [];
  const walk = (es: TreeEntry[]) =>
    es.forEach((e) => {
      if (e.kind === "folder") walk(e.children);
      else if (e.kind === "note") out.push(e);
    });
  walk(tree ?? []);
  return out;
}

function recentNotes(tree?: TreeEntry[]): Item[] {
  return notesOf(tree)
    .sort((a, b) => b.modified - a.modified)
    .slice(0, 8)
    .map((n) => ({ path: n.path, title: n.name, detail: folder(n.path), chat: n.path.startsWith("Chats/"), kind: "name" }));
}

const folder = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");
/** Empieza por el texto → antes; luego por posición y longitud. */
const score = (name: string, needle: string) => {
  const i = name.toLocaleLowerCase().indexOf(needle);
  return (i === 0 ? 0 : 1000) + i * 10 + name.length;
};
