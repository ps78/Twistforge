// Vite's build of the PWA: React, the offline service worker and its manifest, the dev server
// with the host's headers and /api proxy, and a build into the host's wwwroot. The dev server can
// also serve over https on every interface (`pnpm dev:https`), so that a phone on the LAN gets a
// camera, and takes scans for the classifier's test set (`/__scans`, development only).

import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import basicSsl from "@vitejs/plugin-basic-ssl";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";
import { VitePWA } from "vite-plugin-pwa";

/** Where kept scans go: beside the classifier, in the repository. */
const SCAN_SET = join(import.meta.dirname, "src", "scan", "fixtures");
/** The largest file `/__scans` takes: a 640-pixel JPEG is far below it. */
const SCAN_FILE_LIMIT = 2 * 1024 * 1024;

/**
 * `POST /__scans/<name>.json|.jpg` writes the body into the test set, never over a file that is
 * there. Development only (`apply: "serve"`): the built app has no such endpoint.
 */
function scanSet(): Plugin {
  return {
    name: "twistforge-scan-set",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__scans/", (req, res) => {
        const name = decodeURIComponent((req.url ?? "").replace(/^\//, ""));
        if (req.method !== "POST" || !/^[a-z0-9-]+\.(json|jpg)$/.test(name)) {
          res.statusCode = 400;
          return res.end("POST a name like cube-3-20261117-120000.json or …-face0.jpg");
        }
        const file = join(SCAN_SET, name);
        if (existsSync(file)) {
          res.statusCode = 409;
          return res.end("already kept");
        }
        const chunks: Buffer[] = [];
        let size = 0;
        req.on("data", (chunk: Buffer) => {
          size += chunk.length;
          if (size <= SCAN_FILE_LIMIT) chunks.push(chunk);
        });
        req.on("end", () => {
          if (size > SCAN_FILE_LIMIT) {
            res.statusCode = 413;
            return res.end("too large");
          }
          mkdirSync(SCAN_SET, { recursive: true });
          writeFileSync(file, Buffer.concat(chunks), { flag: "wx" });
          res.statusCode = 201;
          res.end(name);
        });
      });
    },
  };
}

// The same headers the host sends (CrossOriginIsolation.cs), so the dev server behaves like
// production: cross-origin isolation is what will allow threads in the WASM engine.
const crossOriginIsolation = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

// `vite --mode https` (`pnpm dev:https`): the dev server over https on every interface.
export default defineConfig(({ mode }) => {
  /** Whether the dev server serves https on every interface, for a phone's camera. */
  const https = mode === "https";
  return {
    plugins: [
      react(),
      scanSet(),
      ...(https ? [basicSsl()] : []),
      VitePWA({
        registerType: "autoUpdate",
        includeAssets: ["icon.svg"],
        manifest: {
          name: "Twistforge",
          short_name: "Twistforge",
          description: "Forge any twisty puzzle, then scramble it, solve it, turn it.",
          theme_color: "#14161a",
          background_color: "#14161a",
          display: "standalone",
          start_url: "/",
          icons: [{ src: "icon.svg", sizes: "any", type: "image/svg+xml", purpose: "any" }],
        },
        workbox: {
          // The engine is part of the app shell: precache it so the page works offline.
          globPatterns: ["**/*.{js,css,html,svg,wasm,webmanifest}"],
          maximumFileSizeToCacheInBytes: 8 * 1024 * 1024,
          // The API is never answered from the cache, and never with the app shell.
          navigateFallbackDenylist: [/^\/api\//],
        },
      }),
    ],
    worker: { format: "es" },
    server: {
      port: 5173,
      // Over https, reachable from the LAN: a phone on plain http gets no camera.
      host: https ? true : undefined,
      headers: crossOriginIsolation,
      // The host (dotnet run, port 5180) owns /api and forwards solves to the solver service.
      proxy: { "/api": "http://localhost:5180" },
    },
    preview: { headers: crossOriginIsolation },
    build: {
      // The host serves the built PWA from its wwwroot: same origin, no CORS.
      outDir: "../../../server/Api.Host/wwwroot",
      emptyOutDir: true,
      target: "es2023",
      // Three.js alone is most of the app's ~830 kB (about 225 kB gzipped), and the Play page,
      // which needs it, is the first page. The app shell is precached, so this is paid once.
      chunkSizeWarningLimit: 1000,
    },
  };
});
