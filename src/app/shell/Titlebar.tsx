import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "lucide-react";
import { cn } from "@/lib/cn";

const win = getCurrentWindow();

function WindowButton({
  label,
  onClick,
  danger,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      aria-label={label}
      title={label}
      onClick={onClick}
      className={cn(
        "flex h-full w-11 items-center justify-center text-fg-muted transition-colors duration-120",
        danger ? "hover:bg-[#e81123] hover:text-white" : "hover:bg-surface-hover hover:text-fg",
      )}
    >
      {children}
    </button>
  );
}

/** Barra de título propia. Toda la franja es arrastrable salvo los controles. */
export function Titlebar({ children }: { children?: React.ReactNode }) {
  return (
    <header
      data-tauri-drag-region
      onDoubleClick={() => void win.toggleMaximize()}
      className="flex h-10 shrink-0 items-center border-b border-line bg-canvas"
    >
      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center px-4">
        {children}
      </div>
      <div className="flex h-full" onDoubleClick={(e) => e.stopPropagation()}>
        <WindowButton label="Minimizar" onClick={() => void win.minimize()}>
          <Minus size={14} strokeWidth={1.5} />
        </WindowButton>
        <WindowButton label="Maximizar" onClick={() => void win.toggleMaximize()}>
          <Square size={11} strokeWidth={1.5} />
        </WindowButton>
        <WindowButton label="Cerrar" danger onClick={() => void win.close()}>
          <X size={15} strokeWidth={1.5} />
        </WindowButton>
      </div>
    </header>
  );
}
