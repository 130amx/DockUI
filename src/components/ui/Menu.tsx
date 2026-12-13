import type { ReactNode } from "react";
import * as Dropdown from "@radix-ui/react-dropdown-menu";
import * as Context from "@radix-ui/react-context-menu";
import { cn } from "@/lib/cn";

/** Elemento de menú. `null` dibuja un separador. */
export type MenuItem =
  | {
      label: string;
      icon?: ReactNode;
      onSelect: () => void;
      danger?: boolean;
      disabled?: boolean;
      shortcut?: string;
    }
  | null;

const content =
  "z-50 min-w-48 overflow-hidden rounded-lg border border-line bg-surface p-1 shadow-pop animate-enter";
const item = cn(
  "flex h-7 cursor-default items-center gap-2 rounded-md px-2 text-xs text-fg-muted outline-none select-none",
  "data-[highlighted]:bg-surface-hover data-[highlighted]:text-fg data-[disabled]:opacity-40",
);
const separator = "my-1 h-px bg-line";

function Items({ items, Kit }: { items: MenuItem[]; Kit: typeof Dropdown | typeof Context }) {
  return (
    <>
      {items.map((it, i) =>
        it === null ? (
          <Kit.Separator key={i} className={separator} />
        ) : (
          <Kit.Item
            key={it.label}
            disabled={it.disabled}
            onSelect={it.onSelect}
            className={cn(item, it.danger && "data-[highlighted]:bg-danger/10 data-[highlighted]:text-danger")}
          >
            <span className="flex size-4 items-center justify-center text-fg-faint">{it.icon}</span>
            <span className="flex-1">{it.label}</span>
            {it.shortcut && <span className="text-2xs text-fg-faint">{it.shortcut}</span>}
          </Kit.Item>
        ),
      )}
    </>
  );
}

/** Menú desplegable anclado a un botón. */
export function DropdownMenu({
  trigger,
  items,
  align = "end",
  onOpenChange,
}: {
  trigger: ReactNode;
  items: MenuItem[];
  align?: "start" | "end";
  onOpenChange?: (open: boolean) => void;
}) {
  return (
    <Dropdown.Root modal={false} onOpenChange={onOpenChange}>
      <Dropdown.Trigger asChild>{trigger}</Dropdown.Trigger>
      <Dropdown.Portal>
        <Dropdown.Content align={align} sideOffset={4} className={content} onCloseAutoFocus={(e) => e.preventDefault()}>
          <Items items={items} Kit={Dropdown} />
        </Dropdown.Content>
      </Dropdown.Portal>
    </Dropdown.Root>
  );
}

/** Menú contextual (clic derecho) sobre `children`. */
export function ContextMenu({ items, children }: { items: MenuItem[]; children: ReactNode }) {
  return (
    <Context.Root modal={false}>
      <Context.Trigger asChild>{children}</Context.Trigger>
      <Context.Portal>
        <Context.Content className={content} onCloseAutoFocus={(e) => e.preventDefault()}>
          <Items items={items} Kit={Context} />
        </Context.Content>
      </Context.Portal>
    </Context.Root>
  );
}
