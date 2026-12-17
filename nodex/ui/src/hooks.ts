import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useLocation, useNavigate } from "react-router";
import { toast } from "@/components/ui";
import { nodexApi, nk, CHANGED_EVENT } from "./api";
import type { AutoSyncReport, TreeEntry } from "./types";
import { AUTO_SYNCED_EVENT } from "./autosync";
import { nodexPath } from "./base";
import { under, useNodexUi } from "./store";

/**
 * Los datos se refrescan solos con el vigilante de archivos (`useNodexLive`);
 * al volver a la ventana también, por si algún aviso se perdiera.
 */
const live = { refetchOnWindowFocus: true, staleTime: 2_000 } as const;

/**
 * Escucha los cambios del vault (hechos desde NodeX, DockUI, Claude o
 * cualquier otro programa) y refresca lo que dependa de ellos. Montar una vez.
 */
export function useNodexLive() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = listen<string[]>(CHANGED_EVENT, ({ payload }) => {
      void qc.invalidateQueries({ queryKey: nk.tree });
      void qc.invalidateQueries({ queryKey: nk.home });
      void qc.invalidateQueries({ queryKey: nk.favorites });
      void qc.invalidateQueries({ queryKey: nk.graph });
      void qc.invalidateQueries({ queryKey: nk.chats });
      void qc.invalidateQueries({ queryKey: ["nodex", "backlinks"] });
      void qc.invalidateQueries({ queryKey: ["nodex", "search"] });
      void qc.invalidateQueries({ queryKey: nk.templates });
      if (payload.length === 0) {
        void qc.invalidateQueries({ queryKey: nk.status });
        void qc.invalidateQueries({ queryKey: ["nodex", "note"] });
      } else {
        // Notas afectadas, y también las de carpetas renombradas o movidas.
        void qc.invalidateQueries({
          predicate: (q) =>
            q.queryKey[0] === "nodex" &&
            q.queryKey[1] === "note" &&
            payload.some((p) => under(String(q.queryKey[2]), p)),
        });
      }
    });
    return () => void off.then((f) => f());
  }, [qc]);
}

export function useNodexStatus() {
  return useQuery({ queryKey: nk.status, queryFn: nodexApi.status, staleTime: Infinity });
}

export function useVaultTree(enabled = true) {
  return useQuery({ queryKey: nk.tree, queryFn: nodexApi.tree, enabled, ...live });
}

export function useNodexHome() {
  return useQuery({ queryKey: nk.home, queryFn: nodexApi.home, ...live });
}

export function useFavorites() {
  const q = useQuery({ queryKey: nk.favorites, queryFn: nodexApi.favorites, ...live });
  return new Set(q.data ?? []);
}

export function useNote(path: string | null) {
  return useQuery({
    queryKey: nk.note(path ?? ""),
    queryFn: () => nodexApi.read(path!),
    enabled: !!path,
    retry: false,
    ...live,
  });
}

export const noteHref = (path: string) => `${nodexPath("note")}?path=${encodeURIComponent(path)}`;

/** Ruta de la nota abierta (o null). */
export function useOpenNotePath(): string | null {
  const { pathname, search } = useLocation();
  if (pathname !== nodexPath("note")) return null;
  return new URLSearchParams(search).get("path");
}

/** Todas las carpetas del árbol (para «Mover a…»). */
export function flattenFolders(tree: TreeEntry[] | undefined): TreeEntry[] {
  const out: TreeEntry[] = [];
  const walk = (es: TreeEntry[]) =>
    es.forEach((e) => {
      if (e.kind === "folder") {
        out.push(e);
        walk(e.children);
      }
    });
  walk(tree ?? []);
  return out;
}

export function findEntry(tree: TreeEntry[] | undefined, path: string): TreeEntry | undefined {
  for (const e of tree ?? []) {
    if (e.path === path) return e;
    if (e.kind === "folder" && path.startsWith(`${e.path}/`)) return findEntry(e.children, path);
  }
  return undefined;
}

export function countNotes(e: TreeEntry): number {
  return e.kind === "note" ? 1 : e.children.reduce((n, c) => n + countNotes(c), 0);
}

