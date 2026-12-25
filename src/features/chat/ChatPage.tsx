import { useEffect, useMemo, useRef } from "react";
import { useNavigate } from "react-router";
import { FileText, MessageSquarePlus, NotebookText, Trash2, TriangleAlert, Wrench } from "lucide-react";
import { LogoMark, Spinner } from "@/components/ui";
import { cn } from "@/lib/cn";
import { formatBytes, formatRelative } from "@/lib/format";
import type { AiModel } from "@/types";
import { Composer } from "./Composer";
import { MessageContent } from "./MessageContent";
import { ModelPicker } from "./ModelPicker";
import { GpuFit } from "@/features/gpu/GpuFit";
import { useChat, type UiMessage } from "./store";
import { useAiModels } from "./useAiModels";
import { LocalAiCard } from "@/features/local-ai/LocalAiCard";

function ConversationList() {
  const conversations = useChat((s) => s.conversations);
  const activeId = useChat((s) => s.activeId);
  const streaming = useChat((s) => s.streaming);
  const { newConversation, select, remove } = useChat.getState();

  return (
    <aside className="hidden w-60 shrink-0 flex-col border-r border-line bg-subtle/50 md:flex">
      <div className="p-3">
        <button
          onClick={newConversation}
          className="flex h-8 w-full items-center gap-2 rounded-md border border-line-strong bg-surface px-3 text-sm font-medium text-fg transition-colors duration-120 hover:bg-surface-hover"
        >
          <MessageSquarePlus size={14} strokeWidth={1.75} />
          Nueva conversación
        </button>
      </div>
      <div className="flex-1 overflow-y-auto px-2 pb-3">
        {conversations.length === 0 ? (
          <p className="px-2.5 py-2 text-xs text-fg-faint">Tus conversaciones aparecerán aquí.</p>
        ) : (
          conversations.map((c) => (
            <div
              key={c.id}
              className={cn(
                "group relative mb-0.5 flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 transition-colors duration-120",
                c.id === activeId ? "bg-surface-hover" : "hover:bg-surface-hover/60",
              )}
              onClick={() => select(c.id)}
            >
              <div className="min-w-0 flex-1">
                <div className={cn("truncate text-sm", c.id === activeId ? "text-fg" : "text-fg-muted")}>{c.title}</div>
                <div className="truncate text-2xs text-fg-faint">
                  {c.modelName ?? "—"} · {formatRelative(c.updatedAt / 1000)}
                </div>
              </div>
              {streaming[c.id] ? (
                <Spinner size={12} className="shrink-0 text-fg-faint" />
              ) : (
                <button
                  title="Eliminar conversación"
                  onClick={(e) => {
                    e.stopPropagation();
                    remove(c.id);
                  }}
                  className="flex size-6 shrink-0 items-center justify-center rounded text-fg-faint opacity-0 transition-opacity group-hover:opacity-100 hover:text-danger"
                >
                  <Trash2 size={13} />
                </button>
              )}
            </div>
          ))
        )}
      </div>
    </aside>
  );
}

function Message({ m }: { m: UiMessage }) {
  if (m.role === "user") {
    return (
      <div className="flex justify-end">
        <div className="flex max-w-[80%] flex-col items-end gap-1.5">
          {!!(m.images?.length || m.files?.length) && (
            <div className="flex flex-wrap justify-end gap-1.5">
              {m.images?.map((b64, i) => (
                <img
                  key={i}
                  src={`data:image/jpeg;base64,${b64}`}
                  alt={`Imagen adjunta ${i + 1}`}
                  className="max-h-48 max-w-64 rounded-lg border border-line object-contain"
                />
              ))}
              {m.files?.map((f) => (
                <span
                  key={f.name}
                  title={`${f.name} · ${formatBytes(f.size)}`}
                  className="flex items-center gap-1.5 rounded-md border border-line bg-subtle px-2 py-1 text-2xs text-fg-muted"
                >
                  <FileText size={12} /> {f.name}
                </span>
              ))}
            </div>
          )}
          {m.content && (
            <div className="selectable rounded-2xl rounded-br-md bg-surface-hover px-4 py-2.5 text-sm whitespace-pre-wrap text-fg">
              {m.content}
            </div>
          )}
        </div>
      </div>
    );
  }
  const waiting = m.status === "streaming" && !m.content && !m.toolCalls?.length;
  return (
    <div className="text-sm leading-relaxed text-fg">
      {waiting ? (
        <div className="flex items-center gap-2 text-xs text-fg-faint">
          <Spinner size={12} /> {m.loading ? "Cargando el modelo…" : "Pensando…"}
        </div>
      ) : (
        m.content && <MessageContent content={m.content} />
      )}
      {m.toolCalls && m.toolCalls.length > 0 && <ToolCalls calls={m.toolCalls} />}
      {m.status === "streaming" && m.content && (
        <span className="ml-0.5 inline-block h-4 w-1.5 animate-pulse rounded-sm bg-fg-muted align-text-bottom" />
      )}
      {m.status === "error" && (
        <div className="mt-2 flex items-start gap-2 rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
          <TriangleAlert size={13} className="mt-px shrink-0" />
          <span className="selectable">{m.error}</span>
        </div>
      )}
      {m.sources && m.sources.length > 0 && <Sources sources={m.sources} />}
      {m.status === "stopped" && <div className="mt-2 text-2xs text-fg-faint">Respuesta detenida</div>}
      {m.status === "done" && m.stats && (
        <div className="mt-2 font-mono text-2xs text-fg-faint">
          {m.stats.tokens} tokens
          {m.stats.tokensPerSecond ? ` · ${m.stats.tokensPerSecond.toFixed(1)} tok/s` : ""}
        </div>
      )}
    </div>
  );
}

