// Vite's build of the PWA: React, the offline service worker and its manifest, the dev server
// with the host's headers and /api proxy, and a build into the host's wwwroot.

import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { VitePWA } from "vite-plugin-pwa";

// The same headers the host sends (CrossOriginIsolation.cs), so the dev server behaves like
// production: cross-origin isolation is what will allow threads in the WASM engine.
const crossOriginIsolation = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

export default defineConfig({
  plugins: [
    react(),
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
});
