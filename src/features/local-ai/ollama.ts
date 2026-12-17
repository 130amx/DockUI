import { api } from "@/lib/ipc";

/**
 * Crea el contenedor Ollama oficial (puerto 11434 y un volumen para los
 * modelos), con la gráfica NVIDIA si se puede. `onProgress` recibe un texto.
 */
export function createOllamaContainer(gpu: boolean, onProgress: (text: string) => void) {
  return api.containers.create(
    {
      image: "ollama/ollama",
      name: "ollama",
      ports: [{ hostPort: 11434, containerPort: 11434, protocol: "tcp" }],
      env: [],
      volumes: [{ source: "ollama", target: "/root/.ollama", readOnly: false }],
      restartPolicy: "unless-stopped",
      command: null,
      start: true,
      gpu,
    },
    (p) =>
      onProgress(
        p.stage === "pulling"
          ? `Descargando Ollama${p.percent != null ? ` · ${Math.round(p.percent)}%` : "…"}`
          : p.stage === "creating"
            ? "Creando contenedor…"
            : "Iniciando…",
      ),
  );
}
