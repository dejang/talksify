import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { resolve, sep } from "node:path";
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { createJiti } from "jiti";
import { defineConfig, type Plugin } from "vite";

const rootDir = fileURLToPath(new URL(".", import.meta.url));
const srcDir = resolve(rootDir, "src");
const catalogEntryPath = resolve(srcDir, "a2ui", "catalog.tsx");
const watchedCatalogDirs = [
  resolve(srcDir, "a2ui"),
  resolve(srcDir, "components", "ui"),
];
const catalogOutputPath = resolve(
  rootDir,
  "src-tauri",
  "src",
  "assistant",
  "a2ui_catalog.json",
);

const catalogLoader = createJiti(import.meta.url, {
  jsx: true,
  alias: { "@": srcDir },
  moduleCache: false,
});

export async function syncA2uiCatalog(outputPath = catalogOutputPath): Promise<void> {
  const mod = await catalogLoader.import<{
    talksifyCatalog: { toJson(): unknown };
  }>(catalogEntryPath);
  const nextJson = `${JSON.stringify(mod.talksifyCatalog.toJson(), null, 2)}\n`;
  if (!existsSync(outputPath) || readFileSync(outputPath, "utf8") !== nextJson) {
    writeFileSync(outputPath, nextJson, "utf8");
  }
}

function a2uiCatalogPlugin(): Plugin {
  let isBuild = false;

  return {
    name: "talksify-a2ui-catalog",
    configResolved(config) {
      isBuild = config.command === "build";
    },
    async buildStart() {
      if (isBuild) {
        await syncA2uiCatalog();
      }
    },
    async configureServer(server) {
      await syncA2uiCatalog();

      const handleCatalogChange = (filePath: string) => {
        const isWatched = watchedCatalogDirs.some((dir) =>
          filePath.startsWith(`${dir}${sep}`),
        );
        if (!isWatched || filePath.includes(".test.")) {
          return;
        }
        void syncA2uiCatalog().catch((error: unknown) => {
          server.config.logger.error(String(error));
        });
      };

      server.watcher.on("change", handleCatalogChange);
      server.watcher.on("add", handleCatalogChange);
      server.watcher.on("unlink", handleCatalogChange);
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), a2uiCatalogPlugin()],
  resolve: {
    alias: {
      "@": srcDir,
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: ["es2021", "chrome100", "safari13"],
    minify: !process.env.TAURI_DEBUG ? "esbuild" : false,
    sourcemap: !!process.env.TAURI_DEBUG,
    rollupOptions: {
      input: { main: "index.html", assistant: "assistant.html", settings: "settings.html" },
    },
  },
});
