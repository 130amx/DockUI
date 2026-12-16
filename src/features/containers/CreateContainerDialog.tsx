import { useEffect, useState, type ReactNode } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, X } from "lucide-react";
import { Button, Checkbox, Dialog, Field, IconButton, Input, Select, Switch, toast } from "@/components/ui";
import { imageWantsGpu, useGpu } from "@/features/gpu/useGpu";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import type { CreateProgress, KeyValue } from "@/types";

interface PortRow {
  host: string;
  container: string;
  protocol: "tcp" | "udp";
}
interface VolumeRow {
  source: string;
  target: string;
  readOnly: boolean;
}

const RESTART = [
  { id: "no", label: "Nunca" },
  { id: "unless-stopped", label: "Salvo si lo detengo yo" },
  { id: "always", label: "Siempre" },
  { id: "on-failure", label: "Solo si falla" },
];

function initial() {
  return {
    image: "",
    name: "",
    ports: [] as PortRow[],
    env: [] as KeyValue[],
    volumes: [] as VolumeRow[],
    restart: "no",
    command: "",
    start: true,
    /** null: según la imagen (las de IA, con gráfica). */
    gpu: null as boolean | null,
  };
}

function progressLabel(p: CreateProgress | null) {
  if (!p) return "Creando…";
  switch (p.stage) {
    case "pulling":
      return p.percent != null ? `Descargando imagen · ${Math.round(p.percent)}%` : "Descargando imagen…";
    case "creating":
      return "Creando contenedor…";
    case "starting":
      return "Iniciando…";
  }
}

