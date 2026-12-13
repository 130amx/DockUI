import { useMemo, useState } from "react";
import { useNavigate } from "react-router";
import { ChevronsDownUp, FilePlus2, FolderPlus, MoreHorizontal, RefreshCw, Search, Star, X } from "lucide-react";
import { ConfirmDialog, ContextMenu, DropdownMenu, IconButton, Input, Skeleton } from "@/components/ui";
import { cn } from "@/lib/cn";
import type { TreeEntry } from "../types";
import {
  countNotes,
  findEntry,
  freeFolderName,
  useFavorites,
  useNodexActions,
  useNodexStatus,
  useOpenNotePath,
  useVaultTree,
  noteHref,
} from "../hooks";
import { useNodexUi } from "../store";
import { EntryIcon, TreeRow, DRAG_TYPE } from "./TreeRow";
import { MoveDialog } from "./MoveDialog";

/** Carpeta donde crear: la de la nota abierta o la raíz. */
function useTargetDir() {
  const open = useOpenNotePath();
  return open ? open.split("/").slice(0, -1).join("/") : "";
}

export function Explorer() {
  const tree = useVaultTree();
  const status = useNodexStatus();
  const favorites = useFavorites();
  const actions = useNodexActions();
  const collapseAll = useNodexUi((s) => s.collapseAll);
  const targetDir = useTargetDir();
  const navigate = useNavigate();

  const [filter, setFilter] = useState("");
  const [toDelete, setToDelete] = useState<TreeEntry | null>(null);
  const [toMove, setToMove] = useState<TreeEntry | null>(null);
  const [rootDrop, setRootDrop] = useState(false);

  const vaultName = status.data?.vault?.split(/[\\/]/).pop() ?? "Vault";
  const newNote = (dir = targetDir) => actions.createNote.mutate({ dir });
  const newFolder = (dir = targetDir) => actions.createFolder.mutate({ dir, name: freeFolderName(tree.data, dir) });

  const matches = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return null;
    const out: TreeEntry[] = [];
    const walk = (es: TreeEntry[]) =>
      es.forEach((e) => {
        if (e.name.toLowerCase().includes(q)) out.push(e);
        walk(e.children);
      });
    walk(tree.data ?? []);
    return out.slice(0, 200);
  }, [filter, tree.data]);

  const favEntries = [...favorites].map((p) => findEntry(tree.data, p)).filter((e): e is TreeEntry => !!e);

  const rowHandlers = {
    onDelete: setToDelete,
    onMove: setToMove,
    onNewNote: (dir: string) => newNote(dir),
    onNewFolder: (dir: string) => newFolder(dir),
  };

  return (
    <aside className="flex w-64 shrink-0 flex-col border-r border-line bg-subtle/40" aria-label="Explorador">
      <div className="flex h-10 items-center gap-1 pr-1.5 pl-3">
        <span className="min-w-0 flex-1 truncate text-xs font-medium text-fg" title={status.data?.vault ?? undefined}>
          {vaultName}
        </span>
        <IconButton label="Nueva nota" onClick={() => newNote()}>
          <FilePlus2 size={14} />
        </IconButton>
        <IconButton label="Nueva carpeta" onClick={() => newFolder()}>
          <FolderPlus size={14} />
        </IconButton>
        <IconButton label="Contraer todo" onClick={collapseAll}>
          <ChevronsDownUp size={14} />
        </IconButton>
        <DropdownMenu
          trigger={
            <IconButton label="Más opciones">
              <MoreHorizontal size={14} />
            </IconButton>
          }
          items={[
            { label: "Mostrar en el Explorador", onSelect: () => void actions.reveal("") },
            { label: "Actualizar", icon: <RefreshCw size={13} />, onSelect: () => void actions.refresh() },
          ]}
        />
      </div>

      <div className="relative px-2 pb-2">
        <Search size={13} className="pointer-events-none absolute top-1/2 left-4.5 -translate-y-1/2 text-fg-faint" />
        <Input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => e.key === "Escape" && setFilter("")}
          placeholder="Buscar por nombre"
          aria-label="Buscar en el explorador"
          className="h-7 pl-7 text-xs"
        />
        {filter && (
          <button
            onClick={() => setFilter("")}
            aria-label="Borrar búsqueda"
            className="absolute top-1/2 right-4 -translate-y-1/2 text-fg-faint hover:text-fg"
          >
            <X size={12} />
          </button>
        )}
      </div>

      <ContextMenu
        items={[
          { label: "Nueva nota", icon: <FilePlus2 size={13} />, onSelect: () => newNote("") },
          { label: "Nueva carpeta", icon: <FolderPlus size={13} />, onSelect: () => newFolder("") },
          null,
          { label: "Mostrar en el Explorador", onSelect: () => void actions.reveal("") },
        ]}
      >
        <div
          className={cn("min-h-0 flex-1 overflow-y-auto px-1.5 pb-4", rootDrop && "bg-knowledge-muted")}
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes(DRAG_TYPE) && e.target === e.currentTarget) {
              e.preventDefault();
              setRootDrop(true);
            }
          }}
          onDragLeave={() => setRootDrop(false)}
          onDrop={(e) => {
            setRootDrop(false);
            const path = e.dataTransfer.getData(DRAG_TYPE);
            if (path && e.target === e.currentTarget) {
              e.preventDefault();
              actions.move.mutate({ path, target: "" });
            }
          }}
        >
          {tree.isPending ? (
            <div className="space-y-2 p-2">
              {[0, 1, 2, 3].map((i) => (
                <Skeleton key={i} className="h-5 w-full" />
              ))}
            </div>
          ) : tree.error ? (
            <p className="p-3 text-xs text-danger">{tree.error.message}</p>
          ) : matches ? (
            matches.length === 0 ? (
              <p className="p-3 text-xs text-fg-faint">Nada coincide con «{filter}».</p>
            ) : (
              matches.map((e) => (
                <button
                  key={e.path}
                  onClick={() => (e.kind === "note" ? navigate(noteHref(e.path)) : void actions.reveal(e.path))}
                  className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-surface-hover"
                >
                  <EntryIcon entry={e} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-xs text-fg">{e.name}</span>
                    <span className="block truncate text-2xs text-fg-faint">{e.path.split("/").slice(0, -1).join(" / ") || "Raíz"}</span>
                  </span>
                </button>
              ))
            )
          ) : (
            <>
              {favEntries.length > 0 && (
                <div className="mb-2">
                  <p className="flex items-center gap-1.5 px-2 pt-1 pb-1 text-2xs font-medium tracking-wide text-fg-faint uppercase">
                    <Star size={10} /> Favoritos
                  </p>
                  {favEntries.map((e) => (
                    <TreeRow key={`fav:${e.path}`} entry={e} depth={0} favorites={favorites} flat {...rowHandlers} />
                  ))}
                  <div className="mx-2 mt-2 border-t border-line" />
                </div>
              )}
              {tree.data?.length === 0 ? (
                <p className="p-3 text-xs text-fg-faint">El vault está vacío. Crea una nota o una carpeta con los botones de arriba.</p>
              ) : (
                tree.data?.map((e) => <TreeRow key={e.path} entry={e} depth={0} favorites={favorites} {...rowHandlers} />)
              )}
            </>
          )}
        </div>
      </ContextMenu>

      <ConfirmDialog
        open={!!toDelete}
        onOpenChange={(o) => !o && setToDelete(null)}
        title={toDelete?.kind === "folder" ? "Eliminar carpeta" : toDelete?.kind === "note" ? "Eliminar nota" : "Eliminar archivo"}
        resource={
          toDelete
            ? toDelete.kind === "folder"
              ? `${toDelete.path} · ${countNotes(toDelete)} notas`
              : toDelete.path
            : ""
        }
        description="Se moverá a la Papelera de reciclaje de Windows. Podrás recuperarlo desde allí."
        confirmLabel="Mover a la Papelera"
        onConfirm={async () => {
          if (toDelete) await actions.remove.mutateAsync(toDelete.path);
        }}
      />
      <MoveDialog entry={toMove} tree={tree.data} onClose={() => setToMove(null)} />
    </aside>
  );
}
