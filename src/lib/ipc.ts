import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  AiDiscovery,
  DesktopInstallProgress,
  DockerDesktopInfo,
  LocalAiReport,
  CliEvent,
  LogEvent,
  ShellEvent,
  CreateNetworkSpec,
  CreateVolumeSpec,
  NetworkItem,
  VolumeItem,
  HubImage,
  ImageDetails,
  ImageItem,
  PruneResult,
  HfModel,
  HfRepo,
  OllamaDownloads,
  OllamaTarget,
  PullEvent,
  ContainerAction,
  ContainerDetails,
  ContainerItem,
  CreateContainerSpec,
  CreateProgress,
  ChatChunk,
  ChatMessage,
  DashboardSummary,
  GpuStatus,
  EngineStatus,
  ResourceSample,
  Settings,
} from "@/types";

/** Error tipado devuelto por el backend (`AppError` en Rust). */
export class IpcError extends Error {
  readonly kind: string;
  constructor(kind: string, message: string) {
    super(message);
    this.kind = kind;
    this.name = "IpcError";
  }
}

function toIpcError(raw: unknown): IpcError {
  if (raw && typeof raw === "object" && "kind" in raw && "message" in raw) {
    const e = raw as { kind: string; message: string };
    return new IpcError(e.kind, e.message);
  }
  return new IpcError("unknown", typeof raw === "string" ? raw : String(raw));
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (raw) {
    throw toIpcError(raw);
  }
}

export type Unsubscribe = () => void;

