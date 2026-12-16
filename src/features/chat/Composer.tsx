import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowUp, FileText, Paperclip, Square, X } from "lucide-react";
import { toast } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import {
  imageToBase64,
  isImage,
  isText,
  MAX_IMAGES,
  readTextFile,
  type Attachments,
} from "./attachments";

const EMPTY: Attachments = { images: [], files: [] };

/** Campo de mensaje: Enter envía, Mayús+Enter añade una línea. Admite adjuntar
 *  imágenes (si el modelo tiene visión) y archivos de texto: con el clip,
 *  arrastrándolos o pegándolos. */
export function Composer({
  onSend,
  onStop,
  streaming,
  canSend,
  picker,
  extra,
  placeholder = "Pregunta lo que quieras…",
  autoFocus,
  allowImages = false,
}: {
  onSend: (text: string, attachments: Attachments) => void;
  onStop: () => void;
  streaming: boolean;
  canSend: boolean;
  picker: ReactNode;
  /** Controles junto al selector de modelo. */
  extra?: ReactNode;
  placeholder?: string;
  autoFocus?: boolean;
  /** El modelo elegido entiende imágenes. */
  allowImages?: boolean;
}) {
  const [text, setText] = useState("");
  const [att, setAtt] = useState<Attachments>(EMPTY);
  const [dragging, setDragging] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const input = useRef<HTMLInputElement>(null);

  // Altura automática hasta un máximo.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`;
  }, [text]);

  const hasAttachments = att.images.length > 0 || att.files.length > 0;

  const submit = () => {
    if ((!text.trim() && !hasAttachments) || !canSend || streaming) return;
    onSend(text, att);
    setText("");
    setAtt(EMPTY);
  };

  const add = async (list: FileList | File[]) => {
    for (const file of Array.from(list)) {
      try {
        if (isImage(file)) {
          if (!allowImages) {
            toast.error(
              "Este modelo no entiende imágenes",
              "Elige uno con visión (por ejemplo qwen3.5:9b): en el selector aparecen marcados con «imágenes».",
            );
            continue;
          }
          const b64 = await imageToBase64(file);
          setAtt((a) =>
            a.images.length >= MAX_IMAGES ? a : { ...a, images: [...a.images, b64] },
          );
        } else if (isText(file)) {
          const f = await readTextFile(file);
          setAtt((a) => ({ ...a, files: [...a.files.filter((x) => x.name !== f.name), f] }));
        } else if (file.name.toLowerCase().endsWith(".pdf")) {
          toast.error("Los PDF aún no se pueden adjuntar", "Copia su texto y pégalo en el mensaje, o haz una captura.");
        } else {
          toast.error(`No se puede adjuntar ${file.name}`, "Admite imágenes y archivos de texto o código.");
        }
      } catch (e) {
        toast.error("No se pudo adjuntar", (e as Error).message);
      }
    }
  };

  return (
    <div
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes("Files")) return;
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length) return;
        e.preventDefault();
        setDragging(false);
        void add(e.dataTransfer.files);
      }}
      className={cn(
        "rounded-xl border border-line-strong bg-surface shadow-sm transition-colors duration-120",
        "focus-within:border-fg-faint/50",
        dragging && "border-accent bg-accent/5",
      )}
    >
      {hasAttachments && (
        <div className="flex flex-wrap gap-2 px-3 pt-3">
          {att.images.map((b64, i) => (
            <div key={`i${i}`} className="group relative">
              <img
                src={`data:image/jpeg;base64,${b64}`}
                alt={`Imagen ${i + 1}`}
                className="size-14 rounded-md border border-line object-cover"
              />
              <RemoveButton
                label="Quitar imagen"
                onClick={() => setAtt((a) => ({ ...a, images: a.images.filter((_, j) => j !== i) }))}
              />
            </div>
          ))}
          {att.files.map((f) => (
            <div
              key={f.name}
              className="group relative flex h-14 max-w-52 items-center gap-2 rounded-md border border-line bg-subtle px-2.5"
            >
              <FileText size={16} className="shrink-0 text-fg-muted" />
              <div className="min-w-0">
                <div className="truncate text-xs text-fg" title={f.name}>{f.name}</div>
                <div className="text-2xs text-fg-faint tabular">{formatBytes(f.size)}</div>
              </div>
              <RemoveButton
                label={`Quitar ${f.name}`}
                onClick={() => setAtt((a) => ({ ...a, files: a.files.filter((x) => x.name !== f.name) }))}
              />
            </div>
          ))}
        </div>
      )}
      <textarea
        ref={ref}
        autoFocus={autoFocus}
        rows={1}
        value={text}
        placeholder={dragging ? "Suelta aquí para adjuntar…" : placeholder}
        onChange={(e) => setText(e.target.value)}
        onPaste={(e) => {
          const files = Array.from(e.clipboardData.files);
          if (files.length) {
            e.preventDefault();
            void add(files);
          }
        }}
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
          <button
            type="button"
            onClick={() => input.current?.click()}
            title={
              allowImages
                ? "Adjuntar imágenes o archivos de texto (también puedes arrastrarlos o pegarlos)"
                : "Adjuntar archivos de texto. Para imágenes, elige un modelo con visión."
            }
            className="flex size-7 shrink-0 items-center justify-center rounded-md text-fg-faint transition-colors hover:bg-surface-hover hover:text-fg-muted"
          >
            <Paperclip size={14} />
          </button>
          <input
            ref={input}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              if (e.target.files) void add(e.target.files);
              e.target.value = "";
            }}
          />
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
            disabled={(!text.trim() && !hasAttachments) || !canSend}
            className="flex size-8 items-center justify-center rounded-lg bg-fg text-canvas transition-opacity hover:opacity-90 disabled:opacity-25"
          >
            <ArrowUp size={16} strokeWidth={2.25} />
          </button>
        )}
      </div>
    </div>
  );
}

function RemoveButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      className="absolute -top-1.5 -right-1.5 flex size-5 items-center justify-center rounded-full border border-line bg-surface text-fg-muted opacity-0 shadow-sm transition-opacity group-hover:opacity-100 hover:text-fg"
    >
      <X size={11} />
    </button>
  );
}
