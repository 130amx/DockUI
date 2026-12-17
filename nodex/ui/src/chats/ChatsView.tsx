import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { Bot, Download, ExternalLink, FileText, MessagesSquare, RefreshCw, Sparkles } from "lucide-react";
import { Button, Card, CardHeader, Skeleton, Switch, toast } from "@/components/ui";
import { nk, nodexApi } from "../api";
import { findEntry, noteHref, useVaultTree } from "../hooks";
import type { SyncReport, TreeEntry } from "../types";
import { docklyBridge } from "./bridge";
import { ClaudeConnection } from "./ClaudeConnection";

const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

function summary(r: SyncReport): string {
  const parts = [];
  if (r.created) parts.push(`${r.created} nuevas`);
  if (r.updated) parts.push(`${r.updated} actualizadas`);
  if (r.unchanged) parts.push(`${r.unchanged} sin cambios`);
  if (r.failed) parts.push(`${r.failed} no se pudieron leer`);
  return parts.join(" · ") || "No había conversaciones";
}

/** Chats guardados como notas: DockUI por un lado y Claude por otro. */
export function ChatsView() {
  const qc = useQueryClient();
  const status = useQuery({ queryKey: nk.chats, queryFn: nodexApi.chatsStatus });
  const tree = useVaultTree();
  const refresh = () => qc.invalidateQueries({ queryKey: nk.all });

  const syncCode = useMutation({
    mutationFn: nodexApi.syncClaudeCode,
    onSuccess: (r) => {
      toast.success("Claude Code sincronizado", summary(r));
      void refresh();
    },
    onError: (e: Error) => toast.error("No se pudo sincronizar", e.message),
  });

  const importAi = useMutation({
    mutationFn: nodexApi.importClaudeAi,
    onSuccess: (r) => {
      toast.success("Exportación de claude.ai importada", summary(r));
      void refresh();
    },
    onError: (e: Error) => toast.error("No se pudo importar", e.message),
  });

  const pickExport = async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const file = await open({
      multiple: false,
      title: "Elige la exportación de claude.ai",
      filters: [{ name: "Exportación de claude.ai", extensions: ["zip", "json"] }],
    });
    if (typeof file === "string") importAi.mutate(file);
  };

  const st = status.data;
  return (
    <div className="mx-auto max-w-5xl px-8 py-8">
      <div className="flex items-center gap-3">
        <MessagesSquare size={20} className="text-knowledge" />
        <div>
          <h1 className="text-2xl font-semibold tracking-tight">Chats</h1>
          <p className="text-xs text-fg-faint">
            Tus conversaciones como notas: se pueden buscar, enlazar y aparecen en el grafo. Todo queda en tu PC.
          </p>
        </div>
      </div>

      <h2 className="mt-8 mb-3 flex items-center gap-2 text-sm font-medium text-fg">
        <Sparkles size={14} className="text-[#e07a52]" /> Claude
      </h2>
      <ClaudeConnection />
      <div className="mt-4 grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader
            title="Claude Code"
            description="Conversaciones de Claude Code y de las sesiones de código de la app de Claude, organizadas por proyecto."
          />
          <div className="space-y-3 px-4 pb-4">
            {status.isPending ? (
              <Skeleton className="h-10" />
            ) : !st?.claudeCodeAvailable ? (
              <p className="text-xs text-fg-faint">No se encontraron conversaciones de Claude Code en este PC.</p>
            ) : (
              <p className="text-xs text-fg-muted">
                <b className="text-fg tabular">{st.claudeCodeFound}</b> en tu PC ·{" "}
                <b className="text-fg tabular">{st.claudeCode}</b> guardadas en NodeX
                {st.claudeCodeSynced ? <> · última vez {fmt.format(st.claudeCodeSynced)}</> : null}
              </p>
            )}
            {st?.claudeCodeSynced != null && (
              <p className="text-2xs text-fg-faint">Se actualiza solo cada minuto mientras NodeX o DockUI están abiertos.</p>
            )}
            <Button
              variant="primary"
              size="sm"
              icon={<RefreshCw size={13} />}
              loading={syncCode.isPending}
              disabled={!st?.claudeCodeAvailable}
              onClick={() => syncCode.mutate()}
            >
              {st?.claudeCode ? "Sincronizar" : "Exportar mis chats de Claude Code"}
            </Button>
            <p className="text-2xs leading-relaxed text-fg-faint">
              Se guardan tus mensajes y las respuestas. De las herramientas que usó Claude queda una línea; sus resultados y
              los avisos internos no se copian. Las conversaciones pueden contener datos que pegaste (claves, rutas…).
            </p>
          </div>
        </Card>

        <Card>
          <CardHeader
            title="claude.ai y app de Claude"
            description="Los chats normales de Claude se guardan en la nube, no en tu PC. Llegan a NodeX de dos formas."
          />
          <div className="space-y-3 px-4 pb-4">
            <p className="text-xs font-medium text-fg">Desde ahora: un resumen de cada chat</p>
            <p className="text-xs text-fg-muted">
              Con NodeX conectado a Claude (arriba), Claude guarda un resumen de cada conversación en{" "}
              <code>Resúmenes de la app</code>.
            </p>
            <p className="pt-1 text-xs font-medium text-fg">Todo tu historial, completo</p>
            <ol className="list-decimal space-y-1 pl-4 text-xs text-fg-muted">
              <li>En claude.ai: Ajustes → Privacidad → Exportar datos.</li>
              <li>
                Te llegará un correo para descargar la exportación: un .zip o varios (los chats van en{" "}
                <code>conversations-000.zip</code>).
              </li>
              <li>
                Descárgalos en tu carpeta <b className="text-fg">Descargas</b>: NodeX los importa solos en un minuto. También
                puedes importar aquí <code>conversations-000.zip</code>. Uno más nuevo actualiza sin duplicar.
              </li>
              <li>
                También se importan tus proyectos, la memoria de Claude, los artefactos y los archivos que Claude creó en cada
                chat. Cada chat se enlaza con sus temas en <code>Chats/Temas</code>.
              </li>
            </ol>
            {st && st.claudeAi > 0 && (
              <p className="text-xs text-fg-muted">
                <b className="text-fg tabular">{st.claudeAi}</b> conversaciones importadas
              </p>
            )}
            <Button size="sm" icon={<Download size={13} />} loading={importAi.isPending} onClick={() => void pickExport()}>
              Importar exportación (.zip)
            </Button>
          </div>
        </Card>
      </div>
      <Recent tree={tree.data} dir="Chats/Claude" />

      <h2 className="mt-10 mb-3 flex items-center gap-2 text-sm font-medium text-fg">
        <Bot size={14} className="text-accent" /> DockUI
      </h2>
      <DocklyCard saved={st?.dockly ?? 0} onSaved={refresh} />
      <Recent tree={tree.data} dir="Chats/DockUI" />
    </div>
  );
}

