import { readdirSync, statSync } from "node:fs";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const productionEntry = "/Kakoi/assets/site.js";
const developmentEntry = "/src/site.ts";
const playgroundEntry = "/Kakoi/assets/playground.js";
const playgroundDevelopmentEntry = "/src/playground.ts";
const playgroundWorker = "/Kakoi/assets/playground-worker.js";
const playgroundDevelopmentWorker = "/Kakoi/src/playground-worker.ts";
const siteRoot = fileURLToPath(new URL("./site/", import.meta.url));
const reloadableExtensions = new Set([".css", ".html", ".js", ".json", ".ts", ".wasm"]);

function siteSnapshot(directory = siteRoot, files = new Map<string, string>()) {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      siteSnapshot(path, files);
    } else if (reloadableExtensions.has(extname(entry.name))) {
      const { mtimeMs, size } = statSync(path);
      files.set(path, `${mtimeMs}:${size}`);
    }
  }
  return files;
}

function snapshotsDiffer(
  previous: ReadonlyMap<string, string>,
  current: ReadonlyMap<string, string>,
) {
  if (previous.size !== current.size) return true;
  for (const [path, fingerprint] of current) {
    if (previous.get(path) !== fingerprint) return true;
  }
  return false;
}

function developmentHtml(html: string) {
  const assetsWithoutProjectPrefix = html.replace(
    /<(?:img|link)\b[^>]*>/g,
    (tag) => tag.replace(/(href|src)="\/Kakoi\//g, '$1="/'),
  );
  return assetsWithoutProjectPrefix
    .replace(productionEntry, developmentEntry)
    .replace(playgroundEntry, playgroundDevelopmentEntry)
    .replace(playgroundWorker, playgroundDevelopmentWorker);
}

export default defineConfig({
  root: "site",
  base: "/Kakoi/",
  server: {
    host: "127.0.0.1",
    open: "/Kakoi/",
    strictPort: true,
    // Avoid exhausting the host's inotify allocation. The plugin below polls
    // only the small set of editable site sources instead.
    watch: null,
  },
  plugins: [
    {
      name: "kakoi-development-typescript",
      apply: "serve",
      transformIndexHtml: {
        order: "pre",
        handler(html) {
          // Vite adds `base` to asset URLs, while checked-in production HTML
          // already includes it. Strip it only from Vite-processed asset tags.
          return developmentHtml(html);
        },
      },
    },
    {
      name: "kakoi-polling-live-reload",
      apply: "serve",
      configureServer(server) {
        let previous = siteSnapshot();
        const timer = setInterval(() => {
          const current = siteSnapshot();
          if (snapshotsDiffer(previous, current)) {
            server.config.logger.info("[kakoi] site source changed; reloading browser");
            server.environments.client.moduleGraph.invalidateAll();
            server.hot.send({ type: "full-reload", path: "*" });
          }
          previous = current;
        }, 250);
        timer.unref();
        server.httpServer?.once("close", () => clearInterval(timer));
      },
    },
  ],
});
