# abacus-flags-client (TypeScript)

Client-side SDK for [abacus](https://github.com/loggerheads-with-binary/abacus), the feature flag and A/B testing service, for **client keys** (`abc_…`) only. It evaluates one flag at a time. It has no admin calls, and it refuses any other key kind because everything in a browser bundle is public. HTTP goes through [axios](https://axios-http.com/). Every call is async.

```sh
npm install abacus-flags-client
```

## Quick start

```ts
import { Client } from "abacus-flags-client";

const abacus = new Client({
  baseUrl: process.env.NEXT_PUBLIC_ABACUS_URL!,
  apiKey: process.env.NEXT_PUBLIC_ABACUS_KEY!, // abc_…
  environment: "prod",
});

const r = await abacus.evaluate<boolean>("new-checkout", { subjectId: user.id, country: "US" });
if (r.value) { /* … */ }
```

A client key can only read flags tagged with one of the key's tags (default `frontend`). Add your site's origin to `ABACUS_CORS_ORIGINS` on the server.

### Options

`evaluate(flag, options?)`. All options are optional and unset ones are not sent.

| Option | Meaning |
|---|---|
| `subjectId` | Hash input for stickiness and rotation. Most strategies need it. |
| `attempt` | 1-based attempt counter, required by rotation flags. |
| `country` | ISO 3166-1 alpha-2, e.g. `"US"`. |
| `region` | e.g. `"US-CA"`. |
| `plan` | The subject's plan name. |
| `eventId` | Correlation id, echoed back and logged by the server. |
| `kind` | `"boolean"` or `"multivariate"`. A mismatch is a 400. |
| `namespace` | Overrides the client's namespace for one call. `environment` is client-level only. |

The result has `flag`, `namespace`, `environment`, `variant`, `value`, `reason`, `version`, `rule` and `eventId`.

Client options: `baseUrl`, `apiKey` (required), `namespace`, `environment`, `clientName` (sent as `X-Client-Name`), `timeoutMs` (default 10000), `axiosConfig` (merged into every request) and `axios` (your own axios instance). `country`, `region` and `plan` are optional defaults for every evaluation; a per-call value wins.

## Recommended: wrap evaluation in a closure

Country, plan and subject usually come from the current user or request, not from the place where a flag is checked. Build a small function once per user that takes only the flag name and returns its value, and pass that around. Call sites then cannot forget the context, and every flag is evaluated for the same subject.

```ts
const flagsFor = (user: { id: string; country: string; plan: string }) =>
  async <T = boolean>(name: string, fallback: T): Promise<T> => {
    try {
      const r = await abacus.evaluate<T>(name, { subjectId: user.id, country: user.country, plan: user.plan });
      return r.value;
    } catch {
      return fallback; // decide what a failed lookup means for this flag
    }
  };

const flag = flagsFor(currentUser);
if (await flag("new-checkout", false)) { /* … */ }
```

## Errors

Every failure rejects with `AbacusError` (`.status`, `.message`). `status` is 0 when the server could not be reached. The SDK picks no fallback value, so choose your own (see the closure above).

## Logging

The SDK has no logging dependency and prints nothing by default. Pass any object with `debug(message, fields)` and `warn(message, fields)`. `console` fits as is:

```ts
new Client({ baseUrl, apiKey, logger: console });
```

For pino or winston, wrap it, since pino puts the fields first:

```ts
const logger = { debug: (m, f) => pino.debug(f, m), warn: (m, f) => pino.warn(f, m) };
```

| Level | What |
|---|---|
| `debug` | Every request (method, path, status, ms) and every evaluation (flag, namespace, environment, variant, reason, version). |
| `warn` | The server could not be reached, answered 5xx, or answered 401 or 403 (bad key or address rule). |

Errors are thrown, not also logged, so one failure is not reported twice. The API key and `subjectId` are never logged. A logger that throws is ignored.

## Ping

- `await abacus.ping()` checks that the server is reachable and healthy. It sends no key.
- `await abacus.authenticatedPing()` checks that your key is valid.

Both resolve with nothing and reject with `AbacusError`. A key that cannot be used (unknown, revoked, expired, deleted, or used from an address it does not allow) always gives status 401 and `"key does not exist"`. The server gives no more detail on purpose.

## Next.js, browsers and edge

The package ships ESM and CommonJS builds and works in client components, server components, route handlers and middleware. axios uses XHR in browsers, `http` in Node and `fetch` where neither exists (the edge runtime).

axios does not go through Next's `fetch` data cache, so `next: { revalidate }` has no effect here. Cache results with Next's own tools (`unstable_cache`, `use cache`) or your own memo. Be careful with long caches for phased, scheduled and window flags, whose answer changes with time.

## License

MIT