/** Fachada tipada de los comandos del backend. Única puerta de entrada a Docker. */
export const api = {
  system: {
    engineStatus: () => call<EngineStatus>("get_engine_status"),
    retryConnection: () => call<EngineStatus>("retry_connection"),
    launchDockerDesktop: () => call<void>("launch_docker_desktop"),
    /** Herramientas de IA local del equipo y cuál conviene según el hardware. */
    localAi: () => call<LocalAiReport>("get_local_ai_report"),
    /** Versión de Docker Desktop instalada y la última publicada. */
    dockerDesktopInfo: () => call<DockerDesktopInfo>("get_docker_desktop_info"),
    /** Descarga e instala (o actualiza) Docker Desktop. `true`: hay que reiniciar Windows. */
    installDockerDesktop(onProgress: (p: DesktopInstallProgress) => void) {
      const progress = new Channel<DesktopInstallProgress>();
      progress.onmessage = onProgress;
      return call<boolean>("install_docker_desktop", { progress });
    },
    dashboardSummary: () => call<DashboardSummary>("get_dashboard_summary"),
    gpuStatus: () => call<GpuStatus>("get_gpu_status"),
    /** Vuelve a crear el contenedor con la gráfica (mismos datos). Devuelve el id nuevo. */
    enableGpu: (id: string) => call<string>("enable_container_gpu", { id }),
  },
  containers: {
    list: () => call<ContainerItem[]>("list_containers"),
    action: (id: string, action: ContainerAction) => call<void>("container_action", { id, action }),
    remove: (id: string, opts: { force: boolean; removeVolumes: boolean }) =>
      call<void>("remove_container", { id, ...opts }),
    inspect: (id: string) => call<ContainerDetails>("inspect_container", { id }),
    localImageTags: () => call<string[]>("list_local_image_tags"),
    /** Crea un contenedor; `onProgress` recibe la descarga de la imagen y las etapas. */
    create(spec: CreateContainerSpec, onProgress: (p: CreateProgress) => void) {
      const progress = new Channel<CreateProgress>();
      progress.onmessage = onProgress;
      return call<string>("create_container", { spec, progress });
    },
  },
  images: {
    list: () => call<ImageItem[]>("list_images"),
    inspect: (id: string) => call<ImageDetails>("inspect_image", { id }),
    remove: (id: string) => call<void>("remove_image", { id }),
    prune: () => call<PruneResult>("prune_images"),
    searchHub: (term: string) => call<HubImage[]>("search_hub", { term }),
    /** Descarga en segundo plano. Devuelve la referencia normalizada y una función para cancelar. */
    async pull(reference: string, onEvent: (e: PullEvent) => void) {
      const events = new Channel<PullEvent>();
      events.onmessage = onEvent;
      const [id, normalized] = await call<[number, string]>("pull_image", { reference, events });
      return { reference: normalized, cancel: () => call<void>("cancel_task", { id }) };
    },
  },
  volumes: {
    list: () => call<VolumeItem[]>("list_volumes"),
    sizes: () => call<Record<string, number>>("volume_sizes"),
    create: (spec: CreateVolumeSpec) => call<string>("create_volume", { spec }),
    remove: (name: string) => call<void>("remove_volume", { name }),
    prune: () => call<PruneResult>("prune_volumes"),
  },
  networks: {
    list: () => call<NetworkItem[]>("list_networks"),
    create: (spec: CreateNetworkSpec) => call<string>("create_network", { spec }),
    remove: (id: string) => call<void>("remove_network", { id }),
    connect: (network: string, container: string) => call<void>("connect_network", { network, container }),
    disconnect: (network: string, container: string) => call<void>("disconnect_network", { network, container }),
  },
  terminal: {
    /** Sigue los logs de un contenedor. Devuelve la función para dejar de seguirlos. */
    async logs(id: string, tail: number, onEvent: (e: LogEvent) => void) {
      const events = new Channel<LogEvent>();
      events.onmessage = onEvent;
      const task = await call<number>("logs_follow", { id, tail, events });
      return () => call<void>("cancel_task", { id: task });
    },
    async shell(container: string, cols: number, rows: number, onEvent: (e: ShellEvent) => void) {
      const events = new Channel<ShellEvent>();
      events.onmessage = onEvent;
      const id = await call<number>("shell_open", { container, cols, rows, events });
      return {
        write: (data: string) => call<void>("shell_write", { id, data }),
        resize: (c: number, r: number) => call<void>("shell_resize", { id, cols: c, rows: r }),
        close: () => call<void>("shell_close", { id }),
      };
    },
    /** Valida el comando; `true` si borra o detiene algo. */
    check: (line: string) => call<boolean>("cli_check", { line }),
    async run(line: string, onEvent: (e: CliEvent) => void) {
      const events = new Channel<CliEvent>();
      events.onmessage = onEvent;
      const task = await call<number>("cli_run", { line, events });
      return () => call<void>("cancel_task", { id: task });
    },
  },
  huggingFace: {
    search: (query: string) => call<HfModel[]>("hf_search", { query }),
    repo: (id: string) => call<HfRepo>("hf_repo", { id }),
    targets: () => call<OllamaTarget[]>("hf_targets"),
    /** Lo que está descargando un contenedor Ollama ahora mismo (lo inicie Dockly o no). */
    downloads: (container: string) => call<OllamaDownloads>("hf_downloads", { container }),
    /** Descarga un modelo a Ollama. Devuelve una función para cancelar. */
    async pull(container: string, reference: string, onEvent: (e: PullEvent) => void) {
      const events = new Channel<PullEvent>();
      events.onmessage = onEvent;
      const id = await call<number>("hf_pull", { container, reference, events });
      return () => call<void>("hf_cancel_pull", { id });
    },
    deleteModel: (modelId: string) => call<void>("delete_ai_model", { modelId }),
  },
  settings: {
    get: () => call<Settings>("get_settings"),
    set: (settings: Settings) => call<Settings>("set_settings", { settings }),
  },
  ai: {
    discover: () => call<AiDiscovery>("discover_ai_models"),
    /** Empieza una respuesta en streaming. Devuelve la función para detenerla. */
    async chat(
      modelId: string,
      messages: ChatMessage[],
      onChunk: (c: ChatChunk) => void,
      /** Modo herramientas: el modelo puede pedir herramientas (simuladas, no se ejecutan). */
      tools = false,
    ): Promise<Unsubscribe> {
      const channel = new Channel<ChatChunk>();
      channel.onmessage = onChunk;
      const id = await call<number>("chat_start", { modelId, messages, tools, channel });
      return () => void call("chat_cancel", { id }).catch(() => {});
    },
  },
  streams: {
    /** Suscribe a las métricas agregadas de CPU/RAM. Devuelve la función para cancelar. */
    async resourceStats(onSample: (s: ResourceSample) => void): Promise<Unsubscribe> {
      const channel = new Channel<ResourceSample>();
      channel.onmessage = onSample;
      const id = await call<number>("subscribe_resource_stats", { channel });
      return () => {
        channel.onmessage = () => {};
        void call("unsubscribe_resource_stats", { id }).catch(() => {});
      };
    },
  },
};
