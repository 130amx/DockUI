import { FolderOpen, FolderPlus } from "lucide-react";
import { Button, NodexMark } from "@/components/ui";
import type { NodexStatus } from "./types";
import { useOpenVault } from "./hooks";

/** Primera vez (o vault desaparecido): crear uno nuevo o abrir una carpeta existente. */
export function VaultSetup({ status }: { status?: NodexStatus }) {
  const { open, pick } = useOpenVault();
  const defaultPath = status?.defaultPath ?? "";

  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="w-full max-w-md text-center">
        <div className="mx-auto flex size-12 items-center justify-center rounded-xl border border-line bg-subtle text-knowledge">
          <NodexMark size={24} strokeWidth={1.6} />
        </div>
        <h1 className="mt-5 text-xl font-semibold tracking-tight">NodeX</h1>
        <p className="mt-1 text-sm text-fg-muted">Connect your knowledge.</p>

        {status?.missing && (
          <p className="mt-4 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-warning">
            La carpeta de notas que usabas ya no existe (¿se movió o se borró?). Elige otra o crea una nueva.
          </p>
        )}

        <p className="mx-auto mt-5 max-w-sm text-xs text-fg-faint">
          Tus notas serán archivos Markdown (.md) en una carpeta tuya. Podrás abrirlos con cualquier programa y nunca
          dependerán de NodeX.
        </p>

        <div className="mt-6 space-y-2 text-left">
          <button
            disabled={open.isPending || !defaultPath}
            onClick={() => open.mutate(defaultPath)}
            className="flex w-full items-center gap-3 rounded-lg border border-line bg-surface px-4 py-3 text-left transition-colors hover:border-line-strong hover:bg-surface-hover disabled:opacity-50"
          >
            <FolderPlus size={18} className="shrink-0 text-knowledge" />
            <span className="min-w-0">
              <span className="block text-sm font-medium text-fg">Crear un vault nuevo</span>
              <span className="block truncate font-mono text-2xs text-fg-faint">{defaultPath}</span>
            </span>
          </button>
          <button
            disabled={open.isPending}
            onClick={() => void pick()}
            className="flex w-full items-center gap-3 rounded-lg border border-line bg-surface px-4 py-3 text-left transition-colors hover:border-line-strong hover:bg-surface-hover disabled:opacity-50"
          >
            <FolderOpen size={18} className="shrink-0 text-fg-muted" />
            <span>
              <span className="block text-sm font-medium text-fg">Abrir una carpeta existente</span>
              <span className="block text-2xs text-fg-faint">Por ejemplo, una carpeta de Obsidian o de documentación.</span>
            </span>
          </button>
        </div>
        {open.isPending && (
          <div className="mt-4 flex justify-center">
            <Button variant="ghost" size="sm" loading>
              Preparando…
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
