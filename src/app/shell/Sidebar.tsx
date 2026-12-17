import { NavLink } from "react-router";
import {
  Boxes,
  Download,
  Database,
  Layers,
  LayoutGrid,
  MessagesSquare,
  Network,
  PanelLeftClose,
  PanelLeftOpen,
  Settings,
  SquareTerminal,
} from "lucide-react";
import type { ComponentType } from "react";
import { cn } from "@/lib/cn";
import { LogoMark, NodexMark } from "@/components/ui";
import { useUi } from "@/stores/ui";
import { useNodexApp } from "@/features/nodex-app/store";
import { EngineIndicator } from "./EngineIndicator";

interface NavItem {
  to: string;
  label: string;
  icon: ComponentType<{ size?: number; strokeWidth?: number; className?: string }>;
  /** Solo visible con "Opciones avanzadas" activado en Ajustes. */
  advanced?: boolean;
  /** Solo visible con la extensión activada en Ajustes → Extensiones. */
  extension?: "huggingFace" | "nodex";
}

export const NAV: NavItem[] = [
  { to: "/", label: "Dashboard", icon: LayoutGrid },
  { to: "/containers", label: "Contenedores", icon: Boxes },
  { to: "/chat", label: "Chat", icon: MessagesSquare },
  { to: "/nodex", label: "NodeX", icon: NodexMark, extension: "nodex" },
  { to: "/models", label: "Hugging Face", icon: Download, extension: "huggingFace" },
  { to: "/images", label: "Imágenes", icon: Layers, advanced: true },
  { to: "/volumes", label: "Volúmenes", icon: Database, advanced: true },
  { to: "/networks", label: "Redes", icon: Network, advanced: true },
  { to: "/terminal", label: "Terminal", icon: SquareTerminal, advanced: true },
];

/** Rutas de las secciones avanzadas (para protegerlas cuando están ocultas). */
export const ADVANCED_PATHS = NAV.filter((n) => n.advanced).map((n) => n.to);

function Item({ item, collapsed }: { item: NavItem; collapsed: boolean }) {
  const Icon = item.icon;
  return (
    <NavLink
      to={item.to}
      end={item.to === "/"}
      title={collapsed ? item.label : undefined}
      className={({ isActive }) =>
        cn(
          "group relative flex h-8 items-center gap-2.5 rounded-md px-2.5 text-sm font-medium",
          "transition-colors duration-120",
          collapsed && "justify-center px-0",
          isActive
            ? "bg-surface-hover text-fg"
            : "text-fg-muted hover:bg-surface-hover/60 hover:text-fg",
        )
      }
    >
      {({ isActive }) => (
        <>
          <Icon
            size={16}
            strokeWidth={1.75}
            className={cn("shrink-0", isActive ? "text-accent" : "text-fg-faint group-hover:text-fg-muted")}
          />
          {!collapsed && <span className="truncate">{item.label}</span>}
        </>
      )}
    </NavLink>
  );
}

export function Sidebar() {
  const collapsed = useUi((s) => s.sidebarCollapsed);
  const toggle = useUi((s) => s.toggleSidebar);
  const advanced = useUi((s) => s.advanced);
  const nodexInstalled = useNodexApp((s) => s.app?.installed === true);
  const extensions = { huggingFace: useUi((s) => s.huggingFace), nodex: useUi((s) => s.nodex) && nodexInstalled };
  const basicItems = NAV.filter((n) => !n.advanced && (!n.extension || extensions[n.extension]));
  const advancedItems = NAV.filter((n) => n.advanced);

  return (
    <aside
      className={cn(
        "flex shrink-0 flex-col border-r border-line bg-subtle transition-[width] duration-240 ease-out-soft",
        collapsed ? "w-14" : "w-56",
      )}
    >
      <div className={cn("flex h-14 items-center gap-2.5 px-4", collapsed && "justify-center px-0")}>
        <span className="text-fg">
          <LogoMark size={22} />
        </span>
        {!collapsed && <span className="text-[15px] font-semibold tracking-tight">DockUI</span>}
      </div>

      <nav className={cn("flex flex-1 flex-col gap-0.5", collapsed ? "px-2" : "px-3")}>
        {basicItems.map((item) => (
          <Item key={item.to} item={item} collapsed={collapsed} />
        ))}
        {advanced && (
          <div className="animate-enter flex flex-col gap-0.5">
            {collapsed ? (
              <div className="mx-2 my-2 border-t border-line" />
            ) : (
              <div className="px-2.5 pt-4 pb-1 text-2xs font-medium tracking-wide text-fg-faint uppercase">
                Avanzado
              </div>
            )}
            {advancedItems.map((item) => (
              <Item key={item.to} item={item} collapsed={collapsed} />
            ))}
          </div>
        )}
      </nav>

      <div className={cn("flex flex-col gap-0.5 pb-3", collapsed ? "px-2" : "px-3")}>
        <EngineIndicator collapsed={collapsed} />
        <Item item={{ to: "/settings", label: "Ajustes", icon: Settings }} collapsed={collapsed} />
        <button
          onClick={toggle}
          title={collapsed ? "Expandir barra lateral" : "Contraer barra lateral"}
          className={cn(
            "flex h-8 items-center gap-2.5 rounded-md px-2.5 text-sm text-fg-faint transition-colors duration-120 hover:bg-surface-hover/60 hover:text-fg",
            collapsed && "justify-center px-0",
          )}
        >
          {collapsed ? <PanelLeftOpen size={16} strokeWidth={1.75} /> : <PanelLeftClose size={16} strokeWidth={1.75} />}
          {!collapsed && <span>Contraer</span>}
        </button>
      </div>
    </aside>
  );
}
