import { useNavigate } from "react-router";
import { Zap } from "lucide-react";
import { cn } from "@/lib/cn";
import { formatBytes } from "@/lib/format";
import type { AiModel } from "@/types";
import { useGpu, vramShare } from "./useGpu";

/**
 * Junto al selector de modelo del Chat: cuánto del modelo está en la gráfica
 * (y por tanto lo rápido que irá), o un aviso si Ollama no la usa.
 */
export function GpuFit({ model }: { model: AiModel | null | undefined }) {
  const navigate = useNavigate();
  const { data, gpu } = useGpu(3000, !!model && model.source === "ollama");
  if (!model || model.source !== "ollama" || !data || !gpu) return null;

  const loaded = data.models.find((m) => m.name === model.name);
  const ollamaWithoutGpu = data.dockerReady && data.suggested.length > 0 && data.containers.length === 0;

  if (ollamaWithoutGpu) {
    return (
      <button
        type="button"
        onClick={() => navigate("/")}
        title={`Tu Ollama no usa la gráfica (${gpu.name}). En el Dashboard puedes activarla con un clic.`}
        className="flex h-7 items-center gap-1.5 rounded-md bg-warning/10 px-2 text-xs text-warning transition-colors hover:bg-warning/20"
      >
        <Zap size={13} /> Sin gráfica · actívala
      </button>
    );
  }
  if (!loaded) return null;

  const share = vramShare(loaded);
  const pct = Math.round(share * 100);
  const full = pct >= 99;
  return (
    <span
      title={
        full
          ? `El modelo está entero en la gráfica (${formatBytes(loaded.sizeVram)} de VRAM): máxima velocidad.`
          : `${formatBytes(loaded.sizeVram)} en la gráfica y ${formatBytes(loaded.size - loaded.sizeVram)} en la RAM: no cabe entero en los ${Math.round(gpu.memoryTotalMb / 1024)} GB de tu gráfica y va más lento. Una versión más pequeña (Q4, Q3) iría más rápida.`
      }
      className={cn(
        "flex h-7 items-center gap-1.5 rounded-md px-2 text-xs tabular",
        full ? "text-success" : share >= 0.5 ? "text-warning" : "text-danger",
      )}
    >
      <Zap size={13} /> {pct}% en la gráfica
    </span>
  );
}
