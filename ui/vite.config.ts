import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// 5173 is the default ABACUS_RP_ORIGIN, so passkeys and CORS work in dev without configuration.
export default defineConfig({
  // relative asset URLs: the page's <base href> (rewritten at start from ABACUS_UI_BASE_PATH) decides where they load from
  base: "./",
  plugins: [react()],
  server: { port: 5173, strictPort: true },
  build: { chunkSizeWarningLimit: 1500 },
});
