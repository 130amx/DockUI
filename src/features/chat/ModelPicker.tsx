import { useState } from "react";
import * as Popover from "@radix-ui/react-popover";
import { Check, ChevronDown, Cpu, RefreshCw, TriangleAlert } from "lucide-react";
import { Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import type { AiDiscovery, AiModel } from "@/types";

function meta(m: AiModel): string {
  return [m.parameterSize, m.quantization, m.size ? formatBytes(m.size) : null, m.vision ? "imágenes" : null, m.contextLength ? `${Math.round(m.contextLength / 1024)}k de contexto` : null]
    .filter(Boolean)
    .join(" · ");
}

function groupLabel(m: AiModel): string {
  return m.source === "ollama" ? `Ollama · ${m.provider}` : m.provider;
}

/** Selector de modelo junto al campo de mensaje. */
export function ModelPicker({
  data,
  loading,
  refreshing,
  onRefresh,
  selected,
  onSelect,
  disabled,
}: {
  data?: AiDiscovery;
  loading: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  selected: AiModel | null;
  onSelect: (m: AiModel) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const models = data?.models ?? [];
  const groups = models.reduce<Record<string, AiModel[]>>((acc, m) => {
    (acc[groupLabel(m)] ??= []).push(m);
    return acc;
  }, {});

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild disabled={disabled}>
        <button
          className={cn(
            "flex h-7 max-w-[260px] items-center gap-1.5 rounded-md px-2 text-xs font-medium text-fg-muted",
            "transition-colors duration-120 hover:bg-surface-hover hover:text-fg data-[state=open]:bg-surface-hover data-[state=open]:text-fg",
            "disabled:pointer-events-none disabled:opacity-50",
          )}
        >
          {loading ? (
            <Spinner size={12} />
          ) : (
            <span className="truncate">{selected?.name ?? (models.length ? "Elige un modelo" : "Sin modelos")}</span>
          )}
          <ChevronDown size={13} className="shrink-0 opacity-70" />
        </button>
      </Popover.Trigger>

      <Popover.Portal>
        <Popover.Content
          side="top"
          align="start"
          sideOffset={8}
          className="z-50 w-80 origin-(--radix-popover-content-transform-origin) animate-enter rounded-lg border border-line-strong bg-surface p-1 shadow-pop"
        >
          <div className="flex items-center justify-between px-2.5 pt-1.5 pb-1">
            <span className="text-2xs font-medium tracking-wide text-fg-faint uppercase">Modelos en Docker</span>
            <button
              onClick={onRefresh}
              title="Volver a detectar"
              className="flex size-6 items-center justify-center rounded text-fg-faint transition-colors hover:bg-surface-hover hover:text-fg"
            >
              <RefreshCw size={12} className={cn(refreshing && "animate-spin")} />
            </button>
          </div>

          <div className="max-h-80 overflow-y-auto">
            {Object.entries(groups).map(([label, items]) => (
              <div key={label} className="py-1">
                <div className="flex items-center gap-1.5 px-2.5 py-1 text-2xs text-fg-faint">
                  <Cpu size={11} />
                  {label}
                </div>
                {items.map((m) => {
                  const active = m.id === selected?.id;
                  return (
                    <button
                      key={m.id}
                      onClick={() => {
                        onSelect(m);
                        setOpen(false);
                      }}
                      className={cn(
                        "flex w-full items-center gap-3 rounded-md px-2.5 py-2 text-left transition-colors duration-120",
                        active ? "bg-accent-muted" : "hover:bg-surface-hover",
                      )}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-sm text-fg">{m.name}</div>
                        {meta(m) && <div className="truncate font-mono text-2xs text-fg-faint">{meta(m)}</div>}
                      </div>
                      {active && <Check size={14} className="shrink-0 text-accent" />}
                    </button>
                  );
                })}
              </div>
            ))}

            {!loading && models.length === 0 && (
              <div className="px-2.5 py-4 text-xs text-fg-muted">
                <p className="font-medium text-fg">No se han detectado modelos</p>
                <p className="mt-1 leading-relaxed text-fg-faint">
                  Ejecuta un contenedor de Ollama con el puerto 11434 publicado y descarga un modelo, por ejemplo:
                </p>
                <code className="selectable mt-2 block rounded bg-subtle px-2 py-1.5 font-mono text-2xs text-fg">
                  docker exec ollama ollama pull llama3.2
                </code>
              </div>
            )}
          </div>

          {data?.issues.map((i) => (
            <div key={i.provider} className="mt-1 flex gap-2 border-t border-line px-2.5 py-2 text-2xs text-warning">
              <TriangleAlert size={12} className="mt-px shrink-0" />
              <span>
                <b className="font-medium">{i.provider}:</b> {i.message}
              </span>
            </div>
          ))}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
