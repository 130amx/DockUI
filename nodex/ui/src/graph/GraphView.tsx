import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import Graph from "graphology";
import Sigma, { DEFAULT_STYLES } from "sigma";
import forceAtlas2 from "graphology-layout-forceatlas2";
import FA2Layout from "graphology-layout-forceatlas2/worker";
import { Locate, Minus, Plus, Settings2, Waypoints } from "lucide-react";
import { EmptyState, IconButton, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nk, nodexApi } from "../api";
import { noteHref } from "../hooks";
import type { GraphData, GraphNode } from "../types";
import { GraphPanel } from "./GraphPanel";
import { matches } from "./query";
import { useGraphSettings } from "./store";

type NodeAttrs = {
  x: number;
  y: number;
  size: number;
  color: string;
  label: string;
  kind: GraphNode["kind"];
};

interface Theme {
  note: string;
  tag: string;
  file: string;
  missing: string;
  edge: string;
  edgeActive: string;
  label: string;
  dim: string;
}

function readTheme(): Theme {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const light = document.documentElement.dataset.theme === "light";
  return {
    note: v("--fg-muted", "#a1a1aa"),
    tag: light ? "#16a34a" : "#4ade80",
    file: light ? "#64748b" : "#94a3b8",
    missing: v("--fg-faint", "#6b6b74"),
    edge: light ? "#d4d4d8" : "#2e2e32",
    edgeActive: v("--knowledge", "#5eead4"),
    label: v("--fg-muted", "#a1a1aa"),
    dim: light ? "#e4e4e7" : "#232326",
  };
}

/**
 * Grafo del vault (como el de Obsidian): notas, etiquetas y adjuntos unidos
 * por sus enlaces. Colores por grupos, filtros, y fuerzas ajustables.
 */
