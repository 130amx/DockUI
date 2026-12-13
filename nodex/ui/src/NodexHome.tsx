import { useNavigate } from "react-router";
import {
  CalendarDays,
  ExternalLink,
  FilePlus2,
  FileText,
  Folder,
  FolderPlus,
  Star,
} from "lucide-react";
import {
  Button,
  Card,
  CardHeader,
  IconButton,
  Skeleton,
  toast,
} from "@/components/ui";
import { nodexApi } from "./api";
import { formatBytes } from "@/lib/format";
import type { EntryBrief } from "./types";
import {
  freeFolderName,
  noteHref,
  useNodexActions,
  useNodexHome,
  useVaultTree,
} from "./hooks";
import { useNodexUi } from "./store";

const rel = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
function ago(ms: number) {
  const s = (ms - Date.now()) / 1000;
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31536000],
    ["month", 2592000],
    ["day", 86400],
    ["hour", 3600],
    ["minute", 60],
  ];
  for (const [u, sec] of units)
    if (Math.abs(s) >= sec) return rel.format(Math.round(s / sec), u);
  return "ahora mismo";
}

export function NodexHome() {
  const home = useNodexHome();
  const tree = useVaultTree();
  const actions = useNodexActions();
  const navigate = useNavigate();
  const setExpanded = useNodexUi((s) => s.setExpanded);

  const openEntry = (e: EntryBrief) => {
    if (e.kind === "note") navigate(noteHref(e.path));
    else if (e.kind === "folder") {
      // Desplegar la carpeta (y sus padres) en el explorador.
      const parts = e.path.split("/");
      parts.forEach((_, i) =>
        setExpanded(parts.slice(0, i + 1).join("/"), true),
      );
      useNodexUi.setState({ explorerOpen: true });
    } else void actions.reveal(e.path);
  };

  if (home.isPending) {
    return (
      <div className="mx-auto max-w-5xl space-y-4 px-8 py-8">
        <Skeleton className="h-8 w-64" />
        <div className="grid grid-cols-4 gap-3">
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} className="h-20" />
          ))}
        </div>
      </div>
    );
  }
  if (home.error || !home.data)
    return <p className="p-8 text-sm text-danger">{home.error?.message}</p>;
  const h = home.data;

  return (
    <div className="mx-auto max-w-5xl px-8 py-8">
      {/* Título y acciones: si no caben en una fila, las acciones bajan juntas
          (antes se partían botón a botón). */}
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
        <div className="min-w-[200px] flex-1">
          <h1 className="text-2xl font-semibold tracking-tight">
            {h.vaultName}
          </h1>
          <p
            className="mt-1 truncate font-mono text-xs text-fg-faint"
            title={h.vaultPath}
          >
            {h.vaultPath}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <IconButton
            label="Abrir en el Explorador de Windows"
            onClick={() => void actions.reveal("")}
          >
            <ExternalLink size={14} />
          </IconButton>
          <Button
            size="sm"
            icon={<CalendarDays size={13} />}
            onClick={() =>
              void nodexApi.dailyNote().then(
                (p) => navigate(noteHref(p)),
                (e: Error) =>
                  toast.error("No se pudo abrir la nota diaria", e.message),
              )
            }
          >
            Hoy
          </Button>
          <Button
            size="sm"
            icon={<FolderPlus size={13} />}
            onClick={() =>
              actions.createFolder.mutate({
                dir: "",
                name: freeFolderName(tree.data, ""),
              })
            }
          >
            Nueva carpeta
          </Button>
          <Button
            variant="primary"
            size="sm"
            icon={<FilePlus2 size={13} />}
            onClick={() => actions.createNote.mutate({ dir: "" })}
          >
            Nueva nota
          </Button>
        </div>
      </div>

      <div className="mt-6 grid grid-cols-2 gap-3 md:grid-cols-4">
        <Stat label="Notas" value={h.notes} />
        <Stat label="Carpetas" value={h.folders} />
        <Stat label="Adjuntos y archivos" value={h.files} />
        <Stat label="Tamaño" value={formatBytes(h.totalSize)} />
      </div>

      <div className="mt-6 grid gap-4 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card>
          <CardHeader title="Modificadas recientemente" />
          {h.recent.length === 0 ? (
            <p className="px-4 pb-4 text-xs text-fg-faint">
              Todavía no hay notas.
            </p>
          ) : (
            <ul className="pb-2">
              {h.recent.map((e) => (
                <EntryRow
                  key={e.path}
                  e={e}
                  meta={ago(e.modified)}
                  onOpen={openEntry}
                />
              ))}
            </ul>
          )}
        </Card>

        <div className="space-y-4">
          <Card>
            <CardHeader
              title="Favoritos"
              description={
                h.favorites.length
                  ? undefined
                  : "Marca notas o carpetas con clic derecho → Añadir a favoritos."
              }
            />
            {h.favorites.length > 0 && (
              <ul className="pb-2">
                {h.favorites.map((e) => (
                  <EntryRow key={e.path} e={e} star onOpen={openEntry} />
                ))}
              </ul>
            )}
          </Card>
          <Card>
            <CardHeader title="Carpetas" />
            {h.topFolders.length === 0 ? (
              <p className="px-4 pb-4 text-xs text-fg-faint">
                Sin carpetas. Organiza tus notas por proyectos o temas.
              </p>
            ) : (
              <ul className="pb-2">
                {h.topFolders.map((f) => (
                  <EntryRow
                    key={f.path}
                    e={{
                      path: f.path,
                      name: f.name,
                      kind: "folder",
                      folder: "",
                      modified: 0,
                    }}
                    meta={`${f.notes} ${f.notes === 1 ? "nota" : "notas"}`}
                    onOpen={openEntry}
                  />
                ))}
              </ul>
            )}
          </Card>
        </div>
      </div>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: number | string }) {
  return (
    <Card className="px-4 py-3.5">
      <div className="text-2xs tracking-wide text-fg-faint uppercase">
        {label}
      </div>
      <div className="mt-1 text-xl font-semibold tabular text-fg">{value}</div>
    </Card>
  );
}

function EntryRow({
  e,
  meta,
  star,
  onOpen,
}: {
  e: EntryBrief;
  meta?: string;
  star?: boolean;
  onOpen: (e: EntryBrief) => void;
}) {
  const Icon = e.kind === "folder" ? Folder : FileText;
  return (
    <li>
      <button
        onClick={() => onOpen(e)}
        className="flex w-full items-center gap-3 px-4 py-1.5 text-left transition-colors hover:bg-surface-hover"
      >
        <Icon size={14} className="shrink-0 text-fg-faint" />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm text-fg">{e.name}</span>
          {e.folder && (
            <span className="block truncate text-2xs text-fg-faint">
              {e.folder}
            </span>
          )}
        </span>
        {star && (
          <Star size={11} className="shrink-0 fill-current text-knowledge" />
        )}
        {meta && (
          <span className="shrink-0 text-2xs text-fg-faint">{meta}</span>
        )}
      </button>
    </li>
  );
}
