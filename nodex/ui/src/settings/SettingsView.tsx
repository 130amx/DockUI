import { useEffect, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Monitor, Moon, Settings, Sun } from "lucide-react";
import { Button, Card, CardHeader, Input, Select, Skeleton, toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";
import { isStandalone } from "../base";
import { ClaudeConnection } from "../chats/ClaudeConnection";
import { useNodexStatus, useOpenVault } from "../hooks";
import { useNodexUi, type NodexTheme } from "../store";
import type { NodexSettings } from "../types";

/** Ajustes de NodeX. Los de las carpetas se comparten con DockUI y nodex-mcp. */
export function SettingsView() {
  const status = useNodexStatus();
  const vault = useOpenVault();

  return (
    <div className="mx-auto max-w-3xl px-8 py-8">
      <div className="flex items-center gap-3">
        <Settings size={20} className="text-knowledge" />
        <h1 className="text-2xl font-semibold tracking-tight">Ajustes de NodeX</h1>
      </div>

      <div className="mt-8 space-y-4">
        <Card>
          <CardHeader title="Carpeta de notas" description="Tus notas son archivos .md normales en esta carpeta: puedes abrirlas con cualquier editor." />
          <div className="flex flex-wrap items-center gap-2 px-4 pb-4">
            <code className="min-w-0 flex-1 truncate rounded-md bg-subtle px-2.5 py-1.5 text-xs text-fg-muted" title={status.data?.vault ?? ""}>
              {status.data?.vault ?? "—"}
            </code>
            <Button size="sm" icon={<FolderOpen size={13} />} loading={vault.open.isPending} onClick={() => void vault.pick()}>
              Cambiar…
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void nodexApi.reveal("")}>
              Abrir en el Explorador
            </Button>
          </div>
        </Card>

        <FoldersCard />

        {isStandalone() && <ThemeCard />}

        <ClaudeConnection />

        <Card>
          <CardHeader title="Atajos de teclado" />
          <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 px-4 pb-4 text-xs">
            <Shortcut keys="Ctrl P">Paleta de comandos</Shortcut>
            <Shortcut keys="Ctrl K">Buscar en las notas</Shortcut>
            <Shortcut keys="Ctrl E">Cambiar entre editar y leer</Shortcut>
            <Shortcut keys="Ctrl S">Guardar ahora (también se guarda solo)</Shortcut>
            <Shortcut keys="Ctrl F">Buscar dentro de la nota</Shortcut>
            <Shortcut keys="[[">Enlazar otra nota</Shortcut>
          </dl>
        </Card>
      </div>
    </div>
  );
}

function FoldersCard() {
  const qc = useQueryClient();
  const settings = useQuery({ queryKey: nk.settings, queryFn: nodexApi.settings });
  const templates = useQuery({ queryKey: nk.templates, queryFn: nodexApi.templates });
  const [form, setForm] = useState<NodexSettings | null>(null);
  useEffect(() => {
    if (settings.data) setForm(settings.data);
  }, [settings.data]);

  const save = useMutation({
    mutationFn: nodexApi.setSettings,
    onSuccess: (s) => {
      qc.setQueryData(nk.settings, s);
      void qc.invalidateQueries({ queryKey: nk.templates });
      toast.success("Ajustes guardados");
    },
    onError: (e: Error) => toast.error("No se pudieron guardar", e.message),
  });

  const changed = !!form && !!settings.data && JSON.stringify(form) !== JSON.stringify(settings.data);
  return (
    <Card>
      <CardHeader
        title="Plantillas y nota diaria"
        description={
          <>
            Una plantilla es una nota normal. Al usarla se rellenan {"{{title}}"}, {"{{date}}"}, {"{{time}}"}, {"{{weekday}}"} y{" "}
            {"{{date:%d/%m/%Y}}"}.
          </>
        }
      />
      {!form ? (
        <Skeleton className="mx-4 mb-4 h-24" />
      ) : (
        <div className="space-y-3 px-4 pb-4">
          <Row label="Carpeta de plantillas">
            <Input value={form.templatesDir} onChange={(e) => setForm({ ...form, templatesDir: e.target.value })} placeholder="Plantillas" />
          </Row>
          <Row label="Carpeta del diario" hint="Vacía = raíz del vault">
            <Input value={form.dailyDir} onChange={(e) => setForm({ ...form, dailyDir: e.target.value })} placeholder="Diario" />
          </Row>
          <Row label="Plantilla del diario">
            <Select value={form.dailyTemplate} onChange={(e) => setForm({ ...form, dailyTemplate: e.target.value })}>
              <option value="">Ninguna (solo la fecha)</option>
              {(templates.data ?? []).map((t) => (
                <option key={t.path} value={t.path}>
                  {t.name}
                </option>
              ))}
            </Select>
          </Row>
          <div className="flex justify-end gap-2 pt-1">
            {changed && (
              <Button size="sm" variant="ghost" onClick={() => setForm(settings.data!)}>
                Descartar
              </Button>
            )}
            <Button size="sm" variant="primary" disabled={!changed} loading={save.isPending} onClick={() => save.mutate(form)}>
              Guardar
            </Button>
          </div>
        </div>
      )}
    </Card>
  );
}

function ThemeCard() {
  const theme = useNodexUi((s) => s.theme);
  const setTheme = useNodexUi((s) => s.setTheme);
  const options: { value: NodexTheme; label: string; icon: ReactNode }[] = [
    { value: "system", label: "Sistema", icon: <Monitor size={14} /> },
    { value: "light", label: "Claro", icon: <Sun size={14} /> },
    { value: "dark", label: "Oscuro", icon: <Moon size={14} /> },
  ];
  return (
    <Card>
      <CardHeader title="Apariencia" />
      <div className="flex gap-2 px-4 pb-4" role="radiogroup" aria-label="Tema">
        {options.map((o) => (
          <button
            key={o.value}
            role="radio"
            aria-checked={theme === o.value}
            onClick={() => setTheme(o.value)}
            className={cn(
              "flex items-center gap-2 rounded-md border px-3 py-1.5 text-xs transition-colors",
              theme === o.value ? "border-knowledge/60 bg-knowledge/10 text-fg" : "border-line text-fg-muted hover:text-fg",
            )}
          >
            {o.icon}
            {o.label}
          </button>
        ))}
      </div>
    </Card>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="grid grid-cols-[180px_1fr] items-center gap-3 text-xs">
      <span className="text-fg-muted">
        {label}
        {hint && <span className="block text-2xs text-fg-faint">{hint}</span>}
      </span>
      {children}
    </label>
  );
}

function Shortcut({ keys, children }: { keys: string; children: ReactNode }) {
  return (
    <>
      <dt>
        <kbd className="rounded border border-line px-1.5 py-0.5 font-mono text-2xs text-fg-muted">{keys}</kbd>
      </dt>
      <dd className="text-fg-muted">{children}</dd>
    </>
  );
}