/** Qué supondría ejecutar cada herramienta de verdad. */
const LEVEL: Record<string, { label: string; hint: string; cls: string } | undefined> = {
  read: {
    label: "Solo lee",
    hint: "Solo consulta información: se podría hacer sin preguntarte.",
    cls: "border-success/25 bg-success/10 text-success",
  },
  write: {
    label: "Pediría permiso",
    hint: "Cambia algo en tu PC o tus notas: antes de hacerlo te pediría permiso.",
    cls: "border-warning/25 bg-warning/10 text-warning",
  },
  danger: {
    label: "Peligrosa",
    hint: "Borra, ejecuta comandos o descarga: siempre necesitaría tu confirmación.",
    cls: "border-danger/25 bg-danger/10 text-danger",
  },
};

/** Herramientas que pidió el modelo. Son simuladas: DockUI no ejecuta nada. */
function ToolCalls({ calls }: { calls: NonNullable<UiMessage["toolCalls"]> }) {
  return (
    <div className="mt-2 space-y-1.5">
      {calls.map((c, i) => (
        <div key={i} className="rounded-lg border border-line bg-subtle px-3 py-2">
          <div className="flex items-center gap-2 text-xs">
            <Wrench size={12} className="shrink-0 text-accent" />
            <span className="font-mono font-medium text-fg">{c.name}</span>
            {c.level && LEVEL[c.level] && (
              <span
                title={LEVEL[c.level]!.hint}
                className={cn("rounded-full border px-1.5 py-px text-2xs font-medium", LEVEL[c.level]!.cls)}
              >
                {LEVEL[c.level]!.label}
              </span>
            )}
            <span className="ml-auto text-2xs text-fg-faint">simulada · no se ha ejecutado</span>
          </div>
          {Object.keys(c.arguments).length > 0 && (
            <dl className="selectable mt-1.5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 font-mono text-2xs">
              {Object.entries(c.arguments).map(([k, v]) => (
                <div key={k} className="contents">
                  <dt className="text-fg-faint">{k}</dt>
                  <dd className="break-words whitespace-pre-wrap text-fg-muted">
                    {typeof v === "string" ? v : JSON.stringify(v)}
                  </dd>
                </div>
              ))}
            </dl>
          )}
        </div>
      ))}
      <p className="text-2xs text-fg-faint">
        Modo de prueba: ninguna herramienta se ha ejecutado de verdad. Si el modelo dice que lo ha hecho, no es así.
      </p>
    </div>
  );
}

/** Notas de NodeX que se le pasaron al modelo; un clic las abre. */
function Sources({ sources }: { sources: NonNullable<UiMessage["sources"]> }) {
  const navigate = useNavigate();
  return (
    <div className="mt-3 flex flex-wrap items-center gap-1.5 text-2xs text-fg-faint">
      <span>Consultado en NodeX:</span>
      {sources.map((s) => (
        <button
          key={s.path}
          type="button"
          title={s.path}
          onClick={() => void navigate(`/nodex/note?path=${encodeURIComponent(s.path)}`)}
          className="inline-flex max-w-[240px] items-center gap-1 rounded-md border border-line bg-subtle px-1.5 py-0.5 text-fg-muted hover:border-line-strong hover:text-fg"
        >
          <NotebookText size={11} className="shrink-0" />
          <span className="truncate">{s.title}</span>
        </button>
      ))}
    </div>
  );
}

