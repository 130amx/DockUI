import { useEffect } from "react";
import { Outlet, useLocation } from "react-router";
import { Titlebar } from "./Titlebar";
import { Sidebar, NAV } from "./Sidebar";
import { ConnectionGate } from "./ConnectionGate";
import { useUi } from "@/stores/ui";

const COLLAPSE_BELOW = 1000;

function usePageTitle(): string {
  const { pathname } = useLocation();
  if (pathname.startsWith("/settings")) return "Ajustes";
  return NAV.find((n) => (n.to === "/" ? pathname === "/" : pathname.startsWith(n.to)))?.label ?? "";
}

/** Contrae la barra lateral automáticamente en ventanas estrechas. */
function useResponsiveSidebar() {
  useEffect(() => {
    const mq = window.matchMedia(`(max-width: ${COLLAPSE_BELOW - 1}px)`);
    const apply = () => {
      const { sidebarCollapsed, toggleSidebar } = useUi.getState();
      if (mq.matches && !sidebarCollapsed) toggleSidebar();
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, []);
}

export function AppShell() {
  const title = usePageTitle();
  useResponsiveSidebar();

  return (
    <div className="flex h-full">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <Titlebar>
          <span className="text-sm font-medium text-fg-muted">{title}</span>
        </Titlebar>
        <main className="relative min-h-0 flex-1 overflow-y-auto">
          <ConnectionGate>
            <Outlet />
          </ConnectionGate>
        </main>
      </div>
    </div>
  );
}
