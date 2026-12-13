/** Carpeta de una ruta relativa del vault ("" = raíz). */
export function parent(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}