/** Nombre libre «Nueva carpeta», «Nueva carpeta 1»… dentro de `dir`. */
export function freeFolderName(tree: TreeEntry[] | undefined, dir: string): string {
  const siblings = dir ? (findEntry(tree, dir)?.children ?? []) : (tree ?? []);
  const taken = new Set(siblings.map((s) => s.name.toLowerCase()));
  for (let i = 0; ; i++) {
    const name = i === 0 ? "Nueva carpeta" : `Nueva carpeta ${i}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}

/** Acciones sobre el vault con avisos, refresco y navegación coherente. */
export function useNodexActions() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const openPath = useOpenNotePath();
  const { relocate, setExpanded, setRenaming } = useNodexUi.getState();
  const refresh = () => qc.invalidateQueries({ queryKey: nk.all });
  const fail = (title: string) => (e: Error) => toast.error(title, e.message);

  const followTo = (from: string, to: string | null) => {
    relocate(from, to);
    if (openPath && under(openPath, from)) {
      navigate(to ? noteHref(to + openPath.slice(from.length)) : nodexPath(), { replace: true });
    }
  };

  const createNote = useMutation({
    mutationFn: ({ dir }: { dir: string }) => nodexApi.createNote(dir),
    onSuccess: (path, { dir }) => {
      if (dir) setExpanded(dir, true);
      setRenaming(path);
      navigate(noteHref(path));
      void refresh();
    },
    onError: fail("No se pudo crear la nota"),
  });

  const createFolder = useMutation({
    mutationFn: ({ dir, name }: { dir: string; name: string }) => nodexApi.createFolder(dir, name),
    onSuccess: (path, { dir }) => {
      if (dir) setExpanded(dir, true);
      setRenaming(path);
      void refresh();
    },
    onError: fail("No se pudo crear la carpeta"),
  });

  const rename = useMutation({
    mutationFn: ({ path, name }: { path: string; name: string }) => nodexApi.rename(path, name),
    onSuccess: (to, { path }) => {
      followTo(path, to);
      void refresh();
    },
    onError: fail("No se pudo renombrar"),
  });

  const move = useMutation({
    mutationFn: ({ path, target }: { path: string; target: string }) => nodexApi.move(path, target),
    onSuccess: (to, { path, target }) => {
      if (to === path) return;
      followTo(path, to);
      if (target) setExpanded(target, true);
      toast.success("Movido", target ? `a ${target}` : "a la raíz del vault");
      void refresh();
    },
    onError: fail("No se pudo mover"),
  });

  const remove = useMutation({
    mutationFn: (path: string) => nodexApi.remove(path),
    onSuccess: (_, path) => {
      followTo(path, null);
      toast.success("Enviado a la Papelera", "Puedes recuperarlo desde la Papelera de reciclaje.");
      void refresh();
    },
  });

  const favorite = useMutation({
    mutationFn: ({ path, on }: { path: string; on: boolean }) => nodexApi.setFavorite(path, on),
    onSuccess: (favs) => {
      qc.setQueryData(nk.favorites, favs);
      void qc.invalidateQueries({ queryKey: nk.home });
    },
    onError: fail("No se pudo actualizar el favorito"),
  });

  const reveal = (path: string) => nodexApi.reveal(path).catch(fail("No se pudo abrir el Explorador"));

  return { createNote, createFolder, rename, move, remove, favorite, reveal, refresh };
}

/** Abre (o crea) un vault. `pick` muestra el selector de carpetas de Windows. */
export function useOpenVault() {
  const qc = useQueryClient();
  const open = useMutation({
    mutationFn: nodexApi.openVault,
    onSuccess: (v) => {
      useNodexUi.setState({ expanded: [], renaming: null });
      qc.removeQueries({ queryKey: ["nodex", "note"] });
      void qc.invalidateQueries({ queryKey: nk.all });
      toast.success(v.created ? "Vault creado" : "Vault abierto", v.path);
    },
    onError: (e: Error) => toast.error("No se pudo abrir la carpeta", e.message),
  });
  const pick = async () => {
    const { open: dialog } = await import("@tauri-apps/plugin-dialog");
    const dir = await dialog({ directory: true, multiple: false, title: "Elige la carpeta de tus notas" });
    if (typeof dir === "string") open.mutate(dir);
  };
  return { open, pick };
}

/**
 * Refleja en la vista lo que trae la sincronización automática
 * (`startAutoSync`): refresca los datos y avisa de las exportaciones de
 * claude.ai importadas desde Descargas.
 */
export function useAutoSyncUpdates() {
  const qc = useQueryClient();
  useEffect(() => {
    const on = (e: Event) => {
      const r = (e as CustomEvent<AutoSyncReport>).detail;
      void qc.invalidateQueries({ queryKey: nk.all });
      for (const x of r.exports) {
        toast.success("Chats de Claude importados", `${x.report.created} nuevos y ${x.report.updated} actualizados desde «${x.file}».`);
      }
    };
    window.addEventListener(AUTO_SYNCED_EVENT, on);
    return () => window.removeEventListener(AUTO_SYNCED_EVENT, on);
  }, [qc]);
}
