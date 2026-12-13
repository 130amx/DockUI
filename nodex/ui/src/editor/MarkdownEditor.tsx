import { useEffect, useRef } from "react";
import { autocompletion, closeBrackets, closeBracketsKeymap, type CompletionContext } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { markdown, markdownLanguage } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, placeholder } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

/** Colores y tipografía sacados de las variables del tema (claro/oscuro). */
const theme = EditorView.theme({
  "&": { color: "var(--fg)", backgroundColor: "transparent", fontSize: "15px", height: "100%" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "Geist Variable, system-ui, sans-serif", lineHeight: "1.75", overflow: "visible" },
  ".cm-content": { padding: "0 0 40vh", caretColor: "var(--knowledge)" },
  ".cm-line": { padding: "0" },
  ".cm-cursor": { borderLeftColor: "var(--knowledge)", borderLeftWidth: "2px" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "color-mix(in srgb, var(--knowledge) 22%, transparent) !important",
  },
  ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--knowledge) 12%, transparent)" },
  ".cm-placeholder": { color: "var(--fg-faint)" },
  ".cm-panels": { backgroundColor: "var(--surface)", color: "var(--fg)", borderColor: "var(--line)" },
  ".cm-panels-bottom": { borderTop: "1px solid var(--line)" },
  ".cm-search": { fontSize: "12px", padding: "6px 8px" },
  ".cm-search input, .cm-search button": {
    background: "var(--canvas)",
    color: "var(--fg)",
    border: "1px solid var(--line)",
    borderRadius: "6px",
    padding: "2px 6px",
  },
  ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, #facc15 30%, transparent)" },
  ".cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, #facc15 55%, transparent)" },
  ".cm-tooltip": { background: "var(--surface)", border: "1px solid var(--line)", borderRadius: "8px", overflow: "hidden" },
  ".cm-tooltip-autocomplete ul li": { padding: "3px 10px", fontSize: "13px", color: "var(--fg-muted)" },
  ".cm-tooltip-autocomplete ul li[aria-selected]": { background: "var(--accent)", color: "white" },
  ".cm-completionDetail": { marginLeft: "8px", fontStyle: "normal", opacity: "0.6", fontSize: "11px" },
});

const highlight = HighlightStyle.define([
  { tag: t.heading1, fontSize: "1.6em", fontWeight: "650", letterSpacing: "-0.01em" },
  { tag: t.heading2, fontSize: "1.35em", fontWeight: "620" },
  { tag: t.heading3, fontSize: "1.15em", fontWeight: "600" },
  { tag: [t.heading4, t.heading5, t.heading6], fontWeight: "600" },
  { tag: t.strong, fontWeight: "650" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: [t.link, t.url], color: "var(--knowledge)" },
  { tag: t.quote, color: "var(--fg-muted)", fontStyle: "italic" },
  { tag: t.monospace, fontFamily: "Geist Mono Variable, ui-monospace, monospace", fontSize: "0.9em", color: "#e07a52" },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: "var(--fg-faint)" },
  { tag: t.list, color: "var(--fg-muted)" },
  { tag: [t.keyword, t.atom, t.bool], color: "#c084fc" },
  { tag: [t.string], color: "#4ade80" },
  { tag: [t.number], color: "#60a5fa" },
  { tag: [t.comment], color: "var(--fg-faint)" },
]);

/** Al escribir `[[`, propone las notas del vault. */
function wikiLinks(getNotes: () => { name: string; path: string }[]) {
  return (ctx: CompletionContext) => {
    const before = ctx.matchBefore(/\[\[[^\]\n|]*$/);
    if (!before) return null;
    return {
      from: before.from + 2,
      options: getNotes().map((n) => ({
        label: n.name,
        detail: n.path.includes("/") ? n.path.slice(0, n.path.lastIndexOf("/")) : undefined,
        apply: `${n.name}]]`,
        type: "text",
      })),
      validFor: /^[^\]\n|]*$/,
    };
  };
}

export interface MarkdownEditorProps {
  value: string;
  onChange: (value: string) => void;
  /** Notas para autocompletar `[[`. */
  notes: () => { name: string; path: string }[];
  autoFocus?: boolean;
  /** Atajos extra: Ctrl+S, Ctrl+E… (true = consumido). */
  onKey?: (e: KeyboardEvent) => boolean;
}

/** Editor Markdown (CodeMirror 6). El contenido llega por `value` y sale por `onChange`. */
export function MarkdownEditor({ value, onChange, notes, autoFocus, onKey }: MarkdownEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const latest = useRef({ onChange, notes, onKey });
  latest.current = { onChange, notes, onKey };

  useEffect(() => {
    const v = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: value,
        extensions: [
          history(),
          closeBrackets(),
          search({ top: false }),
          highlightSelectionMatches(),
          autocompletion({ override: [wikiLinks(() => latest.current.notes())], icons: false }),
          markdown({ base: markdownLanguage }),
          syntaxHighlighting(highlight),
          EditorView.lineWrapping,
          EditorView.contentAttributes.of({ spellcheck: "true", lang: "es" }),
          placeholder("Escribe aquí… Usa [[ para enlazar otra nota y # para etiquetas."),
          EditorView.domEventHandlers({ keydown: (e) => latest.current.onKey?.(e) ?? false }),
          keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) latest.current.onChange(u.state.doc.toString());
          }),
          theme,
        ],
      }),
    });
    view.current = v;
    if (autoFocus) v.focus();
    return () => {
      v.destroy();
      view.current = null;
    };
    // El editor se crea una vez por nota (el padre usa `key`).
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Cambios que vienen de fuera (otra app, sincronización): se cargan sin
  // perder la posición del cursor si es posible.
  useEffect(() => {
    const v = view.current;
    if (!v) return;
    const current = v.state.doc.toString();
    if (current === value) return;
    const head = Math.min(v.state.selection.main.head, value.length);
    v.dispatch({ changes: { from: 0, to: current.length, insert: value }, selection: { anchor: head } });
  }, [value]);

  return <div ref={host} className="selectable min-h-full" />;
}
