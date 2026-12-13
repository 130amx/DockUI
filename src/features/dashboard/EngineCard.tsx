import { Card, CardHeader } from "@/components/ui";
import { formatBytes } from "@/lib/format";
import type { EngineStatus } from "@/types";

function Row({ label, value, mono }: { label: string; value?: string | number | null; mono?: boolean }) {
  return (
    <div className="flex items-baseline justify-between gap-4 py-1.5">
      <dt className="shrink-0 text-xs text-fg-faint">{label}</dt>
      <dd className={`selectable min-w-0 truncate text-right text-xs text-fg ${mono ? "font-mono" : ""}`} title={String(value ?? "")}>
        {value || "—"}
      </dd>
    </div>
  );
}

export function EngineCard({ status }: { status: EngineStatus }) {
  const i = status.info;
  return (
    <Card>
      <CardHeader
        title="Docker Engine"
        action={
          <span className="flex items-center gap-1.5 rounded-full border border-success/25 bg-success/10 px-2 py-0.5 text-2xs font-medium text-success">
            <span className="size-1.5 rounded-full bg-current" />
            Conectado
          </span>
        }
      />
      <dl className="divide-y divide-line px-4 pb-2">
        <Row label="Versión" value={i?.version} mono />
        <Row label="API" value={i?.apiVersion} mono />
        <Row label="Sistema" value={i?.operatingSystem} />
        <Row label="Plataforma" value={i ? `${i.osType} / ${i.arch}` : null} mono />
        <Row label="CPUs" value={i?.cpus} mono />
        <Row label="Memoria" value={i ? formatBytes(i.memoryTotal) : null} mono />
        <Row label="Endpoint" value={status.endpoint} mono />
      </dl>
    </Card>
  );
}
