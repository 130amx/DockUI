import { useEffect } from "react";
import { createHashRouter, RouterProvider, useRouteError } from "react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { TooltipProvider } from "@radix-ui/react-tooltip";
import { Button, Toaster } from "@/components/ui";
import { useNodexUi } from "@nodex/store";
import { noteHref } from "@nodex/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { startAutoSync } from "@nodex/autosync";

// Claude Code y las exportaciones de claude.ai entran solas en NodeX.
startAutoSync();

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: 1, staleTime: 2_000 } },
});

const router = createHashRouter([
  {
    path: "/",
    errorElement: <RouteError />,
    lazy: () => import("@nodex/NodexLayout").then((m) => ({ Component: m.NodexLayout })),
    children: [
      { index: true, lazy: () => import("@nodex/NodexHome").then((m) => ({ Component: m.NodexHome })) },
      { path: "graph", lazy: () => import("@nodex/graph/GraphView").then((m) => ({ Component: m.GraphView })) },
      { path: "chats", lazy: () => import("@nodex/chats/ChatsView").then((m) => ({ Component: m.ChatsView })) },
      { path: "settings", lazy: () => import("@nodex/settings/SettingsView").then((m) => ({ Component: m.SettingsView })) },
      { path: "note", lazy: () => import("@nodex/NoteView").then((m) => ({ Component: m.NoteView })) },
    ],
  },
]);

/** Tema elegido en Ajustes; «Sistema» sigue al de Windows. */
function useTheme() {
  const theme = useNodexUi((s) => s.theme);
  useEffect(() => {
    const mq = matchMedia("(prefers-color-scheme: light)");
    const apply = () =>
      (document.documentElement.dataset.theme = theme === "system" ? (mq.matches ? "light" : "dark") : theme);
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [theme]);
}

/**
 * Notas que piden abrir desde fuera: al arrancar con `--open` o, si NodeX ya
 * estaba abierto, desde otra instancia (botón «Abrir en NodeX» de Dockly).
 */
function useOpenRequests() {
  useEffect(() => {
    const open = (path: string | null) => {
      if (path) void router.navigate(noteHref(path.replace(/\\/g, "/")));
    };
    void invoke<string | null>("nodex_launch_note").then(open);
    const off = listen<string>("nodex://open", (e) => open(e.payload));
    return () => void off.then((f) => f());
  }, []);
}

export function App() {
  useTheme();
  useOpenRequests();
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={300}>
        <div className="h-screen bg-canvas text-fg">
          <RouterProvider router={router} />
        </div>
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
  );
}

function RouteError() {
  const error = useRouteError() as Error | undefined;
  return (
    <div className="flex h-screen flex-col items-center justify-center gap-3 p-8 text-center">
      <p className="text-sm font-medium text-fg">Algo ha fallado en NodeX</p>
      <p className="max-w-md text-xs text-fg-faint">{error?.message ?? String(error)}</p>
      <Button size="sm" onClick={() => location.reload()}>
        Recargar
      </Button>
    </div>
  );
}
