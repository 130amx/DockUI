import { Fragment, useState, type ReactNode } from "react";
import { Brain, Check, ChevronRight, Copy } from "lucide-react";
import { cn } from "@/lib/cn";

type Segment =
  | { kind: "think"; text: string; open: boolean }
  | { kind: "code"; lang: string; text: string }
  | { kind: "text"; text: string };

/** Separa razonamiento (<think>), bloques de código (```) y texto. */
function parse(content: string): Segment[] {
  const out: Segment[] = [];
  const thinkRe = /<think>([\s\S]*?)(<\/think>|$)/g;
  let last = 0;
  for (const m of content.matchAll(thinkRe)) {
    if (m.index > last) out.push(...parseCode(content.slice(last, m.index)));
    const text = (m[1] ?? "").trim();
    if (text) out.push({ kind: "think", text, open: m[2] !== "</think>" });
    last = m.index + m[0].length;
  }
  out.push(...parseCode(content.slice(last)));
  return out;
}

function parseCode(text: string): Segment[] {
  const out: Segment[] = [];
  const fence = /```([\w+#.-]*)[^\n]*\n?([\s\S]*?)(```|$)/g;
  let last = 0;
  for (const m of text.matchAll(fence)) {
    if (m.index > last) out.push({ kind: "text", text: text.slice(last, m.index) });
    out.push({ kind: "code", lang: m[1] ?? "", text: (m[2] ?? "").replace(/\n$/, "") });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ kind: "text", text: text.slice(last) });
  return out.filter((s) => s.kind !== "text" || s.text.trim());
}

/** `código` y **negrita** dentro del texto. */
function inline(text: string): ReactNode[] {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/g).map((part, i) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      return (
        <code key={i} className="rounded bg-surface-hover px-1 py-0.5 font-mono text-[0.9em] text-fg">
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong key={i} className="font-semibold text-fg">
          {part.slice(2, -2)}
        </strong>
      );
    }
    return <Fragment key={i}>{part}</Fragment>;
  });
}

function CodeBlock({ lang, text }: { lang: string; text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="my-3 overflow-hidden rounded-lg border border-line bg-subtle">
      <div className="flex h-8 items-center justify-between border-b border-line px-3">
        <span className="font-mono text-2xs text-fg-faint">{lang || "código"}</span>
        <button
          onClick={() => {
            void navigator.clipboard.writeText(text);
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          }}
          className="flex items-center gap-1.5 text-2xs text-fg-faint transition-colors hover:text-fg"
        >
          {copied ? <Check size={12} /> : <Copy size={12} />}
          {copied ? "Copiado" : "Copiar"}
        </button>
      </div>
      <pre className="selectable overflow-x-auto p-3 font-mono text-xs leading-relaxed text-fg">
        <code>{text}</code>
      </pre>
    </div>
  );
}

function ThinkBlock({ text, open: streaming }: { text: string; open: boolean }) {
  const [expanded, setExpanded] = useState(false);
  const show = expanded || streaming;
  return (
    <div className="my-2">
      <button
        onClick={() => setExpanded((v) => !v)}
        className="flex items-center gap-1.5 text-xs text-fg-faint transition-colors hover:text-fg-muted"
      >
        <Brain size={13} className={cn(streaming && "animate-pulse")} />
        {streaming ? "Razonando…" : "Razonamiento"}
        <ChevronRight size={12} className={cn("transition-transform duration-180", show && "rotate-90")} />
      </button>
      {show && (
        <div className="selectable mt-2 border-l-2 border-line pl-3 text-xs leading-relaxed whitespace-pre-wrap text-fg-faint">
          {text}
        </div>
      )}
    </div>
  );
}

export function MessageContent({ content }: { content: string }) {
  return (
    <>
      {parse(content).map((s, i) =>
        s.kind === "think" ? (
          <ThinkBlock key={i} text={s.text} open={s.open} />
        ) : s.kind === "code" ? (
          <CodeBlock key={i} lang={s.lang} text={s.text} />
        ) : (
          <div key={i} className="selectable whitespace-pre-wrap">
            {inline(s.text.replace(/^\n+|\n+$/g, ""))}
          </div>
        ),
      )}
    </>
  );
}
