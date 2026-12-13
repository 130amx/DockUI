/**
 * Ruta donde vive NodeX dentro de la app que lo monta: "/nodex" en Dockly,
 * "" en la app NodeX. Se fija una vez al arrancar con `setNodexBase`.
 */
let base = "";

export function setNodexBase(path: string) {
  base = path.replace(/\/+$/, "");
}

/** Ruta absoluta dentro de NodeX: `nodexPath("note")` → "/nodex/note". */
export function nodexPath(sub = ""): string {
  const s = sub.replace(/^\/+/, "");
  return s ? `${base}/${s}` : base || "/";
}

/** NodeX como app propia (no dentro de Dockly). */
export function isStandalone(): boolean {
  return base === "";
}

/** Lo que aporta la app que monta NodeX (solo Dockly lo usa). */
export interface NodexHost {
  /** Abre la app NodeX instalada, en esa nota si se da. */
  openInApp?: (notePath: string | null) => Promise<void>;
}

let host: NodexHost = {};

export function setNodexHost(h: NodexHost) {
  host = h;
}

export function nodexHost(): NodexHost {
  return host;
}