export function GraphView() {
  const data = useQuery({ queryKey: nk.graph, queryFn: nodexApi.graph, staleTime: 2_000 });
  const s = useGraphSettings();
  const [search, setSearch] = useState("");
  const [edges, setEdges] = useState(0);
  const navigate = useNavigate();

  const container = useRef<HTMLDivElement>(null);
  const graph = useRef(new Graph<NodeAttrs>({ type: "undirected", multi: false }));
  const sigma = useRef<Sigma | null>(null);
  const layout = useRef<FA2Layout | null>(null);
  const stopTimer = useRef<number | undefined>(undefined);
  const theme = useRef<Theme>(readTheme());
  const hovered = useRef<string | null>(null);
  const seeded = useRef<boolean | null>(null);
  const neighbors = useRef<Set<string>>(new Set());
  const searchHits = useRef<Set<string> | null>(null);

  // Nodos y enlaces visibles según los filtros.
  const view = useMemo(
    () => filterGraph(data.data, s),
    // separateSources también: el grafo se vuelve a montar con otros pesos.
    [data.data, s.showTags, s.showAttachments, s.showMissing, s.showOrphans, s.separateSources],
  );

  // Sigma se crea una sola vez; los datos se cambian sobre el mismo grafo.
  useEffect(() => {
    if (!container.current) return;
    const renderer = new Sigma(graph.current, container.current, {
      settings: {
        enableNodeDrag: true,
        autoRescale: true,
        // Ventana minimizada o panel a 0 px: no es un error, se redibuja al volver.
        allowInvalidContainer: true,
        // Tamaños relativos al grafo, no a la pantalla: ver `nodeRadius`.
        itemSizesReference: "positions",
        autoRescaleContent: "positions",
        labelRenderedSizeThreshold: useGraphSettings.getState().textFade,
        labelDensity: 0.9,
        minCameraRatio: 0.05,
        maxCameraRatio: 12,
        stagePadding: 40,
      },
      styles: {
        // Se parte de los estilos por defecto: incluyen la posición (x/y),
        // sin la que no se pueden arrastrar nodos.
        ...DEFAULT_STYLES,
        nodes: {
          ...DEFAULT_STYLES.nodes,
          labelColor: () => theme.current.label,
          labelFont: "Geist Variable, system-ui, sans-serif",
          labelSize: 12,
          // El nombre va centrado debajo del nodo.
          labelPosition: "below",
        },
      },
      nodeReducer: (key, d) => {
        const res: Record<string, unknown> = {};
        const h = hovered.current;
        const hits = searchHits.current;
        const faded = (h && key !== h && !neighbors.current.has(key)) || (hits && !hits.has(key));
        if (faded) {
          res.color = theme.current.dim;
          res.labelVisibility = "hidden";
          res.zIndex = 0;
        } else if (h && (key === h || neighbors.current.has(key))) {
          res.labelVisibility = "visible";
          res.zIndex = 2;
        } else if (hits) {
          res.labelVisibility = "visible";
        }
        return { ...d, ...res } as typeof d;
      },
      edgeReducer: (key, d) => {
        const h = hovered.current;
        if (!h) return d;
        const [a, b] = graph.current.extremities(key);
        return a === h || b === h ? { ...d, color: theme.current.edgeActive, zIndex: 1 } : { ...d, color: theme.current.dim };
      },
    } as ConstructorParameters<typeof Sigma>[2]);
    sigma.current = renderer;

    renderer.on("enterNode", ({ node }) => {
      hovered.current = node;
      neighbors.current = new Set(graph.current.neighbors(node));
      renderer.refresh({ skipIndexation: true });
    });
    renderer.on("leaveNode", () => {
      hovered.current = null;
      neighbors.current = new Set();
      renderer.refresh({ skipIndexation: true });
    });
    renderer.on("clickNode", ({ node }) => {
      const kind = graph.current.getNodeAttribute(node, "kind");
      if (kind === "note") navigate(noteHref(node));
      else if (kind === "tag") setSearch(`tag:${node}`);
      else if (kind === "file") void nodexApi.reveal(node);
    });

    // El lienzo sigue el tamaño del panel (Sigma no lo vigila solo).
    const ro = new ResizeObserver(() => renderer.resize(true).refresh());
    ro.observe(container.current);
    // Cambios de tema (claro/oscuro).
    const mo = new MutationObserver(() => {
      theme.current = readTheme();
      recolor();
    });
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

    return () => {
      ro.disconnect();
      mo.disconnect();
      savePositions(graph.current, useGraphSettings.getState().separateSources);
      layout.current?.kill();
      layout.current = null;
      renderer.kill();
      sigma.current = null;
    };
  }, []);

  /** Color de cada nodo: el del primer grupo que coincide, o el de su tipo. */
  const colorOf = (n: GraphNode): string => {
    const g = useGraphSettings.getState().groups.find((g) => g.query.trim() && matches(n, g.query));
    if (g) return g.color;
    const t = theme.current;
    return n.kind === "tag" ? t.tag : n.kind === "file" ? t.file : n.kind === "missing" ? t.missing : t.note;
  };

  const recolor = () => {
    const byId = new Map(view.nodes.map((n) => [n.id, n]));
    graph.current.forEachNode((id) => {
      const n = byId.get(id);
      if (n) graph.current.setNodeAttribute(id, "color", colorOf(n));
    });
    graph.current.forEachEdge((e) => graph.current.setEdgeAttribute(e, "color", theme.current.edge));
    sigma.current?.refresh();
  };

  /** Arranca las fuerzas; sin «Animar siempre» se paran solas al asentarse. */
  const runLayout = (ms = 4000) => {
    const g = graph.current;
    layout.current?.kill();
    window.clearTimeout(stopTimer.current);
    if (g.order === 0) return;
    const st = useGraphSettings.getState();
    layout.current = new FA2Layout(g, { settings: fa2Settings(g) });
    layout.current.start();
    if (!st.animate) {
      stopTimer.current = window.setTimeout(() => {
        layout.current?.stop();
        savePositions(g, st.separateSources);
      }, ms);
    }
  };

  // Volcar los datos filtrados en el grafo, conservando las posiciones.
  useEffect(() => {
    const g = graph.current;
    const old = new Map<string, { x: number; y: number }>();
    g.forEachNode((id, a) => old.set(id, { x: a.x, y: a.y }));
    // Al abrir el grafo: las posiciones de la última vez, para que aparezca quieto.
    if (old.size === 0) for (const [id, p] of loadPositions(s.separateSources)) old.set(id, p);
    layout.current?.kill();
    layout.current = null;
    g.clear();

    const degree = new Map<string, number>();
    for (const l of view.links) {
      degree.set(l.source, (degree.get(l.source) ?? 0) + 1);
      degree.set(l.target, (degree.get(l.target) ?? 0) + 1);
    }
    const spread = Math.sqrt(view.nodes.length + 1) * 12;
    const clusters = s.separateSources ? clusterOf(view) : new Map<string, Cluster>();
    // Al activar o quitar la separación se recolocan desde cero.
    if (seeded.current !== null && seeded.current !== s.separateSources) old.clear();
    seeded.current = s.separateSources;
    for (const n of view.nodes) {
      const c = clusters.get(n.id);
      const jitter = () => (Math.random() - 0.5) * spread * (c ? 0.5 : 1);
      const anchor = c ? ANCHORS[c] : { x: 0, y: 0 };
      const p = old.get(n.id) ?? { x: anchor.x * spread + jitter(), y: anchor.y * spread + jitter() };
      g.addNode(n.id, {
        ...p,
        size: nodeRadius(degree.get(n.id) ?? 0) * s.nodeSize * (n.kind === "tag" ? 0.85 : 1),
        color: colorOf(n),
        label: n.label,
        kind: n.kind,
      });
    }
    for (const l of view.links) {
      if (g.hasNode(l.source) && g.hasNode(l.target) && l.source !== l.target) {
        // Entre zonas distintas (o hacia fuera de una), el enlace apenas
        // atrae: así cada origen de chats forma su propio grupo.
        const a = clusters.get(l.source);
        const b = clusters.get(l.target);
        const weight = s.separateSources && (a || b) && a !== b ? CROSS_WEIGHT : 1;
        g.mergeEdge(l.source, l.target, { size: 0.6 * s.linkThickness, color: theme.current.edge, weight });
      }
    }
    // Nodos sin posición: si son muchos, se calcula la colocación de golpe
    // (sin animación); si son pocos, se ponen junto a un vecino. Así el grafo
    // aparece ya quieto en vez de moverse unos segundos.
    const fresh = view.nodes.filter((n) => !old.has(n.id) && g.hasNode(n.id)).map((n) => n.id);
    if (fresh.length > 0 && fresh.length > g.order * 0.3) {
      forceAtlas2.assign(g, { iterations: settleIterations(g.order), settings: { ...fa2Settings(g), slowDown: 1 } });
    } else {
      for (const id of fresh) {
        const near = g.neighbors(id).find((m) => old.has(m));
        if (!near) continue;
        const p = old.get(near)!;
        const d = spread * 0.05;
        g.mergeNodeAttributes(id, { x: p.x + (Math.random() - 0.5) * d, y: p.y + (Math.random() - 0.5) * d });
      }
    }
    setEdges(g.size);
    sigma.current?.refresh();
    if (fresh.length > 0) savePositions(g, s.separateSources);
    if (s.animate) runLayout();
  }, [view]);

  // Grupos → colores.
  useEffect(recolor, [s.groups]);

  // Tamaños y grosores.
  useEffect(() => {
    const g = graph.current;
    const by = new Map(view.nodes.map((n) => [n.id, n]));
    g.forEachNode((id) => {
      const deg = g.degree(id);
      const kind = by.get(id)?.kind;
      g.setNodeAttribute(id, "size", nodeRadius(deg) * s.nodeSize * (kind === "tag" ? 0.85 : 1));
    });
    g.forEachEdge((e) => g.setEdgeAttribute(e, "size", 0.6 * s.linkThickness));
  }, [s.nodeSize, s.linkThickness]);

  useEffect(() => {
    sigma.current?.setSetting("labelRenderedSizeThreshold", s.textFade);
  }, [s.textFade]);

  // Fuerzas: al soltar el control se recoloca unos segundos y se para. Se
  // espera un poco para no reiniciar la simulación en cada paso del deslizador
  // (eso era lo que lo hacía dar tirones).
  // Al abrir el grafo no se lanza: solo cuando cambias un valor.
  const forcesKey = `${s.centerForce}|${s.repelForce}|${s.linkForce}|${s.animate}`;
  const appliedForces = useRef(forcesKey);
  useEffect(() => {
    if (!sigma.current || appliedForces.current === forcesKey) return;
    const t = window.setTimeout(() => {
      appliedForces.current = forcesKey;
      runLayout(3000);
    }, 250);
    return () => window.clearTimeout(t);
  }, [forcesKey]);

  // Buscador: atenúa lo que no coincide.
  useEffect(() => {
    const q = search.trim();
    searchHits.current = q ? new Set(view.nodes.filter((n) => matches(n, q)).map((n) => n.id)) : null;
    sigma.current?.refresh({ skipIndexation: true });
  }, [search, view]);

  const camera = (fn: (c: ReturnType<Sigma["getCamera"]>) => void) => {
    const c = sigma.current?.getCamera();
    if (c) fn(c);
  };

  const notes = view.nodes.filter((n) => n.kind === "note").length;

  return (
    <div className="relative h-full min-h-0 overflow-hidden bg-canvas">
      <div ref={container} className="absolute inset-0" />

      {data.isPending && (
        <div className="absolute inset-0 flex items-center justify-center gap-2 text-sm text-fg-muted">
          <Spinner /> Construyendo el grafo…
        </div>
      )}
      {data.error && <p className="absolute inset-x-0 top-1/2 text-center text-sm text-danger">{data.error.message}</p>}
      {data.data && view.nodes.length === 0 && (
        <EmptyState
          className="absolute inset-0"
          icon={<Waypoints size={18} />}
          title="Nada que mostrar"
          description="Crea notas y enlázalas con [[nombre]] o #etiquetas, o revisa los filtros."
        />
      )}

      {/* Barra superior izquierda */}
      <div className="pointer-events-none absolute top-3 left-3 flex items-center gap-2">
        <div className="pointer-events-auto flex items-center rounded-md border border-line bg-surface/90 shadow-sm backdrop-blur">
          <IconButton label="Acercar" onClick={() => camera((c) => void c.animate({ ratio: c.getState().ratio / 1.5 }, { duration: 250 }))}>
            <Plus size={14} />
          </IconButton>
          <IconButton label="Alejar" onClick={() => camera((c) => void c.animate({ ratio: c.getState().ratio * 1.5 }, { duration: 250 }))}>
            <Minus size={14} />
          </IconButton>
          <IconButton label="Centrar" onClick={() => camera((c) => void c.animate({ x: 0.5, y: 0.5, ratio: 1, angle: 0 }, { duration: 350 }))}>
            <Locate size={14} />
          </IconButton>
        </div>
        {data.data && (
          <span className="rounded-md bg-surface/80 px-2 py-1 text-2xs text-fg-faint backdrop-blur tabular">
            {notes} {notes === 1 ? "nota" : "notas"} · {edges} {edges === 1 ? "enlace" : "enlaces"}
          </span>
        )}
      </div>

      {/* Panel de ajustes (como el de Obsidian) */}
      <div className="absolute top-3 right-3 bottom-3 flex flex-col items-end">
        {s.panel ? (
          <GraphPanel search={search} onSearch={setSearch} onClose={() => s.set({ panel: false })} />
        ) : (
          <button
            onClick={() => s.set({ panel: true })}
            className={cn(
              "flex items-center gap-1.5 rounded-md border border-line bg-surface/90 px-2.5 py-1.5 text-xs text-fg-muted shadow-sm backdrop-blur",
              "hover:text-fg",
            )}
          >
            <Settings2 size={13} /> Ajustes del grafo
          </button>
        )}
      </div>
    </div>
  );
}

