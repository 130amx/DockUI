import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { RotateCw } from "lucide-react";
import { Button, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";

const THEME = {
  background: "#0b0b0d",
  foreground: "#e4e4e7",
  cursor: "#8b7cf6",
  cursorAccent: "#0b0b0d",
  selectionBackground: "#8b7cf655",
  black: "#18181b",
  red: "#f87171",
  green: "#4ade80",
  yellow: "#facc15",
  blue: "#60a5fa",
  magenta: "#c084fc",
  cyan: "#22d3ee",
  white: "#e4e4e7",
  brightBlack: "#71717a",
  brightRed: "#fca5a5",
  brightGreen: "#86efac",
  brightYellow: "#fde047",
  brightBlue: "#93c5fd",
  brightMagenta: "#d8b4fe",
  brightCyan: "#67e8f9",
  brightWhite: "#fafafa",
};

/** Terminal interactiva dentro de un contenedor en ejecución. */
export function ShellTerminal({ containerId, className }: { containerId: string; className?: string }) {
  const host = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<"connecting" | "open" | "closed" | "error">("connecting");
  const [message, setMessage] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (!host.current) return;
    const term = new Terminal({
      theme: THEME,
      fontFamily: '"Geist Mono", ui-monospace, Consolas, monospace',
      fontSize: 12.5,
      lineHeight: 1.25,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: false,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host.current);
    fit.fit();

    let session: Awaited<ReturnType<typeof api.terminal.shell>> | undefined;
    let disposed = false;
    setState("connecting");
    setMessage(null);

    api.terminal
      .shell(containerId, term.cols, term.rows, (e) => {
        if (e.type === "data") term.write(e.data);
        else if (e.type === "exit") {
          setState("closed");
          setMessage(e.code != null ? `La sesión terminó (código ${e.code}).` : "La sesión terminó.");
        } else {
          setState("error");
          setMessage(e.message);
        }
      })
      .then((s) => {
        if (disposed) {
          void s.close();
          return;
        }
        session = s;
        setState("open");
        term.focus();
      })
      .catch((e: Error) => {
        setState("error");
        setMessage(e.message);
      });

    const onData = term.onData((d) => void session?.write(d));
    const onResize = term.onResize(({ cols, rows }) => void session?.resize(cols, rows));
    // Ajustar al tamaño del panel (agrupado por fotograma).
    let frame = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        try {
          fit.fit();
        } catch {
          /* el panel puede estar oculto */
        }
      });
    });
    ro.observe(host.current);

    return () => {
      disposed = true;
      ro.disconnect();
      cancelAnimationFrame(frame);
      onData.dispose();
      onResize.dispose();
      void session?.close();
      term.dispose();
    };
  }, [containerId, attempt]);

  return (
    <div className={cn("relative flex min-h-0 flex-col", className)}>
      <div className="min-h-0 flex-1 overflow-hidden rounded-md border border-line bg-[#0b0b0d] p-2">
        <div ref={host} className="h-full w-full" />
      </div>
      {state !== "open" && (
        <div className="absolute inset-0 flex items-center justify-center rounded-md bg-[#0b0b0d]/80">
          {state === "connecting" ? (
            <p className="flex items-center gap-2 text-xs text-fg-muted">
              <Spinner size={13} /> Abriendo shell…
            </p>
          ) : (
            <div className="text-center">
              <p className={cn("text-sm", state === "error" ? "text-danger" : "text-fg-muted")}>{message}</p>
              <Button size="sm" className="mt-3" icon={<RotateCw size={12} />} onClick={() => setAttempt((a) => a + 1)}>
                Abrir otra sesión
              </Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
