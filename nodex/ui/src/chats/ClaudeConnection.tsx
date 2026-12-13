import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plug, Unplug } from "lucide-react";
import { Button, Card, CardHeader, Skeleton, toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";

/** Conecta NodeX con Claude Code: servidor MCP + consulta antes de cada pregunta. */
export function ClaudeConnection() {
  const qc = useQueryClient();
  const status = useQuery({ queryKey: nk.claude, queryFn: nodexApi.claudeStatus });
  const onDone = (msg: string) => (s: unknown) => {
    qc.setQueryData(nk.claude, s);
    toast.success(msg, "Se aplica en las sesiones de Claude Code que abras a partir de ahora.");
  };
  const install = useMutation({
    mutationFn: nodexApi.claudeInstall,
    onSuccess: onDone("NodeX conectado con Claude Code"),
    onError: (e: Error) => toast.error("No se pudo conectar", e.message),
  });
  const uninstall = useMutation({
    mutationFn: nodexApi.claudeUninstall,
    onSuccess: onDone("NodeX desconectado de Claude Code"),
    onError: (e: Error) => toast.error("No se pudo desconectar", e.message),
  });

  const st = status.data;
  const connected = !!st && st.mcpInstalled && st.hookInstalled;
  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            Conectar con Claude Code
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
        description="Claude consulta tus notas y chats antes de responder, y puede buscar, leer y crear notas cuando se lo pidas."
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
        </ul>
        {status.isPending ? (
          <Skeleton className="h-8 w-40" />
        ) : !st?.claudeFound ? (
          <p className="text-xs text-fg-faint">No se encontró Claude Code en este PC.</p>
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
          Añade el servidor «nodex» a <code>~/.claude.json</code> y un hook a <code>~/.claude/settings.json</code>. Antes guarda una
          copia de los dos (<code>.nodex-backup</code>), y al desconectar quita solo lo de NodeX.
        </p>
      </div>
    </Card>
  );
}
