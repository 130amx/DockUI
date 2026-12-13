import { useState, type ReactNode } from "react";
import { Button } from "./Button";
import { Dialog } from "./Dialog";

/**
 * Confirmación obligatoria para operaciones destructivas. Muestra siempre el
 * nombre del recurso afectado y permite opciones extra (casillas).
 */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  resource,
  description,
  confirmLabel,
  onConfirm,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  resource: string;
  description: ReactNode;
  confirmLabel: string;
  onConfirm: () => Promise<unknown>;
  children?: ReactNode;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      await onConfirm();
      onOpenChange(false);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (!o) setError(null);
        onOpenChange(o);
      }}
      dismissable={!busy}
      title={title}
      footer={
        <>
          <Button variant="ghost" disabled={busy} onClick={() => onOpenChange(false)}>
            Cancelar
          </Button>
          <Button variant="danger" loading={busy} onClick={run} autoFocus>
            {confirmLabel}
          </Button>
        </>
      }
    >
      <div className="rounded-md border border-line bg-subtle px-3 py-2 font-mono text-xs text-fg">{resource}</div>
      <p className="mt-3 text-sm text-fg-muted">{description}</p>
      {children && <div className="mt-4 space-y-2">{children}</div>}
      {error && <p className="selectable mt-3 text-xs text-danger">{error}</p>}
    </Dialog>
  );
}
