import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowUp, Square } from "lucide-react";
import { cn } from "@/lib/cn";

/** Campo de mensaje: Enter envía, Mayús+Enter añade una línea. */
export function Composer({
  onSend,
  onStop,
  streaming,
  canSend,
  picker,
  extra,
  placeholder = "Pregunta lo que quieras…",
  autoFocus,
}: {
  onSend: (text: string) => void;
  onStop: () => void;
  streaming: boolean;
  canSend: boolean;
  picker: ReactNode;
  /** Controles junto al selector de modelo. */
  extra?: ReactNode;
  placeholder?: string;
  autoFocus?: boolean;
}) {
  const [text, setText] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);

  // Altura automática hasta un máximo.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`;
  }, [text]);

  const submit = () => {
    if (!text.trim() || !canSend || streaming) return;
    onSend(text);
    setText("");
  };

  return (
    <div
      className={cn(
        "rounded-xl border border-line-strong bg-surface shadow-sm transition-colors duration-120",
        "focus-within:border-fg-faint/50",
      )}
    >
      <textarea
        ref={ref}
        autoFocus={autoFocus}
        rows={1}
        value={text}
        placeholder={placeholder}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            submit();
          }
        }}
        className="block w-full resize-none bg-transparent px-4 pt-3.5 pb-2 text-sm text-fg outline-none placeholder:text-fg-faint"
      />
      <div className="flex items-center justify-between gap-2 px-2 pb-2">
        <div className="flex min-w-0 items-center gap-1">
          {picker}
          {extra}
        </div>
        {streaming ? (
          <button
            onClick={onStop}
            title="Detener"
            className="flex size-8 items-center justify-center rounded-lg bg-fg text-canvas transition-opacity hover:opacity-90"
          >
            <Square size={12} fill="currentColor" />
          </button>
        ) : (
          <button
            onClick={submit}
            title="Enviar (Enter)"
            disabled={!text.trim() || !canSend}
            className="flex size-8 items-center justify-center rounded-lg bg-fg text-canvas transition-opacity hover:opacity-90 disabled:opacity-25"
          >
            <ArrowUp size={16} strokeWidth={2.25} />
          </button>
        )}
      </div>
    </div>
  );
}
