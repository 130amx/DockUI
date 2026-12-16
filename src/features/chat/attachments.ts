/** Adjuntos del Chat: imágenes (para modelos con visión) y archivos de texto. */

export interface FileAttachment {
  name: string;
  size: number;
  /** Contenido de texto que se le pasa al modelo. */
  text: string;
}

export interface Attachments {
  /** Imágenes en base64 (JPEG, sin el prefijo data:). */
  images: string[];
  files: FileAttachment[];
}

export const MAX_IMAGES = 4;
const MAX_SIDE = 1280;
const MAX_FILE_BYTES = 300 * 1024;

const TEXT_EXT = new Set([
  "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "yaml", "yml", "toml", "ini", "cfg", "conf", "env",
  "log", "xml", "html", "htm", "css", "scss", "js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "rs", "go", "java",
  "kt", "c", "h", "cpp", "hpp", "cs", "php", "rb", "swift", "lua", "sh", "bash", "ps1", "bat", "cmd", "sql",
  "dockerfile", "gitignore", "vue", "svelte", "r", "dart", "tex", "srt", "vtt",
]);

const ext = (name: string) => {
  const lower = name.toLowerCase();
  if (lower === "dockerfile" || lower.endsWith("/dockerfile")) return "dockerfile";
  const i = lower.lastIndexOf(".");
  return i >= 0 ? lower.slice(i + 1) : "";
};

export const isImage = (f: File) => /^image\/(png|jpe?g|webp|gif|bmp)$/.test(f.type);
export const isText = (f: File) => f.type.startsWith("text/") || TEXT_EXT.has(ext(f.name));

/** Reduce la imagen (lado mayor ≤ 1280 px) y la pasa a JPEG en base64. */
export async function imageToBase64(file: File): Promise<string> {
  const bitmap = await createImageBitmap(file);
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(bitmap.width * scale);
  canvas.height = Math.round(bitmap.height * scale);
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#fff"; // las transparencias, sobre blanco
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  return canvas.toDataURL("image/jpeg", 0.85).split(",")[1] ?? "";
}

/** Lee un archivo de texto. Lanza un Error con un mensaje para el usuario. */
export async function readTextFile(file: File): Promise<FileAttachment> {
  if (file.size > MAX_FILE_BYTES) {
    throw new Error(`${file.name} es demasiado grande (máx. 300 KB): los modelos locales no podrían leerlo entero.`);
  }
  const text = await file.text();
  if (text.includes("\u0000")) throw new Error(`${file.name} no es un archivo de texto.`);
  return { name: file.name, size: file.size, text };
}

/** Texto que ve el modelo: el mensaje y, debajo, cada archivo adjunto. */
export function withFiles(content: string, files: FileAttachment[] | undefined): string {
  if (!files?.length) return content;
  const blocks = files.map((f) => `Archivo adjunto «${f.name}»:\n\`\`\`${ext(f.name)}\n${f.text}\n\`\`\``);
  return [content, ...blocks].filter(Boolean).join("\n\n");
}
