import type { ReactNode } from "react";
import { Link } from "react-router";
import { ArrowUpRight } from "lucide-react";
import { Card, Skeleton } from "@/components/ui";
import { cn } from "@/lib/cn";

/** Tarjeta de métrica. Con `to` es también un acceso rápido a su sección. */
export function StatCard({
  to,
  icon,
  label,
  value,
  footer,
  loading,
}: {
  to?: string;
  icon: ReactNode;
  label: string;
  value: ReactNode;
  footer?: ReactNode;
  loading?: boolean;
}) {
  const card = (
    <Card
      className={cn(
        "h-full p-4 transition-colors duration-120",
        to && "group-hover:border-line-strong group-hover:bg-surface-hover/40",
      )}
    >
      <div className="flex items-center justify-between text-fg-faint">
        <span className="flex items-center gap-2 text-xs font-medium text-fg-muted">
          {icon}
          {label}
        </span>
        {to && (
          <ArrowUpRight size={14} className="opacity-0 transition-opacity duration-120 group-hover:opacity-100" />
        )}
      </div>
      <div className="mt-3 text-2xl font-semibold tracking-tight tabular">
        {loading ? <Skeleton className="h-8 w-16" /> : value}
      </div>
      <div className="mt-2 min-h-4 text-xs text-fg-faint">{loading ? <Skeleton className="h-3 w-28" /> : footer}</div>
    </Card>
  );

  if (!to) return card;
  return (
    <Link to={to} className="group block rounded-lg focus-visible:outline-offset-0">
      {card}
    </Link>
  );
}
