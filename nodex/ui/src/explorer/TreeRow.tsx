import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router";
import {
  ChevronRight,
  FileImage,
  FilePlus2,
  FileText,
  File as FileIcon,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderInput,
  Pencil,
  Star,
  Trash2,
  ExternalLink,
} from "lucide-react";
import { ContextMenu, type MenuItem } from "@/components/ui";
import { cn } from "@/lib/cn";
import type { TreeEntry } from "../types";
import { noteHref, useNodexActions, useOpenNotePath } from "../hooks";
import { useNodexUi } from "../store";

/** Tipo MIME propio para arrastrar elementos del árbol. */
export const DRAG_TYPE = "application/x-nodex-path";

const IMAGE = /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/i;

export function EntryIcon({ entry, open }: { entry: TreeEntry; open?: boolean }) {
  const cls = "shrink-0 text-fg-faint";
  if (entry.kind === "folder") return open ? <FolderOpen size={14} className={cls} /> : <Folder size={14} className={cls} />;
  if (entry.kind === "note") return <FileText size={14} className={cls} />;
  return IMAGE.test(entry.name) ? <FileImage size={14} className={cls} /> : <FileIcon size={14} className={cls} />;
}

interface Props {
  entry: TreeEntry;
  depth: number;
  favorites: Set<string>;
  /** Sin hijos ni sangría (sección de favoritos). */
  flat?: boolean;
  onDelete: (e: TreeEntry) => void;
  onMove: (e: TreeEntry) => void;
  onNewNote: (dir: string) => void;
  onNewFolder: (dir: string) => void;
}

