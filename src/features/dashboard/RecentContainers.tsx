import { Link } from "react-router";
import { Boxes } from "lucide-react";
import { Card, CardHeader, EmptyState, Skeleton, StatusDot, stateLabel } from "@/components/ui";
import { formatRelative } from "@/lib/format";
import type { ContainerBrief, PortBrief } from "@/types";

function portLabel(p: PortBrief): string {
  return p.publicPort ? `${p.publicPort}→${p.privatePort}` : `${p.privatePort}/${p.protocol}`;
}

export function RecentContainers({ items, loading }: { items?: ContainerBrief[]; loading: boolean }) {
  return (
    <Card className="flex flex-col">
      <CardHeader
        title="Contenedores recientes"
        description="Creados más recientemente"
        action={
          <Link to="/containers" className="text-xs text-fg-muted transition-colors hover:text-fg">
            Ver todos
          </Link>
        }
      />
      {loading ? (
        <div className="space-y-3 px-4 pb-4">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-9 w-full" />
          ))}
        </div>
      ) : !items?.length ? (
        <EmptyState
          icon={<Boxes size={18} strokeWidth={1.75} />}
          title="Aún no hay contenedores"
          description="Cuando crees o ejecutes un contenedor aparecerá aquí."
        />
      ) : (
        <ul className="pb-1.5">
          {items.map((c) => {
            const ports = c.ports.filter((p) => p.publicPort).slice(0, 2);
            return (
              <li
                key={c.id}
                className="mx-1.5 flex items-center gap-3 rounded-md px-2.5 py-2 transition-colors duration-120 hover:bg-surface-hover/60"
              >
                <StatusDot state={c.state} />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm text-fg">{c.name}</div>
                  <div className="truncate font-mono text-2xs text-fg-faint">{c.image}</div>
                </div>
                <div className="hidden gap-1 md:flex">
                  {ports.map((p) => (
                    <span
                      key={`${p.publicPort}-${p.privatePort}-${p.protocol}`}
                      className="rounded border border-line px-1.5 py-0.5 font-mono text-2xs text-fg-muted"
                    >
                      {portLabel(p)}
                    </span>
                  ))}
                </div>
                <div className="w-28 shrink-0 text-right">
                  <div className="text-xs text-fg-muted">{stateLabel(c.state)}</div>
                  <div className="text-2xs text-fg-faint">{formatRelative(c.created)}</div>
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </Card>
  );
}
