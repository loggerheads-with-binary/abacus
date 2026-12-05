// Runtime config, fetched from /config.json before the app renders, so one build runs anywhere.
// scripts/build.sh and the ui container write that file from .env.
export interface AppConfig {
  apiUrl: string;
  docsUrl: string;
}

export let config: AppConfig = { apiUrl: "http://localhost:8080", docsUrl: "http://localhost:4321" };

export async function loadConfig(): Promise<void> {
  try {
    const r = await fetch("/config.json", { cache: "no-store" });
    if (r.ok) config = { ...config, ...(await r.json()) };
  } catch {
    // keep defaults (e.g. a static host that answers unknown paths with index.html)
  }
}
