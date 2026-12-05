import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// 5173 is the default ABACUS_RP_ORIGIN, so passkeys and CORS work in dev without configuration.
export default defineConfig({
  plugins: [react()],
  server: { port: 5173, strictPort: true },
  build: { chunkSizeWarningLimit: 1500 },
});
