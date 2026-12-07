'use client';
import { useEffect, useState } from 'react';
// Same keys fumadocs-openapi uses (default storageKeyPrefix), so what is typed here fills every endpoint's playground.
const SERVER_KEY = 'fumadocs-openapi-server-url'; // localStorage, the `{server}` variable from scripts/prepare-spec.mjs
const AUTH_KEY = 'fumadocs-openapi-auth-bearerAuth'; // sessionStorage, the bearer token without "Bearer "
type Result = { label: string; text: string; ok: boolean };
const read = (store: Storage, key: string) => {
  try {
    return store.getItem(key);
  } catch {
    return null;
  }
};
export function ApiConnection() {
  const [server, setServer] = useState('');
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Result | null>(null);
  useEffect(() => {
    try {
      setServer(JSON.parse(read(localStorage, SERVER_KEY) ?? '{}')?.variables?.server ?? '');
      setToken(JSON.parse(read(sessionStorage, AUTH_KEY) ?? '""') ?? '');
    } catch {}
  }, []);
  const saveServer = (v: string) => {
    setServer(v);
    localStorage.setItem(SERVER_KEY, JSON.stringify({ url: '{server}', variables: { server: v } }));
  };
  const saveToken = (v: string) => {
    setToken(v);
    sessionStorage.setItem(AUTH_KEY, JSON.stringify(v));
  };
  async function call(label: string, path: string, authed: boolean) {
    const base = server.trim().replace(/\/+$/, '');
    if (!/^https?:\/\//.test(base)) return setResult({ label, ok: false, text: 'Enter the abacus server URL first (http:// or https://).' });
    if (authed && !token.trim()) return setResult({ label, ok: false, text: 'Enter an authorization token first.' });
    setBusy(true);
    try {
      const res = await fetch(base + path, authed ? { headers: { Authorization: `Bearer ${token.trim()}` } } : undefined);
      setResult({ label, ok: res.ok, text: `${res.status} ${(await res.text()).slice(0, 300)}` });
    } catch (e) {
      setResult({ label, ok: false, text: `${e instanceof Error ? e.message : e}. Network error: is the URL right, and is this site's origin in ABACUS_CORS_ORIGINS?` });
    } finally {
      setBusy(false);
    }
  }
  const input = 'w-full rounded-md border bg-fd-background px-2 py-1.5 font-mono text-sm';
  const btn = 'rounded-md border bg-fd-secondary px-3 py-1.5 text-sm font-medium hover:bg-fd-accent disabled:opacity-50';
  return (
    <div className="not-prose my-6 grid gap-3 rounded-xl border bg-fd-card p-4 sm:grid-cols-[1fr_auto]">
      <div className="grid gap-3">
        <label className="grid gap-1 text-sm font-medium">
          abacus server URL
          <input className={input} value={server} onChange={(e) => saveServer(e.target.value)} placeholder="https://api.example.com" autoComplete="off" spellCheck={false} />
        </label>
        <label className="grid gap-1 text-sm font-medium">
          Authorization (token, sent as Bearer)
          <input className={input} type="password" value={token} onChange={(e) => saveToken(e.target.value)} placeholder="abs_… or abk_…" autoComplete="off" />
        </label>
        {result && (
          <p role="status" className={`break-all font-mono text-xs ${result.ok ? 'text-green-600' : 'text-red-500'}`}>
            {result.label}: {result.text}
          </p>
        )}
      </div>
      <div className="flex gap-2 sm:flex-col sm:justify-end">
        <button type="button" className={btn} disabled={busy} onClick={() => call('Ping', '/healthz', false)}>
          Ping
        </button>
        <button type="button" className={btn} disabled={busy} onClick={() => call('Authenticated ping', '/v1/ping', true)}>
          Authenticated ping
        </button>
      </div>
    </div>
  );
}
