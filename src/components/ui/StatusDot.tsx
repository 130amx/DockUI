import { cn } from "@/lib/cn";

export type ContainerState =
  | "running"
  | "paused"
  | "restarting"
  | "created"
  | "exited"
  | "removing"
  | "dead"
  | "stopping"
  | "stopped"
  | string;

const tone: Record<string, string> = {
  running: "text-success",
  paused: "text-warning",
  restarting: "text-warning",
  removing: "text-warning",
  stopping: "text-warning",
  dead: "text-danger",
};

const label: Record<string, string> = {
  running: "En ejecución",
  paused: "En pausa",
  restarting: "Reiniciando",
  created: "Creado",
  exited: "Detenido",
  removing: "Eliminando",
  dead: "Muerto",
  stopping: "Deteniendo",
  stopped: "Detenido",
};

export function stateLabel(state: ContainerState): string {
  return label[state] ?? state;
}

/** Punto de estado + (opcional) etiqueta. El estado se entiende sin leer. */
export function StatusDot({
  state,
  withLabel,
  className,
}: {
  state: ContainerState;
  withLabel?: boolean;
  className?: string;
}) {
  const color = tone[state] ?? "text-neutral";
  return (
    <span className={cn("inline-flex items-center gap-2", color, className)}>
      <span
        className={cn(
          "size-2 shrink-0 rounded-full bg-current transition-colors duration-240",
          state === "running" && "animate-[pulse-ring_2s_ease-out_infinite]",
        )}
      />
      {withLabel && <span className="text-xs text-fg-muted">{stateLabel(state)}</span>}
    </span>
  );
}
