/**
 * Claves centralizadas de TanStack Query.
 * Todo lo que cuelga de `docker` se invalida cuando llega un evento del Engine
 * o cuando se recupera la conexión.
 */
export const qk = {
  engineStatus: ["engine", "status"] as const,
  dockerDesktop: ["engine", "docker-desktop"] as const,
  settings: ["settings"] as const,
  docker: ["docker"] as const,
  dashboard: ["docker", "dashboard"] as const,
  gpu: ["docker", "gpu"] as const,
  // Fuera de "docker": no se recalcula con cada evento del Engine (lanza PowerShell).
  localAi: ["local-ai"] as const,
  aiModels: ["docker", "ai-models"] as const,
  containers: ["docker", "containers"] as const,
  container: (id: string) => ["docker", "containers", id] as const,
  imageTags: ["docker", "image-tags"] as const,
  images: ["docker", "images"] as const,
  image: (id: string) => ["docker", "images", id] as const,
  volumes: ["docker", "volumes"] as const,
  volumeSizes: ["docker", "volume-sizes"] as const,
  networks: ["docker", "networks"] as const,
  hubSearch: (term: string) => ["hub", "search", term] as const,
  hfSearch: (q: string) => ["hf", "search", q] as const,
  hfRepo: (id: string) => ["hf", "repo", id] as const,
  hfTargets: ["docker", "hf-targets"] as const,
  hfDownloads: (container: string) => ["docker", "hf-downloads", container] as const,
};
