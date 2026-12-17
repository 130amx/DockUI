import { invoke } from "@tauri-apps/api/core";
import type {
  ChatsStatus,
  Backlink,
  ClaudeStatus,
  DocklyChat,
  GraphData,
  NodexHome,
  NodexSettings,
  AutoSyncReport,
  NoteContext,
  NodexStatus,
  NoteContent,
  SearchHit,
  SyncReport,
  Template,
  TreeEntry,
  VaultInfo,
} from "./types";

/** Error devuelto por el backend (`AppError` de nodex-core: `{ kind, message }`). */
export class NodexError extends Error {
  readonly kind: string;
  constructor(kind: string, message: string) {
    super(message);
    this.kind = kind;
    this.name = "NodexError";
  }
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (raw) {
    if (raw && typeof raw === "object" && "kind" in raw && "message" in raw) {
      const e = raw as { kind: string; message: string };
      throw new NodexError(e.kind, e.message);
    }
    throw new NodexError("unknown", typeof raw === "string" ? raw : String(raw));
  }
}

/** Comandos de nodex-core. Los registran igual la app NodeX y DockUI. */
export const nodexApi = {
  status: () => call<NodexStatus>("nodex_status"),
  openVault: (path: string) => call<VaultInfo>("nodex_open_vault", { path }),
  tree: () => call<TreeEntry[]>("nodex_tree"),
  home: () => call<NodexHome>("nodex_home"),
  read: (path: string) => call<NoteContent>("nodex_read_note", { path }),
  createNote: (dir: string, name?: string) => call<string>("nodex_create_note", { dir, name: name ?? null }),
  createFolder: (dir: string, name: string) => call<string>("nodex_create_folder", { dir, name }),
  rename: (path: string, name: string) => call<string>("nodex_rename", { path, name }),
  move: (path: string, target: string) => call<string>("nodex_move", { path, target }),
  remove: (path: string) => call<void>("nodex_delete", { path }),
  favorites: () => call<string[]>("nodex_favorites"),
  setFavorite: (path: string, on: boolean) => call<string[]>("nodex_set_favorite", { path, on }),
  reveal: (path: string) => call<void>("nodex_reveal", { path }),
  graph: () => call<GraphData>("nodex_graph"),
  saveNote: (path: string, content: string, expectedModified?: number) =>
    call<NoteContent>("nodex_save_note", { path, content, expectedModified }),
  backlinks: (path: string) => call<Backlink[]>("nodex_backlinks", { path }),
  resolveLink: (from: string, link: string) => call<string | null>("nodex_resolve_link", { from, link }),
  openUrl: (url: string) => call<void>("nodex_open_url", { url }),
  settings: () => call<NodexSettings>("nodex_settings"),
  setSettings: (settings: NodexSettings) => call<NodexSettings>("nodex_set_settings", { settings }),
  templates: () => call<Template[]>("nodex_templates"),
  createFromTemplate: (dir: string, name: string | null, template: string | null) =>
    call<string>("nodex_create_from_template", { dir, name, template }),
  dailyNote: () => call<string>("nodex_daily_note"),
  related: (text: string, excludeChat: string | null, limit?: number) =>
    call<NoteContext[]>("nodex_related", { text, excludeChat, limit: limit ?? null }),
  search: (query: string, limit?: number) => call<SearchHit[]>("nodex_search", { query, limit }),
  claudeStatus: () => call<ClaudeStatus>("nodex_claude_status"),
  claudeInstall: () => call<ClaudeStatus>("nodex_claude_install"),
  claudeUninstall: () => call<ClaudeStatus>("nodex_claude_uninstall"),
  chatsStatus: () => call<ChatsStatus>("nodex_chats_status"),
  syncClaudeCode: () => call<SyncReport>("nodex_sync_claude_code"),
  autoSync: () => call<AutoSyncReport>("nodex_auto_sync"),
  importClaudeAi: (file: string) => call<SyncReport>("nodex_import_claude_ai", { file }),
  saveDocklyChats: (chats: DocklyChat[]) => call<SyncReport>("nodex_save_dockly_chats", { chats }),
};

/** Claves de TanStack Query. Todo cuelga de `["nodex"]` para refrescar de golpe. */
export const nk = {
  all: ["nodex"] as const,
  status: ["nodex", "status"] as const,
  tree: ["nodex", "tree"] as const,
  home: ["nodex", "home"] as const,
  favorites: ["nodex", "favorites"] as const,
  note: (path: string) => ["nodex", "note", path] as const,
  graph: ["nodex", "graph"] as const,
  backlinks: (path: string) => ["nodex", "backlinks", path] as const,
  search: (q: string) => ["nodex", "search", q] as const,
  chats: ["nodex", "chats"] as const,
  claude: ["nodex", "claude"] as const,
  settings: ["nodex", "settings"] as const,
  templates: ["nodex", "templates"] as const,
};

/** Evento del vigilante de archivos (rutas cambiadas; vacío = todo). */
export const CHANGED_EVENT = "nodex://changed";