export function TreeRow(props: Props) {
  const { entry, depth, favorites, flat } = props;
  const navigate = useNavigate();
  const actions = useNodexActions();
  const openPath = useOpenNotePath();
  const expanded = useNodexUi((s) => s.expanded.includes(entry.path));
  const setExpanded = useNodexUi((s) => s.setExpanded);
  const renaming = useNodexUi((s) => s.renaming === entry.path) && !flat;
  const setRenaming = useNodexUi((s) => s.setRenaming);
  const [dropTarget, setDropTarget] = useState(false);

  const isFolder = entry.kind === "folder";
  const active = openPath === entry.path;
  const fav = favorites.has(entry.path);

  const activate = () => {
    if (isFolder) setExpanded(entry.path, !expanded);
    else if (entry.kind === "note") navigate(noteHref(entry.path));
    else void actions.reveal(entry.path);
  };

  const menu: MenuItem[] = [
    ...(isFolder
      ? ([
          { label: "Nueva nota aquí", icon: <FilePlus2 size={13} />, onSelect: () => props.onNewNote(entry.path) },
          { label: "Nueva carpeta aquí", icon: <FolderPlus size={13} />, onSelect: () => props.onNewFolder(entry.path) },
          null,
        ] as MenuItem[])
      : []),
    { label: "Renombrar", icon: <Pencil size={13} />, shortcut: "F2", onSelect: () => setRenaming(entry.path) },
    { label: "Mover a…", icon: <FolderInput size={13} />, onSelect: () => props.onMove(entry) },
    {
      label: fav ? "Quitar de favoritos" : "Añadir a favoritos",
      icon: <Star size={13} />,
      onSelect: () => actions.favorite.mutate({ path: entry.path, on: !fav }),
    },
    { label: "Mostrar en el Explorador", icon: <ExternalLink size={13} />, onSelect: () => void actions.reveal(entry.path) },
    null,
    { label: "Eliminar", icon: <Trash2 size={13} />, danger: true, shortcut: "Supr", onSelect: () => props.onDelete(entry) },
  ];

  return (
    <div>
      <ContextMenu items={menu}>
        <div
          role="treeitem"
          aria-expanded={isFolder ? expanded : undefined}
          aria-selected={active}
          aria-label={entry.name}
          tabIndex={0}
          draggable={!renaming}
          onClick={() => !renaming && activate()}
          onKeyDown={(e) => {
            if (renaming) return;
            if (e.key === "Enter") activate();
            else if (e.key === "F2") setRenaming(entry.path);
            else if (e.key === "Delete") props.onDelete(entry);
            else if (isFolder && e.key === "ArrowRight") setExpanded(entry.path, true);
            else if (isFolder && e.key === "ArrowLeft") setExpanded(entry.path, false);
            else return;
            e.preventDefault();
          }}
          onDragStart={(e) => {
            e.dataTransfer.setData(DRAG_TYPE, entry.path);
            e.dataTransfer.effectAllowed = "move";
          }}
          onDragOver={(e) => {
            if (!isFolder || !e.dataTransfer.types.includes(DRAG_TYPE)) return;
            e.preventDefault();
            e.stopPropagation();
            setDropTarget(true);
          }}
          onDragLeave={() => setDropTarget(false)}
          onDrop={(e) => {
            setDropTarget(false);
            if (!isFolder) return;
            const path = e.dataTransfer.getData(DRAG_TYPE);
            e.preventDefault();
            e.stopPropagation();
            if (path && path !== entry.path) actions.move.mutate({ path, target: entry.path });
          }}
          style={{ paddingLeft: flat ? 8 : 6 + depth * 14 }}
          className={cn(
            "group flex h-7 cursor-default items-center gap-1.5 rounded-md pr-2 text-xs outline-none select-none",
            "focus-visible:ring-1 focus-visible:ring-knowledge/60",
            active ? "bg-surface-hover text-fg" : "text-fg-muted hover:bg-surface-hover/70 hover:text-fg",
            dropTarget && "bg-knowledge-muted ring-1 ring-knowledge/50",
          )}
        >
          {!flat && (
            <ChevronRight
              size={12}
              className={cn("shrink-0 text-fg-faint transition-transform", !isFolder && "invisible", expanded && "rotate-90")}
            />
          )}
          <EntryIcon entry={entry} open={expanded} />
          {renaming ? (
            <RenameInput entry={entry} onDone={() => setRenaming(null)} />
          ) : (
            <span className={cn("min-w-0 flex-1 truncate", entry.kind === "file" && "text-fg-faint")}>{entry.name}</span>
          )}
          {fav && !flat && !renaming && <Star size={10} className="shrink-0 fill-current text-fg-faint" />}
        </div>
      </ContextMenu>
      {isFolder && expanded && !flat && (
        <div role="group">
          {entry.children.length === 0 ? (
            <p className="py-1 text-2xs text-fg-faint" style={{ paddingLeft: 26 + depth * 14 }}>
              Vacía
            </p>
          ) : (
            entry.children.map((c) => <TreeRow key={c.path} {...props} entry={c} depth={depth + 1} />)
          )}
        </div>
      )}
    </div>
  );
}

function RenameInput({ entry, onDone }: { entry: TreeEntry; onDone: () => void }) {
  const actions = useNodexActions();
  const [value, setValue] = useState(entry.name);
  const ref = useRef<HTMLInputElement>(null);
  const done = useRef(false);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    // Seleccionar el nombre sin la extensión (archivos adjuntos).
    const dot = entry.kind === "file" ? entry.name.lastIndexOf(".") : -1;
    el.setSelectionRange(0, dot > 0 ? dot : entry.name.length);
  }, [entry]);

  const commit = () => {
    if (done.current) return;
    done.current = true;
    const name = value.trim();
    if (name && name !== entry.name) actions.rename.mutate({ path: entry.path, name });
    onDone();
  };

  return (
    <input
      ref={ref}
      value={value}
      aria-label="Nuevo nombre"
      onChange={(e) => setValue(e.target.value)}
      onClick={(e) => e.stopPropagation()}
      onBlur={commit}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") commit();
        if (e.key === "Escape") {
          done.current = true;
          onDone();
        }
      }}
      className="h-5 min-w-0 flex-1 rounded border border-knowledge/60 bg-canvas px-1 text-xs text-fg outline-none"
    />
  );
}
