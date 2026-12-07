import test, { before, after } from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import { createRequire } from "node:module";
import { Client, AbacusError } from "../dist/esm/index.js";

const seen = [];
let server, base;

before(async () => {
  server = http.createServer((req, res) => {
    let raw = "";
    req.on("data", (c) => (raw += c));
    req.on("end", () => {
      const body = raw ? JSON.parse(raw) : null;
      const auth = req.headers.authorization;
      seen.push({ path: req.url, method: req.method, auth, client: req.headers["x-client-name"], body });
      const send = (code, out, type = "application/json") => {
        res.writeHead(code, { "content-type": type });
        res.end(typeof out === "string" ? out : JSON.stringify(out));
      };
      if (req.url === "/healthz") return send(200, "ok", "text/plain");
      if (req.url === "/v1/ping") {
        return auth === "Bearer abc_ok" ? send(200, { status: "ok" }) : send(401, { error: "key does not exist" });
      }
      if (auth !== "Bearer abc_ok") return send(401, { error: "missing or invalid API key" });
      if (body.flag === "missing") return send(404, { error: "flag not found" });
      if (body.flag === "plain") return send(422, "Failed to parse the request body", "text/plain");
      send(200, { flag: body.flag, namespace: "default", environment: body.environment, variant: "B", value: "green", reason: "percentage", version: 3, rule: null, event_id: null });
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  base = `http://127.0.0.1:${server.address().port}/`;
});
after(() => server.close());

const mk = (extra = {}) => new Client({ baseUrl: base, apiKey: "abc_ok", environment: "prod", clientName: "web", ...extra });

test("evaluate sends only set fields and maps the reply", async () => {
  const r = await mk().evaluate("banner", { subjectId: "u1", plan: "pro" });
  assert.deepEqual(seen.at(-1), {
    path: "/v1/evaluate", method: "POST", auth: "Bearer abc_ok", client: "web",
    body: { flag: "banner", environment: "prod", subject_id: "u1", plan: "pro" },
  });
  assert.equal(r.value, "green");
  assert.equal(r.eventId, null);
});

test("errors carry status and message", async () => {
  await assert.rejects(mk().evaluate("missing"), (e) => e instanceof AbacusError && e.status === 404 && /flag not found/.test(e.message));
  await assert.rejects(mk().evaluate("plain"), (e) => e.status === 422 && /Failed to parse/.test(e.message));
  await assert.rejects(new Client({ baseUrl: base, apiKey: "abc_bad" }).evaluate("a"), (e) => e.status === 401);
});

test("ping sends no key, authenticatedPing checks it", async () => {
  await mk().ping();
  assert.equal(seen.at(-1).auth, undefined);
  await mk().authenticatedPing();
  assert.deepEqual([seen.at(-1).path, seen.at(-1).auth], ["/v1/ping", "Bearer abc_ok"]);
  await assert.rejects(new Client({ baseUrl: base, apiKey: "abc_gone" }).authenticatedPing(), (e) => e.status === 401 && /key does not exist/.test(e.message));
  await assert.rejects(new Client({ baseUrl: "http://127.0.0.1:1", apiKey: "abc_ok" }).ping(), (e) => e.status === 0);
});

test("server keys are refused, CJS build loads", () => {
  for (const k of ["abk_1", "abg_1", "abu_1", "aba_1"]) assert.throws(() => new Client({ baseUrl: base, apiKey: k }));
  assert.equal(typeof createRequire(import.meta.url)("../dist/cjs/index.js").Client, "function");
});

test("logging: levels, fields, no secrets, broken logger is harmless", async () => {
  const lines = [];
  const logger = { debug: (m, f) => lines.push(["debug", m, f]), warn: (m, f) => lines.push(["warn", m, f]) };
  const c = mk({ logger });
  await c.evaluate("banner", { subjectId: "user-secret-42" });
  await c.evaluate("missing").catch(() => {}); // 404: debug only
  await new Client({ baseUrl: base, apiKey: "abc_gone", logger }).authenticatedPing().catch(() => {}); // 401: warn
  await new Client({ baseUrl: "http://127.0.0.1:1", apiKey: "abc_ok", logger }).ping().catch(() => {}); // unreachable: warn
  const find = (lvl, msg, pred) => lines.some(([l, m, f]) => l === lvl && m === msg && pred(f));
  assert.ok(find("debug", "abacus evaluated", (f) => f.flag === "banner" && f.variant === "B" && f.reason === "percentage"));
  assert.ok(find("debug", "abacus request", (f) => f.status === 404));
  assert.ok(find("warn", "abacus request", (f) => f.status === 401 && f.path === "/v1/ping"));
  assert.ok(find("warn", "abacus request failed", (f) => f.path === "/healthz"));
  const text = JSON.stringify(lines);
  for (const secret of ["abc_ok", "abc_gone", "user-secret-42"]) assert.ok(!text.includes(secret), secret);
  const bad = { debug() { throw new Error("boom"); }, warn() { throw new Error("boom"); } };
  assert.equal((await mk({ logger: bad }).evaluate("banner")).value, "green");
});
test("client defaults for country/region/plan; per-call wins", async () => {
  await mk({ country: "US", plan: "free" }).evaluate("banner", { plan: "pro", namespace: "ns" });
  assert.deepEqual(seen.at(-1).body, { flag: "banner", namespace: "ns", environment: "prod", country: "US", plan: "pro" });
});
