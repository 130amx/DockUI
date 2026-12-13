import { useEffect } from "react";
import { Outlet, NavLink, useLocation } from "react-router";
import { AppWindow, Command, FolderTree, Home, MessagesSquare, Search, Settings, Waypoints } from "lucide-react";
import { Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { nodexHost, nodexPath } from "./base";
import { toast } from "@/components/ui";
import { useAutoSyncClaude, useNodexLive, useNodexStatus } from "./hooks";
import { useNodexUi } from "./store";
import { Explorer } from "./explorer/Explorer";
import { VaultSetup } from "./VaultSetup";
import { SearchDialog } from "./search/SearchDialog";
import { CommandPalette } from "./palette/CommandPalette";

/**
 * Espacio NodeX: barra de iconos propia (búsqueda, inicio, grafo, chats y
 * explorador), explorador plegable y contenido.
 */
export function NodexLayout() {
  const status = useNodexStatus();
  useNodexLive();
  useAutoSyncClaude(!!status.data?.vault);
  const explorerOpen = useNodexUi((s) => s.explorerOpen);
  const toggleExplorer = useNodexUi((s) => s.toggleExplorer);
  const openSearch = useNodexUi((s) => s.openSearch);
  const setPalette = useNodexUi((s) => s.setPalette);

  // Ctrl+K (o Ctrl+Mayús+F): búsqueda global. Ctrl+P: paleta de comandos.
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === "k" || (e.shiftKey && k === "f")) {
        e.preventDefault();
        useNodexUi.getState().closeSearch();
        setPalette(false);
        openSearch();
      } else if (k === "p" && !e.shiftKey) {
        e.preventDefault(); // evita el diálogo de imprimir del WebView
        useNodexUi.getState().closeSearch();
        setPalette(!useNodexUi.getState().palette);
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [openSearch, setPalette]);

  if (status.isPending) {
    return (
      <div className="flex h-full items-center justify-center gap-2 text-sm text-fg-muted">
        <Spinner /> Abriendo NodeX…
      </div>
    );
  }
  if (!status.data?.vault) return <VaultSetup status={status.data} />;

  return (
    <div className="flex h-full min-h-0">
      <nav className="flex w-11 shrink-0 flex-col items-center gap-1 border-r border-line bg-subtle/60 py-2" aria-label="NodeX">
        <button
          onClick={() => openSearch()}
          title="Buscar (Ctrl+K)"
          aria-label="Buscar"
          className="flex size-8 items-center justify-center rounded-md text-fg-faint transition-colors hover:bg-surface-hover hover:text-fg-muted"
        >
          <Search size={16} strokeWidth={1.75} />
        </button>
        <RailLink to={nodexPath()} end label="Inicio" icon={<Home size={16} strokeWidth={1.75} />} />
        <RailLink to={nodexPath("graph")} label="Grafo" icon={<Waypoints size={16} strokeWidth={1.75} />} />
        <RailLink to={nodexPath("chats")} label="Chats" icon={<MessagesSquare size={16} strokeWidth={1.75} />} />
        <button
          onClick={toggleExplorer}
          aria-pressed={explorerOpen}
          title={explorerOpen ? "Ocultar explorador" : "Mostrar explorador"}
          aria-label="Explorador"
          className={cn(
            "flex size-8 items-center justify-center rounded-md transition-colors",
            explorerOpen ? "bg-surface-hover text-knowledge" : "text-fg-faint hover:bg-surface-hover hover:text-fg-muted",
          )}
        >
          <FolderTree size={16} strokeWidth={1.75} />
        </button>
        <div className="flex-1" />
        <OpenInAppButton />
        <button
          onClick={() => setPalette(true)}
          title="Comandos (Ctrl+P)"
          aria-label="Comandos"
          className="flex size-8 items-center justify-center rounded-md text-fg-faint transition-colors hover:bg-surface-hover hover:text-fg-muted"
        >
          <Command size={16} strokeWidth={1.75} />
        </button>
        <RailLink to={nodexPath("settings")} label="Ajustes de NodeX" icon={<Settings size={16} strokeWidth={1.75} />} />
      </nav>
      {explorerOpen && <Explorer />}
      <section className="relative min-w-0 flex-1 overflow-y-auto">
        <Outlet />
      </section>
      <SearchDialog />
      <CommandPalette />
    </div>
  );
}

function RailLink({ to, end, label, icon }: { to: string; end?: boolean; label: string; icon: React.ReactNode }) {
  return (
    <NavLink
      to={to}
      end={end}
      title={label}
      aria-label={label}
      className={({ isActive }) =>
        cn(
          "flex size-8 items-center justify-center rounded-md transition-colors",
          isActive ? "bg-surface-hover text-knowledge" : "text-fg-faint hover:bg-surface-hover hover:text-fg-muted",
        )
      }
    >
      {icon}
    </NavLink>
  );
}

/** Solo dentro de Dockly: abre la nota actual (o NodeX) en la app NodeX. */
function OpenInAppButton() {
  const { pathname, search } = useLocation();
  const openInApp = nodexHost().openInApp;
  if (!openInApp) return null;
  const note = pathname.endsWith("/note") ? new URLSearchParams(search).get("path") : null;
  const label = note ? "Abrir esta nota en NodeX" : "Abrir NodeX";
  return (
    <button
      onClick={() => void openInApp(note).catch((e: Error) => toast.error("No se pudo abrir NodeX", e.message))}
      title={label}
      aria-label={label}
      className="flex size-8 items-center justify-center rounded-md text-fg-faint transition-colors hover:bg-surface-hover hover:text-fg-muted"
    >
      <AppWindow size={16} strokeWidth={1.75} />
    </button>
  );
}