/**
 * Radio de un nodo según sus enlaces. Va en unidades del grafo (como en
 * Obsidian): de lejos los nodos son pequeños y queda aire entre ellos, y al
 * acercarte crecen.
 */
function nodeRadius(degree: number): number {
  return 1.6 + Math.sqrt(degree) * 0.8;
}

type Cluster = "claude-ai" | "claude-code" | "dockly";

/** Dónde empieza cada zona (en unidades de la dispersión inicial). */
/** Ajustes de las fuerzas, con los valores del panel. */
function fa2Settings(g: Graph<NodeAttrs>) {
  const st = useGraphSettings.getState();
  return {
    gravity: st.centerForce,
    scalingRatio: st.repelForce,
    edgeWeightInfluence: st.linkForce,
    barnesHutOptimize: g.order > 300,
    // Más frenado: se asienta con suavidad en vez de vibrar.
    slowDown: 2 + 2 * Math.log(Math.max(g.order, 1)),
    adjustSizes: false,
    // Mantiene cerca del centro las notas sueltas (si no, salen despedidas).
    strongGravityMode: true,
  };
}

/** Pasos para asentar el grafo de golpe: menos cuanto más grande. */
const settleIterations = (n: number) => (n <= 600 ? 400 : n <= 2000 ? 150 : 40);

