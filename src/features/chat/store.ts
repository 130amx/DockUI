import { create } from "zustand";
import { persist } from "zustand/middleware";
import { api } from "@/lib/ipc";
import { nodexContext, registerChatBridge, saveToNodex, type NoteSource } from "./nodex";
import type { AiModel, ChatMessage, ChatStats } from "@/types";
import { withFiles, type Attachments, type FileAttachment } from "./attachments";

export interface UiMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  status?: "streaming" | "done" | "stopped" | "error";
  stats?: ChatStats | null;
  /** El modelo se está cargando en memoria (antes de empezar a responder). */
  loading?: boolean;
  error?: string;
  /** Notas de NodeX que se le pasaron al modelo para esta respuesta. */
  sources?: NoteSource[];
  /** Herramientas que pidió el modelo (modo herramientas; no se ejecutan). */
  toolCalls?: ToolCall[];
  /** Imágenes adjuntas (base64 JPEG). */
  images?: string[];
  /** Archivos de texto adjuntos. */
  files?: FileAttachment[];
}

/** Lo que el modelo ve de sus respuestas anteriores: el texto y, si pidió
 *  herramientas, cuáles fueron y que no se ejecutaron (para que no crea que sí). */
function assistantText(m: UiMessage): string {
  const text = stripThinking(m.content);
  if (!m.toolCalls?.length) return text;
  const calls = m.toolCalls.map((c) => `${c.name}(${JSON.stringify(c.arguments)})`).join(", ");
  return `${text}\n\n[Herramientas pedidas: ${calls}. No se ejecutaron: es un modo de prueba.]`.trim();
}

export interface ToolCall {
  name: string;
  arguments: Record<string, unknown>;
  /** "read" | "write" | "danger" (conversaciones antiguas: sin nivel). */
  level?: string;
}

export interface Conversation {
  id: string;
  title: string;
  modelId: string | null;
  modelName: string | null;
  messages: UiMessage[];
  updatedAt: number;
}

interface ChatState {
  conversations: Conversation[];
  activeId: string | null;
  /** Último modelo elegido: se usa por defecto en conversaciones nuevas. */
  preferredModelId: string | null;
  /** Conversaciones con una respuesta en curso (no se guarda). */
  streaming: Record<string, true>;
  /** Modo herramientas: se ofrecen herramientas simuladas al modelo. */
  toolsEnabled: boolean;

  setToolsEnabled: (on: boolean) => void;
  newConversation: () => void;
  select: (id: string) => void;
  remove: (id: string) => void;
  setModel: (model: AiModel) => void;
  send: (text: string, model: AiModel, attachments?: Attachments) => Promise<void>;
  stop: (conversationId: string) => void;
}

const MAX_CONVERSATIONS = 50;
const FLUSH_MS = 50;

const uid = () => crypto.randomUUID();

/** Funciones para detener las respuestas en curso, por conversación. */
const cancels = new Map<string, () => void>();

/** Quita el razonamiento (<think>…</think>) antes de reenviar el historial al modelo. */
function stripThinking(text: string): string {
  return text.replace(/<think>[\s\S]*?(<\/think>|$)/g, "").trim();
}

