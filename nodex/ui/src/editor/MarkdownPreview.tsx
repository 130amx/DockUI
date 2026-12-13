import { memo, type ReactNode } from "react";
import { useNavigate } from "react-router";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { toast } from "@/components/ui";
import { nodexApi } from "../api";
import { noteHref } from "../hooks";
import { parent } from "../paths";
import { useNodexUi } from "../store";

const LINK = "nodex-link:";
const TAG = "nodex-tag:";

/**
 * Convierte la sintaxis de Obsidian a Markdown normal antes de pintarlo:
 * `[[nota|alias]]` y `#etiqueta` pasan a ser enlaces con esquemas propios.
 * No toca el código (bloques ``` ni `en línea`).
 */
export function toMarkdown(text: string): string {
  const out: string[] = [];
  let fence: string | null = null;
  for (const line of text.split("\n")) {
    const f = line.match(/^\s*(```+|~~~+)/);
    if (f) {
      if (!fence) fence = f[1]![0]!;
      else if (f[1]![0] === fence) fence = null;
      out.push(line);
      continue;
    }
    if (fence) {
      out.push(line);
      continue;
    }
    // Trozos fuera de `código en línea` (índices pares).
    out.push(
      line
        .split(/(`+[^`]*`+)/)
        .map((part, i) => (i % 2 === 1 ? part : transform(part)))
        .join(""),
    );
  }
  return out.join("\n");
}

function transform(s: string): string {
  return s
    .replace(/!?\[\[([^\]\n]+?)\]\]/g, (_, inner: string) => {
      const [target, alias] = inner.split("|");
      const page = target!.split("#")[0]!.trim() || target!.trim();
      const label = (alias ?? target!).trim().replace(/[[\]]/g, "");
      return `[${label}](${LINK}${encodeURIComponent(page)})`;
    })
    .replace(/(^|[\s(])#([\p{L}\p{N}_\-/]*[\p{L}_\-/][\p{L}\p{N}_\-/]*)/gu, (m, pre: string, tag: string) =>
      /^[0-9a-f]{3,8}$/i.test(tag) && /\d/.test(tag) ? m : `${pre}[#${tag}](${TAG}${encodeURIComponent(tag)})`,
    );
}

