import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Monitor, Moon, RefreshCw, Sun } from "lucide-react";
import { nodexApi, useNodexStatus, useOpenVault } from "@nodex/index";
import { Button, Card, CardHeader, Skeleton, Switch } from "@/components/ui";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";
import { cn } from "@/lib/cn";
import { useUi, type ThemePreference } from "@/stores/ui";
import { useNodexApp } from "@/features/nodex-app/store";
import type { Settings } from "@/types";

const options: { value: ThemePreference; label: string; icon: React.ReactNode }[] = [
  { value: "dark", label: "Oscuro", icon: <Moon size={14} /> },
  { value: "light", label: "Claro", icon: <Sun size={14} /> },
  { value: "system", label: "Sistema", icon: <Monitor size={14} /> },
];


function Row({ title, description, control }: { title: string; description: string; control: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 px-4 pb-4">
      <div>
        <div className="text-sm text-fg">{title}</div>
        <div className="mt-0.5 text-xs text-fg-faint">{description}</div>
      </div>
      {control}
    </div>
  );
}

export function SettingsPage() {
  const theme = useUi((s) => s.theme);
  const setTheme = useUi((s) => s.setTheme);
  const advanced = useUi((s) => s.advanced);
  const setAdvanced = useUi((s) => s.setAdvanced);
  const huggingFace = useUi((s) => s.huggingFace);
  const setHuggingFace = useUi((s) => s.setHuggingFace);
  const nodex = useUi((s) => s.nodex);
  const setNodex = useUi((s) => s.setNodex);
  const nodexApp = useNodexApp((s) => s.app);
  const checkingNodex = useNodexApp((s) => s.checking);
  const refreshNodex = useNodexApp((s) => s.refresh);
  const qc = useQueryClient();

  const settings = useQuery({ queryKey: qk.settings, queryFn: api.settings.get });
  const save = useMutation({
    mutationFn: api.settings.set,
    onSuccess: (s) => qc.setQueryData(qk.settings, s),
  });
  const update = (patch: Partial<Settings>) => settings.data && save.mutate({ ...settings.data, ...patch });

  return (
    <div className="mx-auto max-w-3xl space-y-3 px-6 py-6 lg:px-8">
      <h1 className="mb-6 text-2xl font-semibold tracking-tight">Ajustes</h1>

      <Card>
        <CardHeader title="Apariencia" description="Elige el tema de la interfaz." />
        <div className="flex gap-2 px-4 pb-4">
          {options.map((o) => (
            <button
              key={o.value}
              onClick={() => setTheme(o.value)}
              aria-pressed={theme === o.value}
              className={cn(
                "flex h-9 flex-1 items-center justify-center gap-2 rounded-md border text-sm transition-colors duration-120",
                theme === o.value
                  ? "border-accent bg-accent-muted text-fg"
                  : "border-line text-fg-muted hover:border-line-strong hover:text-fg",
              )}
            >
              {o.icon}
              {o.label}
            </button>
          ))}
        </div>
      </Card>

      <Card>
        <CardHeader title="Docker" description="Cómo se comporta DockUI con Docker Engine." />
        <Row
          title="Iniciar Docker automáticamente"
          description="Si Docker Desktop no está en ejecución al abrir DockUI, se abre por ti."
          control={
            settings.data ? (
              <Switch
                label="Iniciar Docker automáticamente"
                checked={settings.data.autoStartDocker}
                disabled={save.isPending}
                onChange={(v) => update({ autoStartDocker: v })}
              />
            ) : (
              <Skeleton className="h-5 w-9 rounded-full" />
            )
          }
        />
        {(settings.error || save.error) && (
          <p className="px-4 pb-4 text-xs text-danger">{(settings.error ?? save.error)?.message}</p>
        )}
      </Card>

      <Card>
        <CardHeader title="Opciones avanzadas" description="Para quien quiere más control sobre Docker." />
        <Row
          title="Mostrar secciones avanzadas"
          description="Añade Imágenes, Volúmenes, Redes y Terminal a la barra lateral."
          control={<Switch label="Mostrar secciones avanzadas" checked={advanced} onChange={setAdvanced} />}
        />
      </Card>

      <Card>
        <CardHeader title="Extensiones" description="Paquetes opcionales. Actívalos solo si los necesitas." />
        <Row
          title="Hugging Face"
          description="Añade un apartado para buscar modelos de IA en Hugging Face y descargarlos a tu contenedor Ollama. Aparecerán en el Chat."
          control={<Switch label="Extensión Hugging Face" checked={huggingFace} onChange={setHuggingFace} />}
        />
        <Row
          title="NodeX"
          description={
            nodexApp?.installed === false
              ? "Necesita la app NodeX instalada. Instálala y vuelve aquí: se detecta sola."
              : "Muestra tus notas de NodeX dentro de DockUI. Usa la misma carpeta que la app NodeX y la de Claude: lo que cambies en una se ve en las demás. Funciona aunque Docker esté apagado."
          }
          control={
            nodexApp?.installed === false ? (
              <Button size="sm" variant="ghost" icon={<RefreshCw size={13} />} loading={checkingNodex} onClick={() => void refreshNodex()}>
                Comprobar
              </Button>
            ) : (
              <Switch label="Extensión NodeX" checked={nodex} disabled={!nodexApp} onChange={setNodex} />
            )
          }
        />
        {nodex && nodexApp?.installed && (
          <>
            <ChatReadsNodexRow />
            <VaultRow />
          </>
        )}
      </Card>
    </div>
  );
}

/** El Chat consulta las notas antes de responder. */
function ChatReadsNodexRow() {
  const on = useUi((s) => s.chatReadsNodex);
  const set = useUi((s) => s.setChatReadsNodex);
  return (
    <Row
      title="El Chat lee tus notas"
      description="Antes de responder, el Chat busca en NodeX las notas relacionadas con tu pregunta y se las pasa al modelo. Debajo de la respuesta verás qué notas usó. Todo se queda en tu PC."
      control={<Switch label="El Chat lee tus notas" checked={on} onChange={set} />}
    />
  );
}

/** Ubicación del vault de NodeX. */
function VaultRow() {
  const { data } = useNodexStatus();
  const { open, pick } = useOpenVault();
  return (
    <div className="mx-4 mb-4 flex items-center gap-3 rounded-md border border-line bg-subtle px-3 py-2.5">
      <FolderOpen size={15} className="shrink-0 text-fg-faint" />
      <div className="min-w-0 flex-1">
        <div className="text-xs text-fg-faint">Carpeta de notas</div>
        <div className="truncate font-mono text-xs text-fg" title={data?.vault ?? undefined}>
          {data?.vault ?? (data?.missing ? "La carpeta configurada ya no existe" : "Sin elegir (se te pedirá al abrir NodeX)")}
        </div>
      </div>
      {data?.vault && (
        <Button size="sm" variant="ghost" onClick={() => void nodexApi.reveal("")}>
          Mostrar
        </Button>
      )}
      <Button size="sm" loading={open.isPending} onClick={() => void pick()}>
        {data?.vault ? "Cambiar" : "Elegir"}
      </Button>
    </div>
  );
}