function DocklyCard({ saved, onSaved }: { saved: number; onSaved: () => void }) {
  const bridge = docklyBridge();
  const [auto, setAuto] = useState(() => bridge?.autoSave() ?? false);
  const importAll = useMutation({
    mutationFn: () => nodexApi.saveDocklyChats(bridge?.chats() ?? []),
    onSuccess: (r) => {
      toast.success("Chats de DockUI guardados", summary(r));
      onSaved();
    },
    onError: (e: Error) => toast.error("No se pudieron guardar", e.message),
  });

  return (
    <Card>
      <CardHeader title="Chat de DockUI" description="Conversaciones con tus modelos locales (Ollama) desde el Chat de DockUI." />
      <div className="space-y-3 px-4 pb-4">
        <p className="text-xs text-fg-muted">
          <b className="text-fg tabular">{saved}</b> {saved === 1 ? "conversación guardada" : "conversaciones guardadas"}
        </p>
        {bridge ? (
          <>
            <div className="flex items-center justify-between gap-3 rounded-md border border-line bg-subtle px-3 py-2">
              <span className="text-xs text-fg-muted">Guardar cada conversación automáticamente al terminar la respuesta</span>
              <Switch
                label="Guardar chats automáticamente"
                checked={auto}
                onChange={(v) => {
                  bridge.setAutoSave(v);
                  setAuto(v);
                }}
              />
            </div>
            <Button size="sm" icon={<Download size={13} />} loading={importAll.isPending} onClick={() => importAll.mutate()}>
              Guardar ahora las {bridge.chats().length} conversaciones del Chat
            </Button>
          </>
        ) : (
          <p className="text-2xs text-fg-faint">
            DockUI guarda aquí sus conversaciones al terminar cada respuesta (se activa en DockUI → NodeX → Chats).
          </p>
        )}
      </div>
    </Card>
  );
}

/** Últimas conversaciones guardadas bajo `dir`. */
function Recent({ tree, dir }: { tree?: TreeEntry[]; dir: string }) {
  const navigate = useNavigate();
  const root = findEntry(tree, dir);
  if (!root) return null;
  const notes: TreeEntry[] = [];
  const walk = (es: TreeEntry[]) =>
    es.forEach((e) => {
      if (e.kind === "folder") walk(e.children);
      else if (e.kind === "note") notes.push(e);
    });
  walk(root.children);
  // Las conversaciones empiezan por fecha; los índices (sin fecha) se listan aparte.
  const chats = notes.filter((n) => /^\d{4}-\d{2}-\d{2} /.test(n.name)).sort((a, b) => b.modified - a.modified).slice(0, 8);
  const hub = `${dir === "Chats/Claude" ? "Chats/Claude/Claude Code" : dir}.md`;
  if (chats.length === 0) return null;
  return (
    <Card className="mt-4">
      <CardHeader
        title="Recientes"
        action={
          findEntry(tree, hub) ? (
            <Button variant="ghost" size="sm" icon={<ExternalLink size={12} />} onClick={() => navigate(noteHref(hub))}>
              Ver índice
            </Button>
          ) : undefined
        }
      />
      <ul className="pb-2">
        {chats.map((n) => (
          <li key={n.path}>
            <button
              onClick={() => navigate(noteHref(n.path))}
              className="flex w-full items-center gap-3 px-4 py-1.5 text-left transition-colors hover:bg-surface-hover"
            >
              <FileText size={14} className="shrink-0 text-fg-faint" />
              <span className="min-w-0 flex-1 truncate text-sm text-fg">{n.name.slice(11)}</span>
              <span className="shrink-0 text-2xs text-fg-faint">{n.path.split("/").slice(-2, -1)[0]}</span>
              <span className="shrink-0 text-2xs text-fg-faint tabular">{n.name.slice(0, 10)}</span>
            </button>
          </li>
        ))}
      </ul>
    </Card>
  );
}