function splitFrontmatter(text: string): { props: [string, string][]; body: string } {
  const m = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?/);
  if (!m) return { props: [], body: text };
  const props = m[1]!
    .split(/\r?\n/)
    .map((l) => l.match(/^([\w\p{L}-]+):\s*(.*)$/u))
    .filter((x): x is RegExpMatchArray => !!x)
    .map((x) => [x[1]!, x[2]!.replace(/^["']|["']$/g, "")] as [string, string]);
  return { props, body: text.slice(m[0].length) };
}

/** Nota en modo lectura. */
export const MarkdownPreview = memo(function MarkdownPreview({ path, content }: { path: string; content: string }) {
  const navigate = useNavigate();
  const openSearch = useNodexUi((s) => s.openSearch);
  const { props, body } = splitFrontmatter(content);

  const follow = async (href: string) => {
    try {
      if (href.startsWith(TAG)) {
        openSearch(decodeURIComponent(href.slice(TAG.length)));
        return;
      }
      if (/^(https?:|mailto:)/i.test(href)) {
        await nodexApi.openUrl(href);
        return;
      }
      if (href.startsWith("#")) return;
      // Cualquier otro esquema (javascript:, file:, etc.) no se abre.
      if (!href.startsWith(LINK) && /^[a-z][a-z0-9+.-]*:/i.test(href)) {
        toast.error("Enlace no admitido", href.slice(0, 80));
        return;
      }
      const target = href.startsWith(LINK) ? decodeURIComponent(href.slice(LINK.length)) : decodeURIComponent(href);
      const found = await nodexApi.resolveLink(path, target);
      if (found) {
        if (found.toLowerCase().endsWith(".md")) navigate(noteHref(found));
        else await nodexApi.reveal(found);
        return;
      }
      // Como en Obsidian: un enlace a una nota que no existe la crea.
      const name = target.split("/").pop()!.replace(/\.md$/i, "");
      const created = await nodexApi.createNote(parent(path), name);
      navigate(noteHref(created));
    } catch (e) {
      toast.error("No se pudo abrir el enlace", (e as Error).message);
    }
  };

  const components: Components = {
    a: ({ href = "", children }) => {
      const isTag = href.startsWith(TAG);
      const isWiki = href.startsWith(LINK);
      return (
        <a
          href={href}
          onClick={(e) => {
            e.preventDefault();
            void follow(href);
          }}
          title={isWiki || isTag ? undefined : href}
          className={
            isTag
              ? "rounded bg-knowledge/12 px-1 text-[0.92em] text-knowledge no-underline hover:bg-knowledge/20"
              : "text-knowledge underline decoration-knowledge/30 underline-offset-2 hover:decoration-knowledge"
          }
        >
          {children}
        </a>
      );
    },
    // Las imágenes no se cargan (privacidad y rutas locales): se muestran como enlace.
    img: ({ alt, src }) => (
      <a
        href={src}
        onClick={(e) => {
          e.preventDefault();
          if (src) void follow(String(src));
        }}
        className="rounded border border-line bg-subtle px-1.5 py-0.5 text-xs text-fg-muted"
      >
        🖼 {alt || String(src ?? "imagen")}
      </a>
    ),
    h1: ({ children }) => <h1 className="mt-8 mb-3 text-[1.6em] font-semibold tracking-tight first:mt-0">{children}</h1>,
    h2: ({ children }) => <h2 className="mt-7 mb-2 border-b border-line pb-1 text-[1.3em] font-semibold">{children}</h2>,
    h3: ({ children }) => <h3 className="mt-5 mb-2 text-[1.12em] font-semibold">{children}</h3>,
    h4: ({ children }) => <h4 className="mt-4 mb-1 font-semibold">{children}</h4>,
    p: ({ children }) => <p className="my-3">{children}</p>,
    ul: ({ children, className }) => (
      <ul className={className?.includes("contains-task-list") ? "my-3 space-y-1 pl-1" : "my-3 list-disc space-y-1 pl-6"}>{children}</ul>
    ),
    ol: ({ children }) => <ol className="my-3 list-decimal space-y-1 pl-6">{children}</ol>,
    li: ({ children, className }) => <li className={className?.includes("task-list-item") ? "list-none" : undefined}>{children}</li>,
    input: ({ checked }) => <input type="checkbox" checked={!!checked} readOnly className="mr-2 align-middle accent-[var(--knowledge)]" />,
    blockquote: ({ children }) => <blockquote className="my-4 border-l-2 border-knowledge/50 pl-4 text-fg-muted">{children}</blockquote>,
    hr: () => <hr className="my-6 border-line" />,
    code: ({ className, children }) =>
      className ? (
        <code className={className}>{children}</code>
      ) : (
        <code className="rounded bg-subtle px-1 py-0.5 font-mono text-[0.88em] text-[#e07a52]">{children}</code>
      ),
    pre: ({ children }) => (
      <pre className="my-4 overflow-x-auto rounded-lg border border-line bg-subtle p-3 font-mono text-[13px] leading-relaxed">{children}</pre>
    ),
    table: ({ children }) => (
      <div className="my-4 overflow-x-auto">
        <table className="w-full border-collapse text-sm">{children}</table>
      </div>
    ),
    th: ({ children }) => <th className="border border-line bg-subtle px-3 py-1.5 text-left font-medium">{children}</th>,
    td: ({ children }) => <td className="border border-line px-3 py-1.5">{children}</td>,
  };

  return (
    <div className="selectable text-[15px] leading-[1.75] text-fg">
      {props.length > 0 && <Properties props={props} />}
      <Markdown remarkPlugins={[remarkGfm]} components={components} urlTransform={(u) => u}>
        {toMarkdown(body)}
      </Markdown>
    </div>
  );
});

function Properties({ props }: { props: [string, string][] }): ReactNode {
  return (
    <dl className="mb-6 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 rounded-lg border border-line bg-subtle/50 px-3 py-2 text-xs">
      {props.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-fg-faint">{k}</dt>
          <dd className="truncate text-fg-muted">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
