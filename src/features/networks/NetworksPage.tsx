import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronRight, Link2, Network, Plus, Search, Trash2, Unlink } from "lucide-react";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  EmptyState,
  Field,
  IconButton,
  Input,
  Select,
  Skeleton,
  toast,
} from "@/components/ui";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { useEngineStatus } from "@/features/connection/useEngineStatus";
import { useContainers } from "@/features/containers/hooks";
import type { NetworkItem, NetworkMember } from "@/types";

const COLS = "grid-cols-[18px_minmax(0,1.6fr)_80px_minmax(0,1.2fr)_minmax(0,1.6fr)_72px]";

const DRIVER_HINT: Record<string, string> = {
  bridge: "Red privada entre contenedores",
  host: "Usa la red del equipo directamente",
  null: "Sin red",
};

export function NetworksPage() {
  const qc = useQueryClient();
  const { data: status } = useEngineStatus();
  const networks = useQuery({
    queryKey: qk.networks,
    queryFn: api.networks.list,
    enabled: status?.state === "connected",
    refetchInterval: 30_000,
  });

  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [connectTo, setConnectTo] = useState<NetworkItem | null>(null);
  const [toRemove, setToRemove] = useState<NetworkItem | null>(null);
  const [toDisconnect, setToDisconnect] = useState<{ net: NetworkItem; member: NetworkMember } | null>(null);

  const all = networks.data ?? [];
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return all;
    return all.filter((n) => n.name.toLowerCase().includes(q) || n.containers.some((c) => c.name.toLowerCase().includes(q)));
  }, [all, query]);

  const invalidate = () => void qc.invalidateQueries({ queryKey: qk.docker });

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-4 px-8 py-6">
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-64">
          <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filtrar por nombre o contenedor"
            className="pl-8"
            aria-label="Filtrar redes"
          />
        </div>
        <div className="flex-1" />
        <Button variant="primary" icon={<Plus size={14} />} onClick={() => setCreating(true)}>
          Nueva red
        </Button>
      </div>

      <div className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className={cn("grid items-center gap-4 border-b border-line px-4 py-2 text-2xs font-medium tracking-wide text-fg-faint uppercase", COLS)}>
          <span />
          <span>Red</span>
          <span>Driver</span>
          <span>Subred</span>
          <span>Contenedores</span>
          <span />
        </div>
        {networks.isPending ? (
          <div className="space-y-3 p-4">
            {[0, 1, 2].map((i) => (
              <Skeleton key={i} className="h-8 w-full" />
            ))}
          </div>
        ) : networks.error ? (
          <EmptyState title="No se pudo cargar la lista" description={networks.error.message} />
        ) : visible.length === 0 ? (
          <EmptyState icon={<Network size={18} />} title="Sin resultados" description="Ninguna red coincide con el filtro." />
        ) : (
          <ul>
            {visible.map((n) => {
              const expanded = open === n.id;
              return (
                <li key={n.id} className="border-b border-line last:border-b-0">
                  <div
                    onClick={() => setOpen(expanded ? null : n.id)}
                    className={cn("group grid cursor-pointer items-center gap-4 px-4 py-2.5 transition-colors hover:bg-surface-hover", COLS)}
                  >
                    <ChevronRight size={14} className={cn("text-fg-faint transition-transform", expanded && "rotate-90")} />
                    <div className="min-w-0">
                      <p className="flex items-center gap-2 text-sm text-fg">
                        <span className="truncate">{n.name}</span>
                        {n.builtin && <Badge>Docker</Badge>}
                        {n.internal && <Badge>sin internet</Badge>}
                      </p>
                      {n.composeProject && <p className="truncate text-2xs text-fg-faint">{n.composeProject}</p>}
                    </div>
                    <span className="text-xs text-fg-muted" title={DRIVER_HINT[n.driver]}>
                      {n.driver}
                    </span>
                    <span className="truncate font-mono text-xs text-fg-muted">{n.subnet ?? "—"}</span>
                    <span className="truncate text-xs text-fg-muted">
                      {n.containers.length ? n.containers.map((c) => c.name).join(", ") : <span className="text-fg-faint">—</span>}
                    </span>
                    <div className="flex justify-end gap-0.5" onClick={(e) => e.stopPropagation()}>
                      <IconButton
                        label="Conectar un contenedor"
                        disabled={n.driver === "host" || n.driver === "null"}
                        onClick={() => setConnectTo(n)}
                      >
                        <Link2 size={14} />
                      </IconButton>
                      <IconButton
                        label={
                          n.builtin
                            ? "Red de Docker: no se puede eliminar"
                            : n.containers.length
                              ? "Tiene contenedores conectados"
                              : "Eliminar"
                        }
                        disabled={n.builtin || n.containers.length > 0}
                        onClick={() => setToRemove(n)}
                        className="hover:text-danger"
                      >
                        <Trash2 size={14} />
                      </IconButton>
                    </div>
                  </div>
                  {expanded && (
                    <div className="selectable border-t border-line bg-subtle/60 px-11 py-3 text-xs">
                      <div className="grid grid-cols-[140px_minmax(0,1fr)] gap-x-4 gap-y-1.5">
                        <span className="text-fg-faint">ID</span>
                        <span className="font-mono break-all text-fg-muted">{n.id}</span>
                        <span className="text-fg-faint">Puerta de enlace</span>
                        <span className="font-mono text-fg">{n.gateway ?? "—"}</span>
                        <span className="text-fg-faint">Ámbito</span>
                        <span className="text-fg">{n.scope}</span>
                      </div>
                      <p className="mt-3 mb-1.5 text-2xs font-medium tracking-wide text-fg-faint uppercase">Conectados</p>
                      {n.containers.length === 0 ? (
                        <p className="text-fg-faint">Ningún contenedor.</p>
                      ) : (
                        <ul className="overflow-hidden rounded-md border border-line bg-surface">
                          {n.containers.map((c) => (
                            <li key={c.id} className="flex items-center gap-3 border-b border-line px-3 py-1.5 last:border-b-0">
                              <span className="min-w-0 flex-1 truncate text-fg">{c.name}</span>
                              <span className="font-mono text-fg-muted">{c.ipv4 ?? "—"}</span>
                              <IconButton
                                label="Desconectar"
                                onClick={() => setToDisconnect({ net: n, member: c })}
                                className="hover:text-danger"
                              >
                                <Unlink size={13} />
                              </IconButton>
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <CreateNetworkDialog open={creating} onOpenChange={setCreating} onCreated={invalidate} />
      <ConnectDialog net={connectTo} onClose={() => setConnectTo(null)} onDone={invalidate} />

      <ConfirmDialog
        open={!!toRemove}
        onOpenChange={(o) => !o && setToRemove(null)}
        title="Eliminar red"
        resource={toRemove ? `${toRemove.name} · ${toRemove.driver}` : ""}
        description="La red dejará de existir. Esta acción no se puede deshacer."
        confirmLabel="Eliminar"
        onConfirm={async () => {
          if (!toRemove) return;
          await api.networks.remove(toRemove.id);
          toast.success("Red eliminada", toRemove.name);
          invalidate();
        }}
      />

      <ConfirmDialog
        open={!!toDisconnect}
        onOpenChange={(o) => !o && setToDisconnect(null)}
        title="Desconectar contenedor"
        resource={toDisconnect ? `${toDisconnect.member.name} ✕ ${toDisconnect.net.name}` : ""}
        description="El contenedor perderá la conexión con esta red (y con los contenedores que solo están en ella). Podrás volver a conectarlo."
        confirmLabel="Desconectar"
        onConfirm={async () => {
          if (!toDisconnect) return;
          await api.networks.disconnect(toDisconnect.net.id, toDisconnect.member.id);
          toast.success(`${toDisconnect.member.name} desconectado de ${toDisconnect.net.name}`);
          invalidate();
        }}
      />
    </div>
  );
}

function Badge({ children }: { children: string }) {
  return <span className="shrink-0 rounded bg-subtle px-1.5 py-0.5 text-2xs text-fg-faint">{children}</span>;
}

function CreateNetworkDialog({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: () => void;
}) {
  const empty = { name: "", subnet: "", gateway: "", internal: false };
  const [f, setF] = useState(empty);
  const [error, setError] = useState<string | null>(null);
  const create = useMutation({
    mutationFn: () =>
      api.networks.create({
        name: f.name.trim(),
        driver: "bridge",
        subnet: f.subnet.trim() || null,
        gateway: f.gateway.trim() || null,
        internal: f.internal,
      }),
    onSuccess: () => {
      toast.success("Red creada", f.name.trim());
      onCreated();
      onOpenChange(false);
      setF(empty);
    },
    onError: (e) => setError(e.message),
  });
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        onOpenChange(o);
        if (!o) {
          setF(empty);
          setError(null);
        }
      }}
      dismissable={!create.isPending}
      title="Nueva red"
      description="Red privada (bridge): los contenedores conectados se ven entre sí por su nombre."
      footer={
        <>
          <Button variant="ghost" disabled={create.isPending} onClick={() => onOpenChange(false)}>
            Cancelar
          </Button>
          <Button variant="primary" loading={create.isPending} disabled={!f.name.trim()} onClick={() => create.mutate()}>
            Crear
          </Button>
        </>
      }
    >
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (f.name.trim()) create.mutate();
        }}
      >
        <Field label="Nombre">
          <Input autoFocus value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="mi-app" />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Subred (opcional)" hint="Si la dejas vacía, Docker elige una.">
            <Input className="font-mono" value={f.subnet} onChange={(e) => setF({ ...f, subnet: e.target.value })} placeholder="172.30.0.0/16" />
          </Field>
          <Field label="Puerta de enlace (opcional)">
            <Input className="font-mono" value={f.gateway} onChange={(e) => setF({ ...f, gateway: e.target.value })} placeholder="172.30.0.1" />
          </Field>
        </div>
        <Checkbox
          checked={f.internal}
          onChange={(internal) => setF({ ...f, internal })}
          label="Sin acceso a internet"
          description="Los contenedores solo podrán hablar entre ellos."
        />
        {error && <p className="text-xs text-danger">{error}</p>}
        <button type="submit" hidden />
      </form>
    </Dialog>
  );
}

function ConnectDialog({ net, onClose, onDone }: { net: NetworkItem | null; onClose: () => void; onDone: () => void }) {
  const { data: containers } = useContainers();
  const candidates = (containers ?? []).filter((c) => !net?.containers.some((m) => m.id === c.id));
  const [choice, setChoice] = useState("");
  const [error, setError] = useState<string | null>(null);
  const selected = choice || candidates[0]?.id || "";
  const connect = useMutation({
    mutationFn: () => api.networks.connect(net!.id, selected),
    onSuccess: () => {
      toast.success(`${candidates.find((c) => c.id === selected)?.name} conectado a ${net?.name}`);
      onDone();
      close();
    },
    onError: (e) => setError(e.message),
  });
  const close = () => {
    setChoice("");
    setError(null);
    onClose();
  };
  return (
    <Dialog
      open={!!net}
      onOpenChange={(o) => !o && close()}
      dismissable={!connect.isPending}
      title={`Conectar a ${net?.name ?? ""}`}
      description="El contenedor tendrá una interfaz más en esta red, sin perder las que ya tiene."
      footer={
        <>
          <Button variant="ghost" disabled={connect.isPending} onClick={close}>
            Cancelar
          </Button>
          <Button variant="primary" loading={connect.isPending} disabled={!selected} onClick={() => connect.mutate()}>
            Conectar
          </Button>
        </>
      }
    >
      {candidates.length === 0 ? (
        <p className="text-sm text-fg-muted">Todos los contenedores ya están conectados a esta red.</p>
      ) : (
        <Field label="Contenedor">
          <Select value={selected} onChange={(e) => setChoice(e.target.value)}>
            {candidates.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} ({c.state === "running" ? "en ejecución" : "detenido"})
              </option>
            ))}
          </Select>
        </Field>
      )}
      {error && <p className="mt-3 text-xs text-danger">{error}</p>}
    </Dialog>
  );
}
