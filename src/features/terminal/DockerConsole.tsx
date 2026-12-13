import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { CornerDownLeft, Square, Trash2 } from "lucide-react";
import { Button, ConfirmDialog, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import { qk } from "@/lib/query-keys";

interface Entry {
  key: number;
  command: string;
  lines: { stream: string; text: string }[];
  code: number | null | undefined; // undefined = en curso
  error?: string;
}

const HISTORY_KEY = "dockly-cli-history";
const MAX_OUTPUT = 3000;
let nextKey = 0;

const EXAMPLES = ["docker ps -a", "docker images", "docker system df", "docker compose ls", "docker stats --no-stream"];

/**
 * Consola de comandos Docker. Ejecuta la CLI `docker` sin shell (ver backend).
 * Los comandos que borran o detienen algo piden confirmación.
 */
export function DockerConsole() {
  const qc = useQueryClient();
  const [entries, setEntries] = useState<Entry[]>([]);
  const [input, setInput] = useState("");
  const [history, setHistory] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(HISTORY_KEY) ?? "[]") as string[];
    } catch {
      return [];
    }
  });
  const [cursor, setCursor] = useState<number | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const stopRef = useRef<(() => Promise<void>) | null>(null);
  const out = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const running = entries.some((e) => e.code === undefined);

  useEffect(() => {
    if (out.current) out.current.scrollTop = out.current.scrollHeight;
  }, [entries]);

  const patch = (key: number, f: (e: Entry) => Entry) => setEntries((all) => all.map((e) => (e.key === key ? f(e) : e)));

  const execute = async (command: string) => {
    const key = ++nextKey;
    setEntries((all) => [...all.slice(-30), { key, command, lines: [], code: undefined }]);
    const h = [command, ...history.filter((x) => x !== command)].slice(0, 50);
    setHistory(h);
    localStorage.setItem(HISTORY_KEY, JSON.stringify(h));
    setInput("");
    setCursor(null);
    try {
      stopRef.current = await api.terminal.run(command, (e) => {
        if (e.type === "line") {
          patch(key, (en) => ({
            ...en,
            lines: en.lines.length >= MAX_OUTPUT ? en.lines : [...en.lines, { stream: e.stream, text: e.text }],
          }));
        } else if (e.type === "exit") {
          patch(key, (en) => ({ ...en, code: e.code }));
          stopRef.current = null;
          // El comando puede haber cambiado cosas: refrescar las vistas.
          void qc.invalidateQueries({ queryKey: qk.docker });
          setTimeout(() => inputRef.current?.focus(), 0);
        } else {
          patch(key, (en) => ({ ...en, code: null, error: e.message }));
          stopRef.current = null;
        }
      });
    } catch (e) {
      patch(key, (en) => ({ ...en, code: null, error: (e as Error).message }));
    }
  };

  const submit = async () => {
    const command = input.trim();
    if (!command || running) return;
    setCheckError(null);
    try {
      const destructive = await api.terminal.check(command);
      if (destructive) setConfirm(command);
      else void execute(command);
    } catch (e) {
      setCheckError((e as Error).message);
    }
  };

  const onKey = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowUp" && history.length) {
      e.preventDefault();
      const i = cursor == null ? 0 : Math.min(cursor + 1, history.length - 1);
      setCursor(i);
      setInput(history[i] ?? "");
    } else if (e.key === "ArrowDown" && cursor != null) {
      e.preventDefault();
      const i = cursor - 1;
      setCursor(i < 0 ? null : i);
      setInput(i < 0 ? "" : (history[i] ?? ""));
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div
        ref={out}
        onClick={() => inputRef.current?.focus()}
        className="selectable min-h-0 flex-1 overflow-auto rounded-t-md border border-line bg-[#0b0b0d] px-4 py-3 font-mono text-[12px] leading-[19px] text-[#d4d4d8]"
      >
        {entries.length === 0 ? (
          <div className="text-[#71717a]">
            <p>Escribe un comando de Docker y pulsa Enter. Por ejemplo:</p>
            <div className="mt-2 flex flex-wrap gap-2">
              {EXAMPLES.map((ex) => (
                <button
                  key={ex}
                  onClick={() => {
                    setInput(ex);
                    inputRef.current?.focus();
                  }}
                  className="rounded border border-[#27272a] px-2 py-0.5 text-[#a1a1aa] transition-colors hover:border-[#3f3f46] hover:text-[#e4e4e7]"
                >
                  {ex}
                </button>
              ))}
            </div>
            <p className="mt-3">
              ↑ / ↓ recorren el historial. Los comandos interactivos (<span className="text-[#a1a1aa]">-it</span>) no funcionan aquí: usa la pestaña Shell.
            </p>
          </div>
        ) : (
          entries.map((en) => (
            <div key={en.key} className="mb-3">
              <p className="text-[#8b7cf6]">
                <span className="text-[#71717a]">❯ </span>
                {en.command}
              </p>
              {en.lines.map((l, i) => (
                <div key={i} className={cn("break-all whitespace-pre-wrap", l.stream === "err" && "text-[#fca5a5]")}>
                  {l.text || " "}
                </div>
              ))}
              {en.lines.length >= MAX_OUTPUT && <p className="text-[#71717a]">… salida recortada</p>}
              {en.error && <p className="text-[#f87171]">{en.error}</p>}
              {en.code === undefined ? (
                <p className="mt-0.5 flex items-center gap-2 text-[#71717a]">
                  <Spinner size={11} /> ejecutando…
                </p>
              ) : (
                en.code !== null &&
                en.code !== 0 && <p className="mt-0.5 text-[#71717a]">terminó con código {en.code}</p>
              )}
            </div>
          ))
        )}
      </div>
      <form
        className="flex items-center gap-2 rounded-b-md border border-t-0 border-line bg-surface px-3 py-2"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <span className="font-mono text-sm text-accent">❯</span>
        <input
          ref={inputRef}
          autoFocus
          value={input}
          onChange={(e) => {
            setInput(e.target.value);
            setCheckError(null);
          }}
          onKeyDown={onKey}
          placeholder="docker ps -a"
          spellCheck={false}
          aria-label="Comando de Docker"
          className="min-w-0 flex-1 bg-transparent font-mono text-sm text-fg outline-none placeholder:text-fg-faint"
        />
        {running ? (
          <Button type="button" size="sm" variant="ghost" icon={<Square size={12} />} onClick={() => void stopRef.current?.()}>
            Detener
          </Button>
        ) : (
          <>
            <Button type="button" size="sm" variant="ghost" icon={<Trash2 size={12} />} disabled={!entries.length} onClick={() => setEntries([])}>
              Limpiar
            </Button>
            <Button type="submit" size="sm" icon={<CornerDownLeft size={12} />} disabled={!input.trim()}>
              Ejecutar
            </Button>
          </>
        )}
      </form>
      {checkError && <p className="pt-1.5 text-xs text-danger">{checkError}</p>}

      <ConfirmDialog
        open={!!confirm}
        onOpenChange={(o) => !o && setConfirm(null)}
        title="Este comando borra o detiene algo"
        resource={confirm ?? ""}
        description="Revisa que es lo que quieres hacer: puede que no se pueda deshacer."
        confirmLabel="Ejecutar"
        onConfirm={async () => {
          if (confirm) void execute(confirm);
        }}
      />
    </div>
  );
}