export function ChatPage() {
  const conversations = useChat((s) => s.conversations);
  const activeId = useChat((s) => s.activeId);
  const preferredModelId = useChat((s) => s.preferredModelId);
  const streaming = useChat((s) => (activeId ? !!s.streaming[activeId] : false));
  const toolsEnabled = useChat((s) => s.toolsEnabled);
  const { send, stop, setModel, setToolsEnabled } = useChat.getState();
  const models = useAiModels();

  const conversation = conversations.find((c) => c.id === activeId) ?? null;
  const available = models.data?.models ?? [];

  // Modelo: el de la conversación, si no el último usado, si no el primero detectado.
  const selected: AiModel | null = useMemo(() => {
    const byId = (id: string | null | undefined) => available.find((m) => m.id === id);
    return byId(conversation?.modelId) ?? byId(preferredModelId) ?? available[0] ?? null;
  }, [available, conversation?.modelId, preferredModelId]);
  const modelMissing = !!conversation?.modelId && !available.some((m) => m.id === conversation.modelId);

  // Desplazamiento automático mientras llega la respuesta (si el usuario está abajo).
  const scroller = useRef<HTMLDivElement>(null);
  const lastContent = conversation?.messages.at(-1)?.content;
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 160) el.scrollTop = el.scrollHeight;
  }, [lastContent, conversation?.messages.length]);
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight;
  }, [activeId]);

  const picker = (
    <div className="flex min-w-0 items-center gap-1">
      <ModelPicker
        data={models.data}
        loading={models.isPending}
        refreshing={models.isFetching}
        onRefresh={() => void models.refetch()}
        selected={selected}
        onSelect={setModel}
        disabled={streaming}
      />
      <GpuFit model={selected} />
    </div>
  );

  const composer = (
    <Composer
      autoFocus
      streaming={streaming}
      canSend={!!selected}
      onSend={(text, att) => selected && void send(text, selected, att)}
      allowImages={!!selected?.vision}
      onStop={() => activeId && stop(activeId)}
      picker={picker}
      extra={
        <button
          type="button"
          onClick={() => setToolsEnabled(!toolsEnabled)}
          aria-pressed={toolsEnabled}
          title={
            toolsEnabled
              ? "Modo herramientas activado: el modelo puede pedir herramientas (simuladas, no se ejecutan)"
              : "Activar modo herramientas (para probar si el modelo sabe usarlas)"
          }
          className={cn(
            "flex h-7 items-center gap-1.5 rounded-md px-2 text-xs transition-colors duration-120",
            toolsEnabled ? "bg-accent/15 text-accent" : "text-fg-faint hover:bg-surface-hover hover:text-fg-muted",
          )}
        >
          <Wrench size={13} />
          Herramientas
        </button>
      }
      placeholder={selected ? `Escribe a ${selected.name}…` : "Pregunta lo que quieras…"}
    />
  );

  return (
    <div className="flex h-full">
      <ConversationList />

      <div className="flex min-w-0 flex-1 flex-col">
        {!conversation || conversation.messages.length === 0 ? (
          <div className="flex flex-1 flex-col items-center justify-center px-6 pb-16">
            <div className="w-full max-w-2xl animate-enter">
              <div className="mb-8 flex flex-col items-center text-center">
                <span className="mb-4 text-fg">
                  <LogoMark size={40} />
                </span>
                <h1 className="text-2xl font-semibold tracking-tight">¿En qué puedo ayudarte?</h1>
                <p className="mt-1.5 text-sm text-fg-muted">
                  {models.isPending
                    ? "Buscando modelos en Docker…"
                    : available.length
                      ? `${available.length} ${available.length === 1 ? "modelo disponible" : "modelos disponibles"} en tu Docker. Todo se ejecuta en local.`
                      : "No hay modelos de IA en tu Docker todavía."}
                </p>
              </div>
              {composer}
              {models.error && <p className="mt-3 text-center text-xs text-danger">{models.error.message}</p>}
              {/* Sin modelos: qué herramienta y qué modelo te convienen, con el paso siguiente. */}
              {!models.isPending && available.length === 0 && (
                <div className="mt-6 text-left">
                  <LocalAiCard />
                </div>
              )}
            </div>
          </div>
        ) : (
          <>
            <div ref={scroller} className="flex-1 overflow-y-auto">
              <div className="mx-auto flex max-w-3xl flex-col gap-6 px-6 py-6">
                {conversation.messages.map((m) => (
                  <Message key={m.id} m={m} />
                ))}
              </div>
            </div>
            <div className="mx-auto w-full max-w-3xl px-6 pb-5">
              {modelMissing && (
                <p className="mb-2 text-xs text-warning">
                  El modelo de esta conversación ({conversation.modelName}) ya no está disponible. Se usará el modelo elegido abajo.
                </p>
              )}
              {composer}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
