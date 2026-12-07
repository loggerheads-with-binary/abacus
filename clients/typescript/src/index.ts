/**
 * Client-side SDK for abacus. It evaluates flags with a client key (`abc_…`) and does nothing else.
 * Every call is async. HTTP goes through axios, which picks XHR in browsers, http in Node, and fetch where
 * neither exists (Next.js edge runtime, Cloudflare Workers).
 */
import axios from "axios";
import type { AxiosInstance, AxiosRequestConfig } from "axios";

export type Reason =
  | "disabled" | "override" | "rule" | "rule_percentage" | "static" | "percentage" | "phased"
  | "rotation" | "rotation_exhausted" | "scheduled" | "window" | "window_off" | "before_first_phase";

export interface EvaluateOptions {
  /** Hash input for stickiness and rotation. Most strategies need it. */
  subjectId?: string;
  /** 1-based attempt counter, required by rotation flags. */
  attempt?: number;
  /** ISO 3166-1 alpha-2, e.g. `US`. */
  country?: string;
  region?: string;
  plan?: string;
  eventId?: string;
  /** The kind you expect; a mismatch is a 400. */
  kind?: "boolean" | "multivariate";
  /** Overrides the client's namespace for this call. */
  namespace?: string;
}

export interface Evaluation<T = unknown> {
  flag: string;
  namespace: string;
  environment: string;
  variant: string;
  value: T;
  reason: Reason;
  version: number;
  /** 0-based index of the targeting rule that matched. */
  rule: number | null;
  eventId: string | null;
}

/**
 * Where the SDK sends its logs: `(message, fields)`. `console` fits as is. The SDK logs nothing without one.
 * Levels: `debug` for every request and evaluation; `warn` when the server is unreachable or answers 5xx, 401 or 403.
 * Keys and subject ids are never logged.
 */
export interface Logger {
  debug(message: string, fields?: Record<string, unknown>): void;
  warn(message: string, fields?: Record<string, unknown>): void;
}

export interface ClientOptions {
  /** Base URL of the abacus API, e.g. `https://abacus.example.com`. */
  baseUrl: string;
  /** A client key (`abc_…`). Server keys are refused because anything shipped to a browser is public. */
  apiKey: string;
  /** Optional: the key's defaults apply when unset. */
  namespace?: string;
  environment?: string;
  /** Defaults for every evaluation; a per-call value wins. */
  country?: string;
  region?: string;
  plan?: string;
  /** Sent as `X-Client-Name`, shown in the access log. */
  clientName?: string;
  /** Milliseconds before a request is aborted. Default 10000. */
  timeoutMs?: number;
  /** Receives the SDK's logs, e.g. `console`. Default: none. */
  logger?: Logger;
  /** Extra axios config merged into every call (proxy, adapter, `withCredentials`, …). */
  axiosConfig?: AxiosRequestConfig;
  /** Your own axios instance, for shared interceptors or tests. `baseUrl` and `timeoutMs` are applied to each call. */
  axios?: AxiosInstance;
}

export class AbacusError extends Error {
  /** HTTP status, or 0 if the API could not be reached. */
  readonly status: number;
  constructor(status: number, message: string) {
    super(`abacus ${status}: ${message}`);
    this.name = "AbacusError";
    this.status = status;
  }
}

export class Client {
  private readonly o: ClientOptions;
  private readonly http: AxiosInstance;

  constructor(options: ClientOptions) {
    if (!options.apiKey.startsWith("abc_")) {
      throw new Error("abacus-flags-client only accepts client keys (abc_…); never ship a server key to a browser");
    }
    this.o = options;
    this.http = options.axios ?? axios.create();
  }

  async evaluate<T = unknown>(flag: string, opts: EvaluateOptions = {}): Promise<Evaluation<T>> {
    const body = {
      flag,
      namespace: opts.namespace ?? this.o.namespace,
      environment: this.o.environment,
      subject_id: opts.subjectId,
      attempt: opts.attempt,
      country: opts.country ?? this.o.country,
      region: opts.region ?? this.o.region,
      plan: opts.plan ?? this.o.plan,
      event_id: opts.eventId,
      kind: opts.kind,
    };
    const r = (await this.send("POST", "/v1/evaluate", body, true)) as Record<string, any>;
    const e: Evaluation<T> = {
      flag: r.flag, namespace: r.namespace, environment: r.environment, variant: r.variant,
      value: r.value, reason: r.reason, version: r.version, rule: r.rule ?? null, eventId: r.event_id ?? null,
    };
    this.log("debug", "abacus evaluated", {
      flag: e.flag, namespace: e.namespace, environment: e.environment, variant: e.variant, reason: e.reason, version: e.version,
    });
    return e;
  }

  /** Checks that the server is reachable and healthy (`GET /healthz`, no key sent). Rejects with `AbacusError` otherwise. */
  async ping(): Promise<void> {
    await this.send("GET", "/healthz", undefined, false);
  }

  /**
   * Checks that the key is valid (`GET /v1/ping`). Rejects with `AbacusError`: status 401, "key does not exist" for
   * any key that cannot be used (unknown, revoked, expired, deleted, or not allowed from this address; the server
   * gives no more detail), or status 0 if the server could not be reached.
   */
  async authenticatedPing(): Promise<void> {
    await this.send("GET", "/v1/ping", undefined, true);
  }

  private async send(method: "GET" | "POST", path: string, body: unknown, auth: boolean): Promise<unknown> {
    const headers: Record<string, string> = {};
    if (auth) headers.Authorization = `Bearer ${this.o.apiKey}`;
    if (this.o.clientName) headers["X-Client-Name"] = this.o.clientName;
    const started = Date.now();
    let res;
    try {
      res = await this.http.request({
        ...this.o.axiosConfig,
        baseURL: this.o.baseUrl.replace(/\/+$/, ""),
        url: path,
        method,
        headers,
        data: body, // undefined fields are dropped by JSON.stringify
        timeout: this.o.timeoutMs ?? 10_000,
        validateStatus: () => true, // errors are mapped below, so a 404 body is read the same way as a 200
      });
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      this.log("warn", "abacus request failed", { method, path, ms: Date.now() - started, error: message });
      throw new AbacusError(0, message);
    }
    // 401/403 mean the key or its address rule is wrong and 5xx the server is unwell: callers that fall back to a
    // default would otherwise hide it. Other 4xx (unknown flag, bad input) are the caller's to handle.
    const loud = res.status === 401 || res.status === 403 || res.status >= 500;
    this.log(loud ? "warn" : "debug", "abacus request", { method, path, status: res.status, ms: Date.now() - started });
    if (res.status < 200 || res.status >= 300) {
      const d = res.data;
      // framework errors (400/415/422) are plain text
      throw new AbacusError(res.status, typeof d === "object" && d && "error" in d ? String(d.error) : String(d));
    }
    return res.data;
  }

  /** A broken logger must never break flag evaluation. */
  private log(level: "debug" | "warn", message: string, fields: Record<string, unknown>): void {
    try { this.o.logger?.[level](message, fields); } catch { /* ignore */ }
  }
}
