import { nodexApi } from "./api";
import type { AutoSyncReport } from "./types";

/** Cada cuánto se miran Claude Code y la carpeta Descargas. */
const EVERY_MS = 60_000;
/** Evento de ventana con el informe cuando algo cambió. */
export const AUTO_SYNCED_EVENT = "nodex:auto-synced";

let timer: number | undefined;
let running = false;

/**
 * Mientras la app está abierta, cada minuto: trae las conversaciones nuevas
 * de Claude Code e importa las exportaciones de claude.ai que aparezcan en
 * Descargas. `canRun` decide si toca (en Dockly, solo con NodeX instalado y
 * activado). Se puede llamar varias veces: solo hay un bucle.
 */
export function startAutoSync(canRun: () => boolean = () => true) {
  if (timer !== undefined) return;
  const tick = async () => {
    if (running || !canRun()) return;
    running = true;
    try {
      const r = await nodexApi.autoSync();
      if (changed(r)) window.dispatchEvent(new CustomEvent<AutoSyncReport>(AUTO_SYNCED_EVENT, { detail: r }));
    } catch (e) {
      // Sin carpeta de notas elegida, por ejemplo: se reintenta luego.
      console.debug("NodeX: sincronización automática pendiente", e);
    } finally {
      running = false;
    }
  };
  window.setTimeout(() => void tick(), 3_000);
  timer = window.setInterval(() => void tick(), EVERY_MS);
}

function changed(r: AutoSyncReport): boolean {
  const cc = r.claudeCode;
  return !!(cc && (cc.created || cc.updated)) || r.exports.length > 0;
}
