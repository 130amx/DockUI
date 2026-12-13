import type { GraphNode } from "../types";

/**
 * Consultas de grupos y del buscador del grafo, al estilo de Obsidian:
 *
 * - `path:Chats/Claude` → la ruta contiene el texto
 * - `tag:#idea` o `tag:idea` → tiene la etiqueta (o una hija: `idea/x`)
 * - `file:nginx` → el nombre contiene el texto
 * - `fuente:claude-code`, `tipo:índice`… → propiedad de la cabecera YAML
 * - texto suelto → el nombre o la ruta lo contienen
 *
 * Varios términos separados por espacios deben cumplirse todos. Entre
 * comillas se admiten espacios: `path:"Chats/Claude/Claude Code"`.
 */
export function matches(node: GraphNode, query: string): boolean {
  const terms = tokenize(query);
  if (terms.length === 0) return false;
  return terms.every((t) => matchTerm(node, t));
}

function tokenize(q: string): string[] {
  const out: string[] = [];
  const re = /(\S+?:"[^"]*"|"[^"]*"|\S+)/g;
  for (const m of q.matchAll(re)) out.push(m[0].replace(/"/g, ""));
  return out;
}

function matchTerm(node: GraphNode, term: string): boolean {
  const i = term.indexOf(":");
  const lower = (s: string) => s.toLocaleLowerCase();
  if (i > 0) {
    const key = lower(term.slice(0, i));
    const value = lower(term.slice(i + 1));
    if (!value) return false;
    switch (key) {
      case "path":
        return lower(node.id).includes(value);
      case "file":
        return lower(node.label).includes(value);
      case "tag": {
        const t = value.replace(/^#/, "");
        if (node.kind === "tag") return lower(node.id.slice(1)) === t || lower(node.id.slice(1)).startsWith(`${t}/`);
        return node.tags.some((x) => lower(x) === t || lower(x).startsWith(`${t}/`));
      }
      default: {
        const prop = node.props[key];
        return prop !== undefined && lower(prop).includes(value);
      }
    }
  }
  const t = lower(term);
  return lower(node.label).includes(t) || lower(node.id).includes(t);
}
