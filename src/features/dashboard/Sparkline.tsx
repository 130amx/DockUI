import { useId } from "react";

/**
 * Línea de evolución minimalista en SVG (sin librería de gráficos).
 * `max` fija la escala vertical; si no se indica se adapta a los datos.
 */
export function Sparkline({
  values,
  max,
  capacity = 60,
  height = 56,
  color = "var(--accent)",
}: {
  values: number[];
  max?: number;
  capacity?: number;
  height?: number;
  color?: string;
}) {
  const id = useId();
  const W = 300;
  const H = height;
  const top = Math.max(max ?? 0, ...values, 1e-9) * (max ? 1 : 1.15);
  const step = W / Math.max(capacity - 1, 1);
  // Alinea a la derecha: la muestra más reciente siempre en el borde.
  const offset = (capacity - values.length) * step;
  const pts = values.map((v, i) => [offset + i * step, H - 2 - (Math.max(v, 0) / top) * (H - 6)] as const);

  const line = pts.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  const area = pts.length ? `${line} L${W},${H} L${pts[0]![0].toFixed(1)},${H} Z` : "";

  return (
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className="block h-full w-full" aria-hidden>
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor={color} stopOpacity="0.22" />
          <stop offset="1" stopColor={color} stopOpacity="0" />
        </linearGradient>
      </defs>
      {[0.25, 0.5, 0.75].map((f) => (
        <line key={f} x1="0" x2={W} y1={H * f} y2={H * f} stroke="var(--line)" strokeDasharray="2 4" vectorEffect="non-scaling-stroke" />
      ))}
      {pts.length > 1 && (
        <>
          <path d={area} fill={`url(#${id})`} />
          <path d={line} fill="none" stroke={color} strokeWidth="1.5" vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
        </>
      )}
    </svg>
  );
}
