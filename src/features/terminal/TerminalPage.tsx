import { useState } from "react";
import { SquareTerminal, TerminalSquare } from "lucide-react";
import { EmptyState, Select } from "@/components/ui";
import { cn } from "@/lib/cn";
import { useContainers } from "@/features/containers/hooks";
import { DockerConsole } from "./DockerConsole";
import { ShellTerminal } from "./ShellTerminal";

type Tab = "cli" | "shell";

export function TerminalPage() {
  const [tab, setTab] = useState<Tab>("cli");
  return (
    <div className="mx-auto flex h-full max-w-6xl flex-col gap-3 px-8 py-6">
      <nav className="flex gap-1 rounded-md border border-line bg-subtle p-0.5 self-start" role="tablist">
        {(
          [
            { id: "cli", label: "Comandos Docker", icon: <TerminalSquare size={13} /> },
            { id: "shell", label: "Shell de contenedor", icon: <SquareTerminal size={13} /> },
          ] as const
        ).map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cn(
              "flex h-7 items-center gap-1.5 rounded px-3 text-xs transition-colors",
              tab === t.id ? "bg-surface text-fg shadow-sm" : "text-fg-muted hover:text-fg",
            )}
          >
            {t.icon}
            {t.label}
          </button>
        ))}
      </nav>
      {/* Las dos pestañas se mantienen montadas: cambiar no corta la sesión. */}
      <div className={cn("min-h-0 flex-1 flex-col", tab === "cli" ? "flex" : "hidden")}>
        <DockerConsole />
      </div>
      <div className={cn("min-h-0 flex-1 flex-col", tab === "shell" ? "flex" : "hidden")}>
        <ShellTab />
      </div>
    </div>
  );
}

function ShellTab() {
  const { data } = useContainers();
  const running = (data ?? []).filter((c) => c.state === "running");
  const [choice, setChoice] = useState<string | null>(null);
  const selected = running.find((c) => c.id === choice)?.id ?? running[0]?.id;

  if (data && running.length === 0) {
    return (
      <EmptyState
        className="flex-1 rounded-md border border-line"
        icon={<SquareTerminal size={18} />}
        title="No hay contenedores en ejecución"
        description="Inicia uno desde Contenedores para abrir una shell dentro de él."
      />
    );
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <label className="flex items-center gap-2 text-xs text-fg-muted">
        Contenedor
        <Select value={selected ?? ""} onChange={(e) => setChoice(e.target.value)} className="w-64">
          {running.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name} · {c.image}
            </option>
          ))}
        </Select>
        <span className="text-fg-faint">Usa bash si el contenedor lo tiene; si no, sh.</span>
      </label>
      {selected && <ShellTerminal key={selected} containerId={selected} className="flex-1" />}
    </div>
  );
}
