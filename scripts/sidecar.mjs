// Prepara nodex-mcp para meterlo en los instaladores de DockUI y NodeX.
//
// Tauri copia los «externalBin» junto al ejecutable de la app quitándoles el
// sufijo de plataforma, así que en la instalación queda `nodex-mcp.exe` al
// lado de `dockui.exe` / `nodex.exe`: justo donde lo busca «Conectar con Claude».
//
// Solo se usa al empaquetar (`npm run bundle` / `npm run nodex:bundle`), con
// `tauri.bundle.json`: el desarrollo y los tests no necesitan este archivo.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" });

const triple = /host: (\S+)/.exec(run("rustc", ["-vV"]))?.[1];
if (!triple) throw new Error("No se pudo saber la plataforma de Rust (rustc -vV)");

console.log("Compilando nodex-mcp (release)…");
execFileSync("cargo", ["build", "--release", "-p", "nodex-mcp"], { cwd: root, stdio: "inherit" });

const ext = process.platform === "win32" ? ".exe" : "";
const built = join(root, "src-tauri", "target", "release", `nodex-mcp${ext}`);
for (const app of ["src-tauri", join("nodex", "app", "src-tauri")]) {
  const dir = join(root, app, "binaries");
  mkdirSync(dir, { recursive: true });
  copyFileSync(built, join(dir, `nodex-mcp-${triple}${ext}`));
  console.log(`  → ${app}/binaries/nodex-mcp-${triple}${ext}`);
}
