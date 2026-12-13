import { useMemo, useState } from "react";
import { Folder, Home } from "lucide-react";
import { Button, Dialog, Input } from "@/components/ui";
import { cn } from "@/lib/cn";
import type { TreeEntry } from "../types";
import { flattenFolders, useNodexActions } from "../hooks";

/** «Mover a…»: elegir carpeta de destino con el teclado o el ratón. */
export function MoveDialog({ entry, tree, onClose }: { entry: TreeEntry | null; tree?: TreeEntry[]; onClose: () => void }) {
  const actions = useNodexActions();
  const [filter, setFilter] = useState("");
  const [target, setTarget] = useState<string | null>(null);

  const current = entry ? entry.path.split("/").slice(0, -1).join("/") : "";
  const options = useMemo(() => {
    if (!entry) return [];
    const q = filter.trim().toLowerCase();
    // No se puede mover una carpeta dentro de sí misma.
    const valid = flattenFolders(tree).filter((f) => f.path !== entry.path && !f.path.startsWith(`${entry.path}/`));
    const all = [{ path: "", name: "Raíz del vault" }, ...valid.map((f) => ({ path: f.path, name: f.name }))];
    return all.filter((o) => o.path !== current && (!q || o.path.toLowerCase().includes(q) || o.name.toLowerCase().includes(q)));
  }, [entry, tree, filter, current]);

  const close = () => {
    setFilter("");
    setTarget(null);
    onClose();
  };
  const chosen = target ?? options[0]?.path ?? null;
  const submit = async () => {
    if (!entry || chosen === null) return;
    await actions.move.mutateAsync({ path: entry.path, target: chosen }).catch(() => undefined);
    close();
  };

  return (
    <Dialog
      open={!!entry}
      onOpenChange={(o) => !o && close()}
      dismissable={!actions.move.isPending}
      title={`Mover «${entry?.name ?? ""}»`}
      description={`Ahora está en ${current || "la raíz del vault"}.`}
      footer={
        <>
          <Button variant="ghost" onClick={close} disabled={actions.move.isPending}>
            Cancelar
          </Button>
          <Button variant="primary" loading={actions.move.isPending} disabled={chosen === null} onClick={() => void submit()}>
            Mover
          </Button>
        </>
      }
    >
      <Input
        autoFocus
        value={filter}
        onChange={(e) => {
          setFilter(e.target.value);
          setTarget(null);
        }}
        onKeyDown={(e) => e.key === "Enter" && void submit()}
        placeholder="Buscar carpeta"
        aria-label="Buscar carpeta de destino"
      />
      <ul className="mt-2 max-h-64 overflow-y-auto rounded-md border border-line" role="listbox">
        {options.length === 0 ? (
          <li className="px-3 py-2 text-xs text-fg-faint">No hay carpetas que coincidan.</li>
        ) : (
          options.map((o) => (
            <li key={o.path || "/"}>
              <button
                role="option"
                aria-selected={chosen === o.path}
                onClick={() => setTarget(o.path)}
                onDoubleClick={() => {
                  setTarget(o.path);
                  void submit();
                }}
                className={cn(
                  "flex w-full items-center gap-2 px-3 py-1.5 text-left text-xs",
                  chosen === o.path ? "bg-knowledge-muted text-fg" : "text-fg-muted hover:bg-surface-hover",
                )}
              >
                {o.path ? <Folder size={13} className="text-fg-faint" /> : <Home size={13} className="text-fg-faint" />}
                <span className="truncate">{o.path || o.name}</span>
              </button>
            </li>
          ))
        )}
      </ul>
    </Dialog>
  );
}