// Posiciones de la última vez (también entre sesiones), por nota.
const POS_KEY = "nodex-graph-positions";
let memory: { sep: boolean; pos: Map<string, { x: number; y: number }> } | null = null;

function loadPositions(sep: boolean): Map<string, { x: number; y: number }> {
  if (!memory) {
    try {
      const raw = JSON.parse(localStorage.getItem(POS_KEY) ?? "null") as { sep: boolean; pos: Record<string, [number, number]> } | null;
      if (raw) memory = { sep: raw.sep, pos: new Map(Object.entries(raw.pos).map(([id, [x, y]]) => [id, { x, y }])) };
    } catch {
      memory = null;
    }
  }
  return memory && memory.sep === sep ? memory.pos : new Map();
}

function savePositions(g: Graph<NodeAttrs>, sep: boolean) {
  if (g.order === 0) return;
  const pos = new Map<string, { x: number; y: number }>();
  const out: Record<string, [number, number]> = {};
  g.forEachNode((id, a) => {
    pos.set(id, { x: a.x, y: a.y });
    out[id] = [Math.round(a.x * 100) / 100, Math.round(a.y * 100) / 100];
  });
  memory = { sep, pos };
  try {
    localStorage.setItem(POS_KEY, JSON.stringify({ sep, pos: out }));
  } catch {
    // Sin espacio en localStorage: se queda solo en memoria.
  }
}

