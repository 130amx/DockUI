import { nodexInstalled } from "@/features/nodex-app/store";
import { registerDocklyBridge } from "@nodex/chats/bridge";
import type { DocklyChat } from "@nodex/types";
import { useUi } from "@/stores/ui";
import type { Conversation } from "./store";

/** Conversación del Chat → formato que guarda NodeX. */
export function toDocklyChat(c: Conversation): DocklyChat {
  return {
    id: c.id,
    title: c.title,
    model: c.modelName,
    updatedAt: c.updatedAt,
    messages: c.messages
      .filter((m) => m.status !== "error" && m.content.trim())
      .map((m) => ({ role: m.role, content: m.content })),
  };
}

/**
 * Guarda una conversación en NodeX (Chats/Dockly) al terminar cada respuesta,
 * si la extensión NodeX y el guardado automático están activos. Si no hay
 * carpeta de notas elegida no hace nada: el Chat funciona igual.
 */
export async function saveToNodex(c: Conversation | undefined) {
  const ui = useUi.getState();
  if (!c || !ui.nodex || !ui.saveChatsToNodex || !nodexInstalled()) return;
  const chat = toDocklyChat(c);
  if (chat.messages.length === 0) return;
  try {
    const { nodexApi } = await import("@nodex/api");
    await nodexApi.saveDocklyChats([chat]);
  } catch (e) {
    console.warn("NodeX: no se pudo guardar el chat", e);
  }
}

/** Da acceso al apartado Chats de NodeX (dentro de Dockly) a las conversaciones. */
export function registerChatBridge(getConversations: () => Conversation[]) {
  registerDocklyBridge({
    chats: () => getConversations().map(toDocklyChat).filter((c) => c.messages.length > 0),
    autoSave: () => useUi.getState().saveChatsToNodex,
    setAutoSave: (on) => useUi.getState().setSaveChatsToNodex(on),
  });
}