export const useChat = create<ChatState>()(
  persist(
    (set, get) => {
      const patchConversation = (id: string, fn: (c: Conversation) => Conversation) =>
        set((s) => ({
          conversations: s.conversations.map((c) => (c.id === id ? fn(c) : c)),
        }));

      const patchMessage = (convId: string, msgId: string, fn: (m: UiMessage) => UiMessage) =>
        patchConversation(convId, (c) => ({
          ...c,
          updatedAt: Date.now(),
          messages: c.messages.map((m) => (m.id === msgId ? fn(m) : m)),
        }));

      const finish = (convId: string) => {
        cancels.delete(convId);
        set((s) => {
          const { [convId]: _, ...rest } = s.streaming;
          return { streaming: rest };
        });
        void saveToNodex(get().conversations.find((c) => c.id === convId));
      };

      return {
        conversations: [],
        activeId: null,
        preferredModelId: null,
        streaming: {},
        toolsEnabled: false,

        setToolsEnabled: (on) => set({ toolsEnabled: on }),

        newConversation: () => set({ activeId: null }),

        select: (id) => set({ activeId: id }),

        remove: (id) => {
          cancels.get(id)?.();
          finish(id);
          set((s) => ({
            conversations: s.conversations.filter((c) => c.id !== id),
            activeId: s.activeId === id ? null : s.activeId,
          }));
        },

        setModel: (model) => {
          set({ preferredModelId: model.id });
          const { activeId } = get();
          if (activeId) {
            patchConversation(activeId, (c) => ({ ...c, modelId: model.id, modelName: model.name }));
          }
        },

        send: async (text, model, attachments) => {
          const content = text.trim();
          const images = attachments?.images.length ? attachments.images : undefined;
          const files = attachments?.files.length ? attachments.files : undefined;
          if (!content && !images && !files) return;
          const titleText =
            content || (files ? files.map((f) => f.name).join(", ") : images!.length > 1 ? "Imágenes" : "Imagen");

          // Crea la conversación si es la primera pregunta.
          let convId = get().activeId;
          if (!convId || !get().conversations.some((c) => c.id === convId)) {
            convId = uid();
            const conv: Conversation = {
              id: convId,
              title: titleText.length > 48 ? `${titleText.slice(0, 48)}…` : titleText,
              modelId: model.id,
              modelName: model.name,
              messages: [],
              updatedAt: Date.now(),
            };
            set((s) => ({
              conversations: [conv, ...s.conversations].slice(0, MAX_CONVERSATIONS),
              activeId: convId,
            }));
          }
          const id = convId;
          if (get().streaming[id]) return;

          const history = get().conversations.find((c) => c.id === id)?.messages ?? [];
          // Solo la última imagen que se adjuntó viaja con la conversación: el
          // modelo la vuelve a procesar en cada respuesta y es lento.
          const keepImagesOf = images ? null : ([...history].reverse().find((m) => m.images)?.id ?? null);
          const payload: ChatMessage[] = [
            ...history
              .filter((m) => m.status !== "error" && (m.content.trim() || m.toolCalls?.length || m.images || m.files))
              .map(
                (m): ChatMessage => ({
                  role: m.role,
                  content: m.role === "assistant" ? assistantText(m) : withFiles(m.content, m.files),
                  ...(m.images && m.id === keepImagesOf ? { images: m.images } : {}),
                }),
              ),
            { role: "user", content: withFiles(content, files), ...(images ? { images } : {}) },
          ];

          const userMsg: UiMessage = { id: uid(), role: "user", content, images, files };
          const reply: UiMessage = { id: uid(), role: "assistant", content: "", status: "streaming" };
          patchConversation(id, (c) => ({
            ...c,
            modelId: model.id,
            modelName: model.name,
            updatedAt: Date.now(),
            messages: [...c.messages, userMsg, reply],
          }));
          set((s) => ({ streaming: { ...s.streaming, [id]: true }, preferredModelId: model.id }));

          // Antes de preguntar, las notas de NodeX relacionadas (si las hay)
          // van como mensaje de sistema solo para esta respuesta.
          const ctx = await nodexContext(content || titleText, id);
          if (ctx) {
            payload.unshift({ role: "system", content: ctx.system });
            patchMessage(id, reply.id, (m) => ({ ...m, sources: ctx.sources }));
          }
          // Detenida mientras se consultaba NodeX.
          if (!get().streaming[id]) return;

          // Los tokens se agrupan y se aplican cada 50 ms.
          let buffer = "";
          let timer: ReturnType<typeof setTimeout> | undefined;
          const flush = () => {
            timer = undefined;
            if (!buffer) return;
            const chunk = buffer;
            buffer = "";
            patchMessage(id, reply.id, (m) => ({ ...m, content: m.content + chunk }));
          };

          try {
            const cancel = await api.ai.chat(model.id, payload, (c) => {
              if (c.type === "delta") {
                buffer += c.text;
                timer ??= setTimeout(flush, FLUSH_MS);
              } else if (c.type === "loading") {
                patchMessage(id, reply.id, (m) => ({ ...m, loading: c.loading }));
              } else if (c.type === "toolCall") {
                clearTimeout(timer);
                flush();
                const call: ToolCall = { name: c.name, arguments: c.arguments, level: c.level };
                patchMessage(id, reply.id, (m) => ({ ...m, toolCalls: [...(m.toolCalls ?? []), call] }));
              } else {
                clearTimeout(timer);
                flush();
                patchMessage(id, reply.id, (m) =>
                  c.type === "done"
                    ? { ...m, status: "done", stats: c.stats }
                    : { ...m, status: "error", error: c.message },
                );
                finish(id);
              }
            }, get().toolsEnabled);
            // Si la respuesta ya terminó antes de recibir la función, no se guarda.
            if (get().streaming[id]) cancels.set(id, cancel);
          } catch (e) {
            patchMessage(id, reply.id, (m) => ({ ...m, status: "error", error: (e as Error).message }));
            finish(id);
          }
        },

        stop: (conversationId) => {
          cancels.get(conversationId)?.();
          set((s) => ({
            conversations: s.conversations.map((c) =>
              c.id !== conversationId
                ? c
                : {
                    ...c,
                    messages: c.messages.map((m) => (m.status === "streaming" ? { ...m, status: "stopped" } : m)),
                  },
            ),
          }));
          finish(conversationId);
        },
      };
    },
    {
      name: "dockly-chat",
      version: 1,
      // Las respuestas en curso no sobreviven a un reinicio.
      partialize: (s) => ({
        conversations: s.conversations,
        activeId: s.activeId,
        preferredModelId: s.preferredModelId,
        toolsEnabled: s.toolsEnabled,
      }),
      onRehydrateStorage: () => (state) => {
        if (!state) return;
        state.conversations = state.conversations.map((c) => ({
          ...c,
          messages: c.messages.map((m) => (m.status === "streaming" ? { ...m, status: "stopped" } : m)),
        }));
      },
    },
  ),
);

registerChatBridge(() => useChat.getState().conversations);
