import { useEffect } from "react";
import {
  createHashRouter,
  Navigate,
  Outlet,
  RouterProvider,
} from "react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { TooltipProvider } from "@radix-ui/react-tooltip";
import { Toaster } from "@/components/ui";
import { AppShell } from "./shell/AppShell";
import { RouteError } from "./RouteError";
import { DashboardPage } from "@/features/dashboard/DashboardPage";
import { ContainersPage } from "@/features/containers/ContainersPage";
import { useBackendBridge } from "@/features/connection/useEngineStatus";
import { NodexGate } from "@/features/nodex-app/NodexGate";
import { resolveTheme, useUi } from "@/stores/ui";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      refetchOnWindowFocus: false, // los eventos de Docker ya mantienen los datos al día
      staleTime: 5_000,
    },
  },
});

/** Redirige al Dashboard si las opciones avanzadas están desactivadas. */
function AdvancedOnly() {
  const advanced = useUi((s) => s.advanced);
  return advanced ? <Outlet /> : <Navigate to="/" replace />;
}

/**
 * Redirige al Dashboard si la extensión NodeX está desactivada. Si está
 * activada pero la app NodeX no está instalada, lo explica (NodexGate).
 */
function NodexOnly() {
  const enabled = useUi((s) => s.nodex);
  return enabled ? <NodexGate /> : <Navigate to="/" replace />;
}

/** Redirige al Dashboard si la extensión Hugging Face está desactivada. */
function HuggingFaceOnly() {
  const enabled = useUi((s) => s.huggingFace);
  return enabled ? <Outlet /> : <Navigate to="/" replace />;
}

const router = createHashRouter([
  {
    path: "/",
    element: <AppShell />,
    children: [
      {
        // Un fallo en una sección no tumba la app: la barra lateral sigue visible.
        errorElement: <RouteError />,
        children: [
          { index: true, element: <DashboardPage /> },
          { path: "containers", element: <ContainersPage /> },
          {
            path: "chat",
            lazy: () =>
              import("@/features/chat/ChatPage").then((m) => ({
                Component: m.ChatPage,
              })),
          },
          {
            element: <NodexOnly />,
            children: [
              {
                path: "nodex",
                lazy: () => import("@nodex/NodexLayout").then((m) => ({ Component: m.NodexLayout })),
                children: [
                  {
                    index: true,
                    lazy: () => import("@nodex/NodexHome").then((m) => ({ Component: m.NodexHome })),
                  },
                  {
                    path: "graph",
                    lazy: () => import("@nodex/graph/GraphView").then((m) => ({ Component: m.GraphView })),
                  },
                  {
                    path: "chats",
                    lazy: () => import("@nodex/chats/ChatsView").then((m) => ({ Component: m.ChatsView })),
                  },
                  {
                    path: "settings",
                    lazy: () => import("@nodex/settings/SettingsView").then((m) => ({ Component: m.SettingsView })),
                  },
                  {
                    path: "note",
                    lazy: () => import("@nodex/NoteView").then((m) => ({ Component: m.NoteView })),
                  },
                ],
              },
            ],
          },
          {
            element: <HuggingFaceOnly />,
            children: [
              {
                path: "models",
                lazy: () =>
                  import("@/features/huggingface/HuggingFacePage").then(
                    (m) => ({ Component: m.HuggingFacePage }),
                  ),
              },
            ],
          },
          {
            // Secciones avanzadas: solo accesibles con "Opciones avanzadas" activado.
            element: <AdvancedOnly />,
            children: [
              {
                path: "images",
                lazy: () =>
                  import("@/features/images/ImagesPage").then((m) => ({
                    Component: m.ImagesPage,
                  })),
              },
              {
                path: "volumes",
                lazy: () =>
                  import("@/features/volumes/VolumesPage").then((m) => ({
                    Component: m.VolumesPage,
                  })),
              },
              {
                path: "networks",
                lazy: () =>
                  import("@/features/networks/NetworksPage").then((m) => ({
                    Component: m.NetworksPage,
                  })),
              },
              {
                path: "terminal",
                lazy: () =>
                  import("@/features/terminal/TerminalPage").then((m) => ({
                    Component: m.TerminalPage,
                  })),
              },
            ],
          },
          {
            path: "settings",
            lazy: () =>
              import("@/features/settings/SettingsPage").then((m) => ({
                Component: m.SettingsPage,
              })),
          },
        ],
      },
    ],
  },
]);

function ThemeSync() {
  const theme = useUi((s) => s.theme);
  useEffect(() => {
    const apply = () =>
      (document.documentElement.dataset.theme = resolveTheme(theme));
    apply();
    if (theme !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [theme]);
  return null;
}

function BackendBridge() {
  useBackendBridge();
  return null;
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={300}>
        <ThemeSync />
        <BackendBridge />
        <RouterProvider router={router} />
        <Toaster />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