const ANCHORS: Record<Cluster, { x: number; y: number }> = {
  "claude-ai": { x: -1.1, y: -0.7 },
  "claude-code": { x: 1.1, y: -0.7 },
  dockly: { x: 0, y: 1.2 },
};

/** Fuerza de los enlaces entre zonas distintas (1 = normal). */
const CROSS_WEIGHT = 0.03;

/**
 * Zona de cada nodo: la de su carpeta de chats (incluida su nota índice,
 * `Chats/Claude/Claude Code.md`…), y para las etiquetas, la de sus notas si
 * todas son del mismo origen (`#claude-code` sí; `#chat` es de todos).
 */
function clusterOf(view: { nodes: GraphNode[]; links: GraphData["links"] }): Map<string, Cluster> {
  const out = new Map<string, Cluster>();
  for (const n of view.nodes) {
    if (n.kind === "tag") continue;
    const p = n.id.toLocaleLowerCase();
    const c: Cluster | null = p.startsWith("chats/claude/claude code")
      ? "claude-code"
      : p.startsWith("chats/claude/claude.ai")
        ? "claude-ai"
        : p.startsWith("chats/dockui") || p.startsWith("chats/dockly")
          ? "dockly"
          : null;
    if (c) out.set(n.id, c);
  }
  const tagZones = new Map<string, Set<Cluster | null>>();
  for (const l of view.links) {
    if (!l.tag) continue;
    const set = tagZones.get(l.target) ?? new Set();
    set.add(out.get(l.source) ?? null);
    tagZones.set(l.target, set);
  }
  for (const [tag, zones] of tagZones) {
    const [only] = [...zones];
    if (zones.size === 1 && only) out.set(tag, only);
  }
  return out;
}

function filterGraph(data: GraphData | undefined, s: { showTags: boolean; showAttachments: boolean; showMissing: boolean; showOrphans: boolean }) {
  if (!data) return { nodes: [] as GraphNode[], links: [] as GraphData["links"] };
  const keep = (n: GraphNode) =>
    n.kind === "note" || (n.kind === "tag" && s.showTags) || (n.kind === "file" && s.showAttachments) || (n.kind === "missing" && s.showMissing);
  let nodes = data.nodes.filter(keep);
  const ids = new Set(nodes.map((n) => n.id));
  const links = data.links.filter((l) => ids.has(l.source) && ids.has(l.target));
  if (!s.showOrphans) {
    const linked = new Set(links.flatMap((l) => [l.source, l.target]));
    nodes = nodes.filter((n) => linked.has(n.id));
  }
  return { nodes, links };
}
