import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Check, Copy, Plus, Trash2, X } from "lucide-react";
import { Button, EmptyState, IconButton, Sheet, Skeleton } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes, shortId } from "@/lib/format";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import type { ImageDetails, ImageItem } from "@/types";

type Tab = "summary" | "layers" | "config" | "inspect";
const TABS: { id: Tab; label: string }[] = [
  { id: "summary", label: "Resumen" },
  { id: "layers", label: "Capas" },
  { id: "config", label: "Configuración" },
  { id: "inspect", label: "Inspeccionar" },
];

export function ImageDetailsSheet({
  id,
  onOpenChange,
  onRun,
  onRemove,
}: {
  id: string | null;
  onOpenChange: (o: boolean) => void;
  onRun: (tag: string) => void;
  onRemove: (i: ImageItem) => void;
}) {
  const { data, isLoading, error } = useQuery({
    queryKey: qk.image(id ?? ""),
    queryFn: () => api.images.inspect(id!),
    enabled: !!id,
  });
  const [tab, setTab] = useState<Tab>("summary");
  const title = data?.tags[0] ?? (data ? `Sin etiqueta ${shortId(data.id.replace("sha256:", ""))}` : "Imagen");

  return (
    <Sheet open={!!id} onOpenChange={onOpenChange} title={title}>
      <header className="flex items-start gap-3 border-b border-line px-5 pt-4 pb-3">
        <div className="min-w-0 flex-1">
          {data ? (
            <>
              <h2 className="truncate font-mono text-base font-semibold tracking-tight text-fg">{title}</h2>
              <p className="mt-0.5 truncate text-xs text-fg-faint">
                {formatBytes(data.size)} · {data.platform} · {shortId(data.id.replace("sha256:", ""))}
              </p>
            </>
          ) : (
            <Skeleton className="h-10 w-60" />
          )}
        </div>
        <IconButton label="Cerrar" onClick={() => onOpenChange(false)}>
          <X size={15} />
        </IconButton>
      </header>

      {data && (
        <div className="flex flex-wrap items-center gap-2 border-b border-line px-5 py-2.5">
          <Button size="sm" icon={<Plus size={13} />} disabled={!data.tags.length} onClick={() => data.tags[0] && onRun(data.tags[0])}>
            Crear contenedor
          </Button>
          <div className="flex-1" />
          <Button
            size="sm"
            variant="danger"
            icon={<Trash2 size={13} />}
            disabled={data.usedBy.length > 0}
            title={data.usedBy.length ? "En uso: elimina antes sus contenedores" : undefined}
            onClick={() =>
              onRemove({ id: data.id, tags: data.tags, size: data.size, created: 0, usedBy: data.usedBy })
            }
          >
            Eliminar
          </Button>
        </div>
      )}

      <nav className="flex gap-1 border-b border-line px-4" role="tablist">
        {TABS.map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cn(
              "-mb-px border-b-2 px-2.5 py-2 text-xs transition-colors",
              tab === t.id ? "border-accent text-fg" : "border-transparent text-fg-muted hover:text-fg",
            )}
          >
            {t.label}
          </button>
        ))}
      </nav>

      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
        {isLoading ? (
          <div className="space-y-3">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-5 w-full" />
            ))}
          </div>
        ) : error ? (
          <EmptyState title="No se pudo inspeccionar" description={error.message} />
        ) : data ? (
          <>
            {tab === "summary" && <Summary d={data} />}
            {tab === "layers" && <LayersList d={data} />}
            {tab === "config" && <Config d={data} />}
            {tab === "inspect" && <Raw raw={data.raw} />}
          </>
        ) : null}
      </div>
    </Sheet>
  );
}

function Row({ label, children, mono }: { label: string; children: ReactNode; mono?: boolean }) {
  return (
    <div className="grid grid-cols-[150px_minmax(0,1fr)] gap-3 py-1.5 text-sm">
      <span className="text-fg-faint">{label}</span>
      <span className={cn("selectable min-w-0 break-words text-fg", mono && "font-mono text-xs leading-5")}>
        {children}
      </span>
    </div>
  );
}

