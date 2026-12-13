/** Marca de Dockly: una "D" formada por tres contenedores apilados (ver brand/logo.svg). */
export function LogoMark({ size = 20 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" fill="none" aria-hidden>
      <rect x="12" y="13" width="30" height="10" rx="3" fill="currentColor" />
      <rect x="12" y="27" width="40" height="10" rx="5" fill="var(--accent)" />
      <rect x="12" y="41" width="30" height="10" rx="3" fill="currentColor" />
    </svg>
  );
}
