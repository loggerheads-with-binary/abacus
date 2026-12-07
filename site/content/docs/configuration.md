---
title: Configuration
description: Every environment variable the abacus server reads, with defaults.
---

The abacus server is configured entirely through environment variables, read once at startup. There is no config file.

| Variable | Default | Meaning |
|---|---|---|
| `ABACUS_DATABASE_URL` | `abacus.db` | A local file path, or a remote URL (`libsql://`, `http://` or `https://`) for Turso or sqld. See [deployment](/docs/deployment/#database). |
| `ABACUS_DATABASE_TOKEN` | none | Auth token for a remote libSQL database. Ignored for local files. |
| `ABACUS_BIND` | `0.0.0.0:8080` | Address and port the HTTP server listens on. |
| `ABACUS_RP_ORIGIN` | `http://localhost:5173` | The exact browser origin of the dashboard (scheme, host and port, no path). Used for [passkeys](/docs/authentication/#passkeys) and as the only origin CORS allows. |
| `ABACUS_RP_ID` | host of `ABACUS_RP_ORIGIN` | The WebAuthn relying-party id. It must be the origin's host or a registrable suffix of it. |
| `ABACUS_CORS_HEADERS` | `Authorization,Content-Type,X-API-Key,X-Client-Name` | Request headers browsers may send, comma-separated. |
| `ABACUS_TRUSTED_PROXY_HOPS` | `0` | Reverse proxies you run in front of the API. Sets how the client address is read from `X-Forwarded-For` (access log, API-key IP restrictions). Too few entries in the header falls back to the connection address. **System > Maintenance > Proxy hops** works out the value. |
| `ABACUS_CORS_ORIGINS` | empty | Extra browser origins, comma-separated, that may call the API. **Add the origin of the documentation site** you use (scheme, host and port, no path): the [API reference](/docs/api-overview/) runs in the visitor's browser and calls your API directly, so without it the "Connect" box and the playground fail with a network error. `ABACUS_RP_ORIGIN` is always allowed. |
| `ABACUS_UI_BASE_PATH` | empty | Read by the dashboard container (and `run.sh`), not the API. Serves the dashboard under a path prefix such as `/frontend`. Applied at start, no rebuild. See [deployment](/docs/deployment/). |
| `ABACUS_PUBLIC_API_URL` | unset | The API's public URL. When set, the served `openapi.yaml` names it as its server, so generated clients and "try it" consoles call the right host. |
| `ABACUS_SESSION_HOURS` | `12` | Lifetime of a login [session](/docs/authentication/#sessions), as a whole number of hours. |
| `ABACUS_ENABLE_REDIS` | `false` | Turns on the Redis write-through cache for flag definitions and per-environment configs. Off = nothing is cached. |
| `ABACUS_REDIS_URL` | unset | Redis to use when the cache is on. Unset = the bundled Redis (`redis://127.0.0.1:6379` natively, the compose `redis` service in Docker). A URL with the cache off is ignored, with a warning. |
| `ABACUS_BUNDLED_REDIS_URL` | `redis://127.0.0.1:6379` | Address of the bundled Redis. Set by the compose file; you normally don't change it. |
| `ABACUS_CACHE_TTL_SECS` | `300` | Expiry of cached entries, a safety net in case a cache write is lost. |
| `RUST_LOG` | `info` | Log filter, in the `tracing` env-filter syntax. Logs are one JSON object per line. |

The server stops if `ABACUS_RP_ORIGIN` is not a URL, if the origin and `ABACUS_RP_ID` are inconsistent, if `ABACUS_SESSION_HOURS` is not a number or if the database cannot be opened.

## CORS

Browsers calling the API from the dashboard need cross-origin access. The server allows the origin in `ABACUS_RP_ORIGIN` plus any listed in `ABACUS_CORS_ORIGINS`. The documentation site is a different origin from the dashboard, so its origin goes in `ABACUS_CORS_ORIGINS`, for example `https://docs.example.com`. The published docs at `https://loggerheads-with-binary.github.io` need the same. The server allows only these origins, with the methods `GET`, `POST`, `PUT`, `PATCH`, `DELETE` and the headers in `ABACUS_CORS_HEADERS` (default `Authorization`, `Content-Type`, `X-API-Key` and `X-Client-Name`). Server-to-server callers (your services using [API keys](/docs/api-keys/)) are not affected by CORS.

## Passkey settings

[Passkeys](/docs/authentication/#passkeys) are bound to the relying-party id, so changing `ABACUS_RP_ID` or serving the dashboard from a different domain makes every registered passkey unusable. Settle it before users register passkeys. WebAuthn also requires a secure context: HTTPS, except on `localhost`.

## Shutdown

The server shuts down gracefully on Ctrl-C (`SIGINT`), finishing in-flight requests.

For the schema and database side, see [deployment](/docs/deployment/).