function Heading({ children }: { children: ReactNode }) {
  return <h3 className="mb-2 text-2xs font-medium tracking-wide text-fg-faint uppercase">{children}</h3>;
}

function Summary({ d }: { d: ImageDetails }) {
  return (
    <div className="divide-y divide-line">
      <div className="pb-2">
        <Row label="Etiquetas" mono>{d.tags.length ? d.tags.join("\n") : "—"}</Row>
        <Row label="Creada">{d.created ? new Date(d.created).toLocaleString() : "—"}</Row>
        <Row label="Tamaño">{formatBytes(d.size)}</Row>
        <Row label="Plataforma">{d.platform || "—"}</Row>
        {d.author && <Row label="Autor">{d.author}</Row>}
      </div>
      <div className="py-2">
        <Row label="En uso por">{d.usedBy.length ? d.usedBy.join(", ") : "Ningún contenedor"}</Row>
      </div>
      <div className="pt-2">
        <Row label="ID" mono>{d.id}</Row>
        {d.digests.length > 0 && <Row label="Digest" mono>{d.digests.join("\n")}</Row>}
      </div>
    </div>
  );
}

function LayersList({ d }: { d: ImageDetails }) {
  return (
    <div className="selectable overflow-hidden rounded-md border border-line">
      {d.layers.map((l, i) => (
        <div key={i} className="grid grid-cols-[minmax(0,1fr)_70px] gap-3 border-b border-line px-3 py-1.5 last:border-b-0">
          <span className="font-mono text-2xs leading-5 break-all text-fg-muted">{l.createdBy || "—"}</span>
          <span className="text-right font-mono text-2xs text-fg-faint tabular">{l.size ? formatBytes(l.size) : "0 B"}</span>
        </div>
      ))}
    </div>
  );
}

function Kv({ rows, empty }: { rows: { key: string; value: string }[]; empty: string }) {
  if (rows.length === 0) return <p className="text-xs text-fg-faint">{empty}</p>;
  return (
    <div className="selectable overflow-hidden rounded-md border border-line">
      {rows.map((r, i) => (
        <div
          key={`${r.key}-${i}`}
          className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-3 border-b border-line px-3 py-1.5 font-mono text-xs last:border-b-0"
        >
          <span className="truncate text-fg-muted" title={r.key}>{r.key}</span>
          <span className="break-all text-fg">{r.value}</span>
        </div>
      ))}
    </div>
  );
}

function Config({ d }: { d: ImageDetails }) {
  return (
    <div className="space-y-6">
      <section>
        <Heading>Al arrancar</Heading>
        <Kv
          rows={[
            { key: "Comando", value: d.command || "—" },
            { key: "Directorio", value: d.workingDir ?? "—" },
            { key: "Usuario", value: d.user ?? "root" },
            { key: "Puertos", value: d.exposedPorts.join(", ") || "—" },
            { key: "Volúmenes", value: d.volumes.join(", ") || "—" },
          ]}
          empty=""
        />
      </section>
      <section>
        <Heading>Variables de entorno</Heading>
        <Kv rows={d.env} empty="Sin variables de entorno." />
      </section>
      <section>
        <Heading>Etiquetas</Heading>
        <Kv rows={d.labels} empty="Sin etiquetas." />
      </section>
    </div>
  );
}

function Raw({ raw }: { raw: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="relative">
      <Button
        size="sm"
        className="absolute top-2 right-2"
        icon={copied ? <Check size={12} /> : <Copy size={12} />}
        onClick={() => {
          void navigator.clipboard.writeText(raw);
          setCopied(true);
          setTimeout(() => setCopied(false), 1500);
        }}
      >
        {copied ? "Copiado" : "Copiar"}
      </Button>
      <pre className="selectable overflow-x-auto rounded-md border border-line bg-subtle p-3 font-mono text-2xs leading-5 text-fg-muted">
        {raw}
      </pre>
    </div>
  );
}
