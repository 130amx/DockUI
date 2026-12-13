import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plug, Unplug } from "lucide-react";
import { Button, Card, CardHeader, Skeleton, toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";

/**
 * Conecta NodeX con Claude Code (servidor MCP + consulta antes de cada
 * pregunta) y, si está instalada, con la app de Claude de escritorio.
 */
export function ClaudeConnection() {
  const qc = useQueryClient();
  const status = useQuery({ queryKey: nk.claude, queryFn: nodexApi.claudeStatus });
  const onDone = (msg: string) => (s: unknown) => {
    qc.setQueryData(nk.claude, s);
    toast.success(msg, "Se aplica en las sesiones de Claude Code que abras a partir de ahora. La app de Claude, al reiniciarla.");
  };
  const install = useMutation({
    mutationFn: nodexApi.claudeInstall,
    onSuccess: onDone("NodeX conectado con Claude"),
    onError: (e: Error) => toast.error("No se pudo conectar", e.message),
  });
  const uninstall = useMutation({
    mutationFn: nodexApi.claudeUninstall,
    onSuccess: onDone("NodeX desconectado de Claude"),
    onError: (e: Error) => toast.error("No se pudo desconectar", e.message),
  });

  const st = status.data;
  // Conectado = todo lo que hay en este PC está registrado.
  const connected = !!st && st.mcpInstalled && st.hookInstalled && (!st.desktopFound || st.desktopInstalled);
  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            Conectar con Claude
            {st && (
              <span
                className={cn(
                  "flex items-center gap-1.5 rounded-full px-2 py-0.5 text-2xs font-normal",
                  connected ? "bg-success/12 text-success" : "bg-subtle text-fg-faint",
                )}
              >
                <span className={cn("size-1.5 rounded-full", connected ? "bg-success" : "bg-fg-faint")} />
                {connected ? "Conectado" : "Sin conectar"}
              </span>
            )}
          </span>
        }
        description="Claude Code y la app de Claude consultan tus notas y chats, y pueden buscar, leer y crear notas cuando se lo pidas."
      />
      <div className="space-y-3 px-4 pb-4">
        <ul className="space-y-1 text-xs text-fg-muted">
          <li>
            · <b className="text-fg">Antes de cada pregunta</b>, busca en NodeX y le pasa a Claude las notas relacionadas (si no hay
            ninguna, no añade nada).
          </li>
          <li>
            · <b className="text-fg">Herramientas</b> para buscar, leer y listar notas y chats, crear notas o añadir al final de una.
            Nunca borra ni reescribe.
          </li>
          <li>
            · <b className="text-fg">App de Claude de escritorio</b>
            {st && (st.desktopFound ? "" : " (no está instalada en este PC)")}: además de leer tus notas, al terminar cada
            conversación guarda un resumen en <code>Chats/Claude/claude.ai</code>, porque la app no guarda los chats en tu PC.
            Reinicia la app de Claude después de conectar.
          </li>
        </ul>
        {status.isPending ? (
          <Skeleton className="h-8 w-40" />
        ) : !st?.claudeFound && !st?.desktopFound ? (
          <p className="text-xs text-fg-faint">No se encontró Claude Code ni la app de Claude en este PC.</p>
        ) : connected ? (
          <Button size="sm" icon={<Unplug size={13} />} loading={uninstall.isPending} onClick={() => uninstall.mutate()}>
            Desconectar
          </Button>
        ) : !st.sourceAvailable ? (
          <p className="text-xs text-danger">Falta nodex-mcp junto a la aplicación: reinstala NodeX.</p>
        ) : (
          <Button variant="primary" size="sm" icon={<Plug size={13} />} loading={install.isPending} onClick={() => install.mutate()}>
            Conectar
          </Button>
        )}
        <p className="text-2xs leading-relaxed text-fg-faint">
          Añade el servidor «nodex» a <code>~/.claude.json</code> y a <code>claude_desktop_config.json</code> de la app de Claude, y un
          hook a <code>~/.claude/settings.json</code>. Antes guarda una copia de cada uno (<code>.nodex-backup</code>), y al desconectar
          quita solo lo de NodeX.
        </p>
      </div>
    </Card>
  );
}