/** Formulario visual para crear un contenedor (equivale a `docker run`). */
export function CreateContainerDialog({
  open,
  onOpenChange,
  onCreated,
  initialImage,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: (id: string) => void;
  /** Imagen ya elegida (al crear desde la sección Imágenes). */
  initialImage?: string;
}) {
  const qc = useQueryClient();
  const [form, setForm] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<CreateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { data: gpuStatus, gpu } = useGpu(15_000, open);
  const canGpu = !!gpu && !!gpuStatus?.dockerReady;
  const useGpuNow = canGpu && (form.gpu ?? imageWantsGpu(form.image.trim()));

  useEffect(() => {
    if (open && initialImage) setForm((f) => ({ ...f, image: initialImage }));
  }, [open, initialImage]);

  const { data: tags } = useQuery({
    queryKey: qk.imageTags,
    queryFn: api.containers.localImageTags,
    enabled: open,
  });

  const set = <K extends keyof ReturnType<typeof initial>>(k: K, v: ReturnType<typeof initial>[K]) =>
    setForm((f) => ({ ...f, [k]: v }));

  const close = (o: boolean) => {
    if (busy) return;
    onOpenChange(o);
    if (!o) {
      setForm(initial());
      setError(null);
      setProgress(null);
    }
  };

  const submit = async () => {
    setError(null);
    const ports = [];
    for (const p of form.ports) {
      if (!p.container.trim() && !p.host.trim()) continue;
      const container = Number(p.container);
      const host = p.host.trim() ? Number(p.host) : null;
      if (!Number.isInteger(container) || container < 1 || container > 65535) {
        return setError(`Puerto del contenedor no válido: «${p.container}»`);
      }
      if (host !== null && (!Number.isInteger(host) || host < 1 || host > 65535)) {
        return setError(`Puerto del equipo no válido: «${p.host}»`);
      }
      ports.push({ hostPort: host, containerPort: container, protocol: p.protocol });
    }

    setBusy(true);
    setProgress(null);
    try {
      const id = await api.containers.create(
        {
          image: form.image.trim(),
          name: form.name.trim() || null,
          ports,
          env: form.env.filter((e) => e.key.trim()),
          volumes: form.volumes
            .filter((v) => v.source.trim() || v.target.trim())
            .map((v) => ({ source: v.source.trim(), target: v.target.trim(), readOnly: v.readOnly })),
          restartPolicy: form.restart,
          command: form.command.trim() || null,
          start: form.start,
          gpu: useGpuNow,
        },
        setProgress,
      );
      toast.success(`Contenedor ${form.name.trim() || "nuevo"} creado`);
      void qc.invalidateQueries({ queryKey: qk.docker });
      setBusy(false);
      close(false);
      onCreated(id);
    } catch (e) {
      setError((e as Error).message);
      setBusy(false);
      // Puede haberse creado aunque no arrancara.
      void qc.invalidateQueries({ queryKey: qk.docker });
    }
  };

  const pct = progress?.stage === "pulling" ? progress.percent : null;

  return (
    <Dialog
      open={open}
      onOpenChange={close}
      dismissable={!busy}
      className="max-w-xl"
      title="Nuevo contenedor"
      description="Si la imagen no está en tu equipo, se descargará primero."
      footer={
        <>
          {busy && (
            <div className="mr-auto flex min-w-0 flex-1 flex-col gap-1">
              <span className="truncate text-xs text-fg-muted">{progressLabel(progress)}</span>
              {progress?.stage === "pulling" && (
                <div className="h-1 overflow-hidden rounded-full bg-line">
                  <div
                    className="h-full rounded-full bg-accent transition-[width] duration-300"
                    style={{ width: `${pct ?? 5}%` }}
                  />
                </div>
              )}
            </div>
          )}
          <Button variant="ghost" disabled={busy} onClick={() => close(false)}>
            Cancelar
          </Button>
          <Button variant="primary" loading={busy} disabled={!form.image.trim()} onClick={submit}>
            {form.start ? "Crear e iniciar" : "Crear"}
          </Button>
        </>
      }
    >
      <form
        className="space-y-5"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <fieldset disabled={busy} className="space-y-5">
          <div className="grid grid-cols-2 gap-3">
            <Field label="Imagen" hint="p. ej. nginx, postgres:16, redis:7-alpine">
              <Input
                autoFocus
                list="dockly-image-tags"
                value={form.image}
                onChange={(e) => set("image", e.target.value)}
                placeholder="nginx:latest"
              />
              <datalist id="dockly-image-tags">
                {tags?.map((t) => <option key={t} value={t} />)}
              </datalist>
            </Field>
            <Field label="Nombre (opcional)" hint="Si lo dejas vacío, Docker inventa uno.">
              <Input value={form.name} onChange={(e) => set("name", e.target.value)} placeholder="mi-web" />
            </Field>
          </div>

          <Section
            title="Puertos"
            hint="Equipo → contenedor. Deja el del equipo vacío para que Docker elija uno libre."
            onAdd={() => set("ports", [...form.ports, { host: "", container: "", protocol: "tcp" }])}
          >
            {form.ports.map((p, i) => (
              <div key={i} className="flex items-center gap-2">
                <Input
                  inputMode="numeric"
                  placeholder="8080"
                  value={p.host}
                  onChange={(e) => set("ports", form.ports.map((x, j) => (j === i ? { ...x, host: e.target.value } : x)))}
                  aria-label="Puerto del equipo"
                />
                <span className="text-fg-faint">→</span>
                <Input
                  inputMode="numeric"
                  placeholder="80"
                  value={p.container}
                  onChange={(e) =>
                    set("ports", form.ports.map((x, j) => (j === i ? { ...x, container: e.target.value } : x)))
                  }
                  aria-label="Puerto del contenedor"
                />
                <Select
                  value={p.protocol}
                  className="w-24"
                  onChange={(e) =>
                    set(
                      "ports",
                      form.ports.map((x, j) => (j === i ? { ...x, protocol: e.target.value as "tcp" | "udp" } : x)),
                    )
                  }
                  aria-label="Protocolo"
                >
                  <option value="tcp">TCP</option>
                  <option value="udp">UDP</option>
                </Select>
                <RemoveRow onClick={() => set("ports", form.ports.filter((_, j) => j !== i))} />
              </div>
            ))}
          </Section>

          <Section
            title="Variables de entorno"
            onAdd={() => set("env", [...form.env, { key: "", value: "" }])}
          >
            {form.env.map((kv, i) => (
              <div key={i} className="flex items-center gap-2">
                <Input
                  placeholder="NOMBRE"
                  className="font-mono"
                  value={kv.key}
                  onChange={(e) => set("env", form.env.map((x, j) => (j === i ? { ...x, key: e.target.value } : x)))}
                  aria-label="Nombre de la variable"
                />
                <span className="text-fg-faint">=</span>
                <Input
                  placeholder="valor"
                  className="font-mono"
                  value={kv.value}
                  onChange={(e) => set("env", form.env.map((x, j) => (j === i ? { ...x, value: e.target.value } : x)))}
                  aria-label="Valor de la variable"
                />
                <RemoveRow onClick={() => set("env", form.env.filter((_, j) => j !== i))} />
              </div>
            ))}
          </Section>

          <Section
            title="Volúmenes"
            hint="Nombre de volumen (se crea si no existe) o carpeta del equipo, y ruta dentro del contenedor."
            onAdd={() => set("volumes", [...form.volumes, { source: "", target: "", readOnly: false }])}
          >
            {form.volumes.map((v, i) => (
              <div key={i} className="flex items-center gap-2">
                <Input
                  placeholder="datos o C:\carpeta"
                  value={v.source}
                  onChange={(e) =>
                    set("volumes", form.volumes.map((x, j) => (j === i ? { ...x, source: e.target.value } : x)))
                  }
                  aria-label="Origen"
                />
                <span className="text-fg-faint">→</span>
                <Input
                  placeholder="/data"
                  className="font-mono"
                  value={v.target}
                  onChange={(e) =>
                    set("volumes", form.volumes.map((x, j) => (j === i ? { ...x, target: e.target.value } : x)))
                  }
                  aria-label="Ruta en el contenedor"
                />
                <label className="flex shrink-0 items-center gap-1.5 text-xs text-fg-muted" title="Solo lectura">
                  <input
                    type="checkbox"
                    checked={v.readOnly}
                    className="accent-[var(--accent)]"
                    onChange={(e) =>
                      set("volumes", form.volumes.map((x, j) => (j === i ? { ...x, readOnly: e.target.checked } : x)))
                    }
                  />
                  RO
                </label>
                <RemoveRow onClick={() => set("volumes", form.volumes.filter((_, j) => j !== i))} />
              </div>
            ))}
          </Section>

          <div className="grid grid-cols-2 gap-3">
            <Field label="Reinicio automático">
              <Select value={form.restart} onChange={(e) => set("restart", e.target.value)}>
                {RESTART.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.label}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Comando (opcional)" hint="Sustituye al de la imagen.">
              <Input
                className="font-mono"
                value={form.command}
                onChange={(e) => set("command", e.target.value)}
                placeholder='sh -c "echo hola"'
              />
            </Field>
          </div>

          {canGpu && (
            <div className="flex items-center justify-between gap-4 rounded-md border border-line px-3 py-2.5">
              <div className="min-w-0">
                <div className="text-sm text-fg">Usar la gráfica</div>
                <div className="text-xs text-fg-faint">
                  {gpu.name} · {Math.round(gpu.memoryTotalMb / 1024)} GB de VRAM.{" "}
                  {form.gpu == null && imageWantsGpu(form.image.trim())
                    ? "Activada porque esta imagen la aprovecha (IA, modelos…)."
                    : "Para IA, modelos y vídeo: va mucho más rápido."}
                </div>
              </div>
              <Switch checked={useGpuNow} onChange={(v) => set("gpu", v)} label="Usar la gráfica" />
            </div>
          )}

          <Checkbox checked={form.start} onChange={(v) => set("start", v)} label="Iniciar al crearlo" />
        </fieldset>

        {error && (
          <p className="selectable rounded-md border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </p>
        )}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}

function Section({
  title,
  hint,
  onAdd,
  children,
}: {
  title: string;
  hint?: string;
  onAdd: () => void;
  children: ReactNode;
}) {
  const empty = Array.isArray(children) && children.length === 0;
  return (
    <div>
      <div className="mb-1.5 flex items-center justify-between">
        <span className="text-xs font-medium text-fg-muted">{title}</span>
        <Button type="button" variant="ghost" size="sm" icon={<Plus size={12} />} onClick={onAdd}>
          Añadir
        </Button>
      </div>
      {!empty && <div className="space-y-2">{children}</div>}
      {hint && <p className="mt-1 text-2xs text-fg-faint">{hint}</p>}
    </div>
  );
}

function RemoveRow({ onClick }: { onClick: () => void }) {
  return (
    <IconButton type="button" label="Quitar" onClick={onClick} className="shrink-0">
      <X size={14} />
    </IconButton>
  );
}
