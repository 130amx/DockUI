/**
 * Marca de NodeX: una «X» formada por dos aristas que se cruzan en un nodo
 * central, con nodos en los extremos. Acepta las mismas props que un icono
 * de lucide para usarse en la barra lateral.
 */
export function NodexMark({
  size = 16,
  strokeWidth = 1.75,
  className,
}: {
  size?: number;
  strokeWidth?: number;
  className?: string;
}) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={strokeWidth} strokeLinecap="round" className={className} aria-hidden>
      <path d="M6.5 6.5 10 10M14 14l3.5 3.5M17.5 6.5 14 10M10 14l-3.5 3.5" />
      <circle cx="12" cy="12" r="2.6" fill="currentColor" stroke="none" />
      <circle cx="4.75" cy="4.75" r="2" />
      <circle cx="19.25" cy="4.75" r="2" />
      <circle cx="4.75" cy="19.25" r="2" />
      <circle cx="19.25" cy="19.25" r="2" />
    </svg>
  );
}
