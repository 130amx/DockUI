import { isRouteErrorResponse, useNavigate, useRouteError } from "react-router";
import { AlertTriangle, RotateCw } from "lucide-react";
import { Button } from "@/components/ui";

/**
 * Error inesperado al pintar una sección: en lugar de una pantalla en blanco,
 * se explica y se ofrece volver a intentarlo sin cerrar la app.
 */
export function RouteError() {
  const error = useRouteError();
  const navigate = useNavigate();
  const message = isRouteErrorResponse(error)
    ? `${error.status} ${error.statusText}`
    : error instanceof Error
      ? error.message
      : String(error);
  // Tras actualizar la app, un fragmento de código antiguo puede no encontrarse.
  const stale = /dynamically imported module|Failed to fetch/i.test(message);
  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="max-w-md text-center">
        <div className="mx-auto flex size-10 items-center justify-center rounded-full bg-danger/10 text-danger">
          <AlertTriangle size={18} />
        </div>
        <h2 className="mt-4 text-sm font-medium text-fg">Esta sección ha fallado</h2>
        <p className="mt-1.5 text-xs text-fg-muted">
          {stale ? "La app se ha actualizado. Recarga para continuar." : "Algo no ha ido bien al mostrarla. El resto de DockUI sigue funcionando."}
        </p>
        <pre className="selectable mt-3 max-h-32 overflow-auto rounded-md border border-line bg-subtle p-2 text-left font-mono text-2xs text-fg-muted whitespace-pre-wrap">
          {message}
        </pre>
        <div className="mt-4 flex justify-center gap-2">
          <Button variant="ghost" onClick={() => navigate("/")}>
            Ir al inicio
          </Button>
          <Button icon={<RotateCw size={13} />} onClick={() => window.location.reload()}>
            Recargar
          </Button>
        </div>
      </div>
    </div>
  );
}
