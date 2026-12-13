import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { BadgeCheck, Download, Search, Star } from "lucide-react";
import { Button, Dialog, Field, Input, Skeleton, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { usePulls } from "./pulls";

function useDebounced<T>(value: T, ms: number) {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

/**
 * Descargar una imagen: buscar en Docker Hub o escribir la referencia exacta
 * (sirve también para otros registros, p. ej. ghcr.io/usuario/app:1.0).
 */
export function PullImageDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const qc = useQueryClient();
  const start = usePulls((s) => s.start);
  const [name, setName] = useState("");
  const [tag, setTag] = useState("latest");
  const term = useDebounced(name.trim(), 400);

  // Si el usuario escribe una referencia completa, no tiene sentido buscar.
  // (con etiqueta, digest o registro propio, p. ej. ghcr.io/…).
  const looksLikeRef =
    term.includes(":") || term.includes("@") || (term.includes("/") && (term.split("/")[0] ?? "").includes("."));
  const search = useQuery({
    queryKey: qk.hubSearch(term),
    queryFn: () => api.images.searchHub(term),
    enabled: open && term.length >= 2 && !looksLikeRef,
    staleTime: 5 * 60_000,
  });

  const reset = () => {
    setName("");
    setTag("latest");
  };

  const reference = name.includes(":") || name.includes("@") || !tag.trim() ? name.trim() : `${name.trim()}:${tag.trim()}`;

  const submit = () => {
    if (!name.trim()) return;
    void start(reference, () => void qc.invalidateQueries({ queryKey: qk.docker }));
    onOpenChange(false);
    reset();
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        onOpenChange(o);
        if (!o) reset();
      }}
      className="max-w-lg"
      title="Descargar imagen"
      description="Busca en Docker Hub o escribe el nombre exacto. La descarga sigue aunque cierres esta ventana."
      footer={
        <>
          <span className="mr-auto truncate font-mono text-2xs text-fg-faint">{name.trim() && reference}</span>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancelar
          </Button>
          <Button variant="primary" icon={<Download size={14} />} disabled={!name.trim()} onClick={submit}>
            Descargar
          </Button>
        </>
      }
    >
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <div className="grid grid-cols-[minmax(0,1fr)_140px] gap-3">
          <Field label="Imagen">
            <div className="relative">
              <Search size={14} className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-faint" />
              <Input
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="nginx, postgres, redis…"
                className="pl-8"
              />
            </div>
          </Field>
          <Field label="Etiqueta">
            <Input
              value={tag}
              onChange={(e) => setTag(e.target.value)}
              placeholder="latest"
              className="font-mono"
              disabled={name.includes(":") || name.includes("@")}
            />
          </Field>
        </div>
        <button type="submit" hidden />
      </form>

      {term.length >= 2 && !looksLikeRef && (
        <div className="mt-4 overflow-hidden rounded-md border border-line">
          <div className="flex items-center justify-between border-b border-line px-3 py-1.5 text-2xs font-medium tracking-wide text-fg-faint uppercase">
            Docker Hub
            {search.isFetching && <Spinner size={12} />}
          </div>
          <div className="max-h-64 overflow-y-auto">
            {search.isLoading ? (
              <div className="space-y-2 p-3">
                {[0, 1, 2].map((i) => (
                  <Skeleton key={i} className="h-8 w-full" />
                ))}
              </div>
            ) : search.error ? (
              <p className="p-3 text-xs text-danger">{search.error.message}</p>
            ) : search.data?.length === 0 ? (
              <p className="p-3 text-xs text-fg-faint">Sin resultados en Docker Hub.</p>
            ) : (
              <ul>
                {search.data?.map((h) => (
                  <li key={h.name}>
                    <button
                      type="button"
                      aria-label={`Elegir ${h.name}`}
                      onClick={() => setName(h.name)}
                      className={cn(
                        "flex w-full items-start gap-3 border-b border-line px-3 py-2 text-left transition-colors last:border-b-0 hover:bg-surface-hover",
                        name === h.name && "bg-accent-muted",
                      )}
                    >
                      <div className="min-w-0 flex-1">
                        <p className="flex items-center gap-1.5 text-sm text-fg">
                          <span className="truncate">{h.name}</span>
                          {h.official && (
                            <span title="Imagen oficial" className="text-accent">
                              <BadgeCheck size={13} />
                            </span>
                          )}
                        </p>
                        {h.description && <p className="line-clamp-1 text-2xs text-fg-faint">{h.description}</p>}
                      </div>
                      <span className="flex shrink-0 items-center gap-1 text-2xs text-fg-faint tabular">
                        <Star size={11} />
                        {new Intl.NumberFormat("es", { notation: "compact" }).format(h.stars)}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      )}
    </Dialog>
  );
}
