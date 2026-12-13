import type { ReactNode } from "react";
import { ChevronRight, RotateCcw, Search, X } from "lucide-react";
import { IconButton, Switch } from "@/components/ui";
import { cn } from "@/lib/cn";
import { useGraphSettings } from "./store";

/** Panel de ajustes del grafo: filtros, grupos, visualización y fuerzas. */
export function GraphPanel({ search, onSearch, onClose }: { search: string; onSearch: (q: string) => void; onClose: () => void }) {
  const s = useGraphSettings();

  return (
    <aside className="flex max-h-full w-72 flex-col overflow-hidden rounded-lg border border-line bg-surface/95 shadow-lg backdrop-blur">
      <header className="flex items-center justify-between border-b border-line px-3 py-2">
        <span className="text-xs font-medium text-fg">Ajustes del grafo</span>
        <IconButton label="Cerrar ajustes" onClick={onClose}>
          <X size={13} />
        </IconButton>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto pb-2">
        <Section id="filters" title="Filtros">
          <label className="flex items-center gap-2 rounded-md border border-line bg-canvas px-2 py-1.5">
            <Search size={12} className="shrink-0 text-fg-faint" />
            <input
              value={search}
              onChange={(e) => onSearch(e.target.value)}
              placeholder="Buscar… (path:, tag:, file:)"
              className="min-w-0 flex-1 bg-transparent text-xs text-fg outline-none placeholder:text-fg-faint"
            />
            {search && (
              <button onClick={() => onSearch("")} aria-label="Borrar búsqueda" className="text-fg-faint hover:text-fg">
                <X size={12} />
              </button>
            )}
          </label>
          <Toggle label="Etiquetas" checked={s.showTags} onChange={(v) => s.set({ showTags: v })} />
          <Toggle label="Adjuntos" checked={s.showAttachments} onChange={(v) => s.set({ showAttachments: v })} />
          <Toggle label="Notas que no existen" checked={s.showMissing} onChange={(v) => s.set({ showMissing: v })} />
          <Toggle label="Notas huérfanas" checked={s.showOrphans} onChange={(v) => s.set({ showOrphans: v })} />
          <Toggle
            label="Separar chats por origen"
            checked={s.separateSources}
            onChange={(v) => s.set({ separateSources: v })}
          />
        </Section>

        <Section id="groups" title="Grupos">
          <div className="space-y-1.5">
            {s.groups.map((g) => (
              <div key={g.id} className="flex items-center gap-1.5">
                <input
                  value={g.query}
                  onChange={(e) => s.updateGroup(g.id, { query: e.target.value })}
                  placeholder="path:Proyectos  tag:#idea  tipo:x"
                  aria-label="Consulta del grupo"
                  className="min-w-0 flex-1 rounded-md border border-line bg-canvas px-2 py-1 font-mono text-[11px] text-fg outline-none placeholder:text-fg-faint focus:border-line-strong"
                />
                <label className="relative size-5 shrink-0 cursor-pointer overflow-hidden rounded-full border border-line-strong" style={{ background: g.color }} title="Color del grupo">
                  <input
                    type="color"
                    value={g.color}
                    onChange={(e) => s.updateGroup(g.id, { color: e.target.value })}
                    aria-label="Color del grupo"
                    className="absolute inset-0 cursor-pointer opacity-0"
                  />
                </label>
                <button onClick={() => s.removeGroup(g.id)} aria-label="Quitar grupo" className="shrink-0 text-fg-faint hover:text-fg">
                  <X size={13} />
                </button>
              </div>
            ))}
          </div>
          <button
            onClick={s.addGroup}
            className="mt-2 w-full rounded-md bg-accent py-1.5 text-xs font-medium text-white transition-opacity hover:opacity-90"
          >
            Nuevo grupo
          </button>
          <p className="mt-2 text-2xs leading-relaxed text-fg-faint">
            El primer grupo que coincide da el color. Usa <code>path:</code>, <code>tag:</code>, <code>file:</code> o cualquier
            propiedad de la cabecera, como <code>fuente:claude-code</code>.
          </p>
        </Section>

        <Section id="display" title="Visualización" onReset={() => s.reset("display")}>
          <Slider label="Desvanecer texto" min={0} max={20} step={0.5} value={s.textFade} onChange={(v) => s.set({ textFade: v })} />
          <Slider label="Tamaño de los nodos" min={0.3} max={3} step={0.05} value={s.nodeSize} onChange={(v) => s.set({ nodeSize: v })} />
          <Slider label="Grosor de los enlaces" min={0.2} max={4} step={0.1} value={s.linkThickness} onChange={(v) => s.set({ linkThickness: v })} />
        </Section>

        <Section id="forces" title="Fuerzas" onReset={() => s.reset("forces")}>
          <Slider label="Fuerza central" min={0} max={4} step={0.05} value={s.centerForce} onChange={(v) => s.set({ centerForce: v })} />
          <Slider label="Repulsión" min={0.5} max={40} step={0.5} value={s.repelForce} onChange={(v) => s.set({ repelForce: v })} />
          <Slider label="Fuerza de los enlaces" min={0} max={3} step={0.05} value={s.linkForce} onChange={(v) => s.set({ linkForce: v })} />
          <Toggle label="Animar siempre" checked={s.animate} onChange={(v) => s.set({ animate: v })} />
        </Section>
      </div>
    </aside>
  );
}

function Section({ id, title, children, onReset }: { id: string; title: string; children: ReactNode; onReset?: () => void }) {
  const open = useGraphSettings((s) => s.open[id] ?? false);
  const set = useGraphSettings((s) => s.set);
  const toggle = () => set({ open: { ...useGraphSettings.getState().open, [id]: !open } });
  return (
    <section className="border-b border-line/70 last:border-0">
      <div className="flex items-center">
        <button onClick={toggle} aria-expanded={open} className="flex flex-1 items-center gap-1.5 px-3 py-2 text-left text-xs font-medium text-fg-muted hover:text-fg">
          <ChevronRight size={12} className={cn("transition-transform", open && "rotate-90")} />
          {title}
        </button>
        {open && onReset && (
          <button onClick={onReset} title="Valores por defecto" aria-label={`Restablecer ${title}`} className="px-3 text-fg-faint hover:text-fg">
            <RotateCcw size={12} />
          </button>
        )}
      </div>
      {open && <div className="space-y-2 px-3 pb-3">{children}</div>}
    </section>
  );
}

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="flex items-center justify-between gap-2 text-xs text-fg-muted">
      <span>{label}</span>
      <Switch label={label} checked={checked} onChange={onChange} />
    </div>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  step,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
}) {
  return (
    <label className="block">
      <span className="flex justify-between text-xs text-fg-muted">
        {label}
        <span className="tabular text-fg-faint">{Number(value.toFixed(2))}</span>
      </span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="mt-1 w-full accent-[var(--accent)]"
      />
    </label>
  );
}
