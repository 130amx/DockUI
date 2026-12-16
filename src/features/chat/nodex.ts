import { nodexInstalled } from "@/features/nodex-app/store";
import { registerDocklyBridge } from "@nodex/chats/bridge";
import type { DocklyChat, NoteContext } from "@nodex/types";
import { useUi } from "@/stores/ui";
import type { Conversation, UiMessage } from "./store";

/** En NodeX se apunta qué se adjuntó (no el contenido: puede ser grande). */
function withAttachmentNote(m: UiMessage): string {
  const parts = [
    ...(m.images?.length ? [m.images.length === 1 ? "1 imagen" : `${m.images.length} imágenes`] : []),
    ...(m.files ?? []).map((f) => f.name),
  ];
  return parts.length ? `${m.content}\n\n_Adjuntos: ${parts.join(", ")}_`.trim() : m.content;
}

/** Conversación del Chat → formato que guarda NodeX. */
export function toDocklyChat(c: Conversation): DocklyChat {
  return {
    id: c.id,
    title: c.title,
    model: c.modelName,
    updatedAt: c.updatedAt,
    messages: c.messages
      .filter((m) => m.status !== "error" && (m.content.trim() || m.images?.length || m.files?.length))
      .map((m) => ({ role: m.role, content: withAttachmentNote(m) })),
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

/** Nota de NodeX que se le pasó al modelo (se muestra bajo la respuesta). */
export interface NoteSource {
  path: string;
  title: string;
}

/** Lo que tarda como mucho la consulta: si NodeX va lento, se responde sin notas. */
const CONTEXT_TIMEOUT_MS = 2500;

/**
 * Notas de NodeX relacionadas con la pregunta, como mensaje de sistema para
 * el modelo local (que no puede buscarlas por su cuenta). Null si NodeX no
 * está disponible, la opción está apagada o no hay nada relacionado.
 */
export async function nodexContext(
  question: string,
  conversationId: string,
): Promise<{ system: string; sources: NoteSource[] } | null> {
  const ui = useUi.getState();
  if (!ui.nodex || !ui.chatReadsNodex || !nodexInstalled()) return null;
  try {
    const { nodexApi } = await import("@nodex/api");
    const timeout = new Promise<NoteContext[]>((resolve) => setTimeout(() => resolve([]), CONTEXT_TIMEOUT_MS));
    const notes = await Promise.race([nodexApi.related(question, conversationId, 3), timeout]);
    if (notes.length === 0) return null;
    const blocks = notes.map((n) => `### «${n.title}» (${n.path})${n.source ? " · chat guardado" : ""}\n${n.excerpt}`);
    const system =
      "Tienes acceso a fragmentos de NodeX, las notas personales del usuario, que pueden estar relacionados con su pregunta. " +
      "Úsalos solo si ayudan a responder; si no son relevantes, ignóralos sin mencionarlos. " +
      "Si usas uno, di de qué nota sale por su título. No inventes contenido de notas que no aparezca aquí.\n\n" +
      blocks.join("\n\n");
    return { system, sources: notes.map((n) => ({ path: n.path, title: n.title })) };
  } catch (e) {
    console.warn("NodeX: no se pudo consultar", e);
    return null;
  }
}
