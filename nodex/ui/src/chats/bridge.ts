import type { DocklyChat } from "../types";

/**
 * Puente con el Chat de Dockly. Solo existe cuando NodeX se muestra dentro de
 * Dockly: allí el apartado Chats puede importar las conversaciones actuales y
 * activar o desactivar el guardado automático. En la app NodeX es `null`.
 */
export interface DocklyBridge {
  /** Conversaciones actuales del Chat de Dockly. */
  chats: () => DocklyChat[];
  autoSave: () => boolean;
  setAutoSave: (on: boolean) => void;
}

let bridge: DocklyBridge | null = null;

export function registerDocklyBridge(b: DocklyBridge) {
  bridge = b;
}

export function docklyBridge(): DocklyBridge | null {
  return bridge;
}
