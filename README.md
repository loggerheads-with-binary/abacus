# abacus

Feature flags and A/B testing service. Rust (axum) + libSQL.

## Run

```bash
# schema is applied externally; the app never runs DDL
sqlite3 abacus.db < init.sql
for f in migrations/*.sql; do sqlite3 abacus.db < $f; done     # in filename order
ABACUS_DATABASE_URL=abacus.db cargo run
```

| Env var | Default | |
|---|---|---|
| `ABACUS_DATABASE_URL` | `abacus.db` | local file path, or `libsql://` / `https://` for Turso / sqld |
| `ABACUS_DATABASE_TOKEN` | – | auth token for remote libSQL |
| `ABACUS_BIND` | `0.0.0.0:8080` | |
| `ABACUS_CORS_HEADERS` | `Authorization,Content-Type,X-API-Key,X-Client-Name` | request headers browsers may send (CORS) |
| `ABACUS_CORS_ORIGINS` | empty | extra browser origins that may call the API, comma-separated: the docs site whose API reference runs in the browser (origin only, no path). `ABACUS_RP_ORIGIN` is always allowed |
| `ABACUS_UI_BASE_PATH` | empty | path prefix to serve the dashboard under, e.g. `/frontend` (dashboard container and `run.sh`, read at start, no rebuild). See *One host, two prefixes* |
| `ABACUS_RP_ORIGIN` | `http://localhost:5173` | exact origin of the web UI. Passkeys are bound to it; CORS always allows it |
| `ABACUS_RP_ID` | host of the origin | WebAuthn relying-party id (a domain suffix of the origin's host) |
| `ABACUS_SESSION_HOURS` | `12` | login session lifetime |
| `ABACUS_ENABLE_REDIS` | `false` | turns the Redis flag cache on (see below) |
| `ABACUS_REDIS_URL` | unset | Redis to use when the cache is on; unset = the bundled Redis |
| `ABACUS_CACHE_TTL_SECS` | `300` | expiry of cached entries |
| `ABACUS_EMAIL_ENABLED` | `false` | sends email (see Email) |
| `RUST_LOG` | `info` | logs are JSON; every evaluation logs `event_id` (never `subject_id`) |

`init.sql` is the initial schema. Every later change goes in `migrations/` as a numbered file
(`0001_users_rbac.sql`, …) applied by your migration tool, not by this binary.

> **First login:** `0001` seeds a super admin `admin` / `admin`. It must change the password before it can do anything else.
> If you deploy before changing it, anyone can log in as super admin. There is no login rate limiting yet.

> Building on an external volume (e.g. `/Volumes/...`) can fail in `libsql-ffi` (`cp: could not copy extended attributes`).
> Set `CARGO_TARGET_DIR` to a folder on the internal disk.

## Self-hosting with Docker Compose
Needs Docker with the Compose plugin. The images are published at `ghcr.io/loggerheads-with-binary/abacus-{api,migrate,ui,docs}`, so nothing is built on your machine. The documentation is published on GitHub Pages ([loggerheads-with-binary.github.io/abacus](https://loggerheads-with-binary.github.io/abacus/), one folder per version) with every release, so you do not need to host it.
```bash
mkdir abacus && cd abacus
curl -fsSLO https://raw.githubusercontent.com/loggerheads-with-binary/abacus/main/docker-compose.yml
curl -fsSL  https://raw.githubusercontent.com/loggerheads-with-binary/abacus/main/.env.example -o .env
docker compose up -d
```
This starts the dashboard (`:5173`) and API (`:8080`), both bound to `127.0.0.1` so nothing is reachable from the internet yet. The database lives in the `abacus-data` Docker volume. Back that volume up.

**Do this before you make it public.** A fresh install has the super admin `admin` / `admin`, and anyone who can reach the login page can use it. Change the password first, over SSH, while the site is still private:
1. Leave `.env` at its defaults (`localhost`) and run `docker compose up -d`.
2. From your own computer, open a tunnel: `ssh -L 5173:127.0.0.1:5173 -L 8080:127.0.0.1:8080 you@your-server`
3. Browse to `http://localhost:5173`, sign in as `admin` / `admin`, and set a new password when asked. Create your real users here too.
4. Only now edit `.env` (the `[CHANGE]` values: `ABACUS_RP_ORIGIN`, `ABACUS_RP_ID`, `ABACUS_CORS_ORIGINS`, `ABACUS_PUBLIC_API_URL`), run `docker compose up -d` again, and set up the reverse proxy below.

Passkeys only work on `https://` origins (or `localhost`), and are tied to the exact dashboard origin, so register them after step 4. A passkey registered on `localhost` will not work on your public host name.

### Behind a reverse proxy (HTTPS)
abacus does not terminate TLS. Run it behind Caddy, Traefik or nginx, with one host name each for the dashboard and the API. With the example names below, `.env` is:
```
ABACUS_RP_ORIGIN=https://flags.example.com
ABACUS_RP_ID=flags.example.com
ABACUS_PUBLIC_API_URL=https://flags-api.example.com
ABACUS_TRUSTED_PROXY_HOPS=1      # one proxy in front. Unsure of the number? System > Maintenance > Proxy hops
```
Caddy (`Caddyfile`; certificates are automatic):
```
flags.example.com     { reverse_proxy 127.0.0.1:5173 }
flags-api.example.com { reverse_proxy 127.0.0.1:8080 }
```
nginx (one block per host; add the `listen 443 ssl` and certificate lines you normally use):
```
server {
  server_name flags-api.example.com;
  location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header Authorization $http_authorization;
  }
}
```
Traefik (file provider; the same pattern for the dashboard host):
```yaml
http:
  routers:
    abacus-api: { rule: "Host(`flags-api.example.com`)", service: abacus-api, tls: { certResolver: letsencrypt } }
  services:
    abacus-api: { loadBalancer: { servers: [{ url: "http://127.0.0.1:8080" }] } }
```
abacus has no rate limiting, so add one at the proxy for `POST /v1/auth/login`.

### One host, two prefixes (`/frontend`, `/backend`)
```
ABACUS_UI_BASE_PATH=/frontend
ABACUS_PUBLIC_API_URL=https://flags.example.com/backend
ABACUS_RP_ORIGIN=https://flags.example.com
ABACUS_RP_ID=flags.example.com
```
The dashboard serves itself under `/frontend` (miniserve `--route-prefix`), so the proxy forwards `/frontend/*` unchanged. The API has no prefix of its own: the proxy must strip `/backend`. Caddy:
```
flags.example.com {
	handle_path /backend/* { reverse_proxy 127.0.0.1:8080 }
	handle /frontend/*     { reverse_proxy 127.0.0.1:5173 }
}
```
Dashboard and API share an origin, so CORS does not apply to the dashboard. Restart the dashboard after changing the prefix.

### Documentation
The dashboard links to the docs at `ABACUS_PUBLIC_DOCS_URL`. `.env.example` sets it to the copy published on GitHub Pages, so most installs need nothing here: the dashboard links to the docs for the version in `ABACUS_VERSION` (`.../abacus/1.2.3/`, `.../abacus/1.2/` or `.../abacus/latest/`). That copy shows example host names in its API samples, and its try-it console cannot reach your API.

To host your own docs (samples and console pointing at your API), start the optional `docs` service and set the URL:
```
docker compose --profile docs up -d
ABACUS_PUBLIC_DOCS_URL=https://docs.example.com     # proxy docs.example.com to 127.0.0.1:4321
ABACUS_CORS_ORIGINS=https://docs.example.com        # lets the try-it console call the API
```
The published docs run their try-it console in your browser on `https://loggerheads-with-binary.github.io`. To use that console against your API, add that origin to `ABACUS_CORS_ORIGINS` too (`.env.example` lists it as a comment).

**Maintainers:** pushing a `v*` tag publishes the images and the docs (`pages` job in `.github/workflows/release.yml`), which commits the versioned folders to the `gh-pages` branch. After the first release, set Settings > Pages > Source to "Deploy from a branch", `gh-pages`, `/ (root)`. For a fork, change the URL in `.env.example` and `docker-compose.yml`.

### Releasing

- **Server** (images and docs): push a `v*` tag, e.g. `git tag v1.2.0 && git push origin v1.2.0`.
- **Clients** (`clients/`): each SDK has its own tag, `client-<lang>-v<version>`, handled by `.github/workflows/release-clients.yml`. Server tags never publish a client, and client tags never publish the server.

| Tag | Publishes |
|---|---|
| `client-python-v0.2.0` | `abacus-flags-client` on PyPI |
| `client-typescript-v0.2.0` | `abacus-flags-client` on npm |
| `client-rust-v0.2.0` | `abacus-flags-client` on crates.io |
| `client-go-v0.2.0` | Go module tag `clients/go/abacus-flags-client/v0.2.0` (the proxy picks it up) |

Both kinds of tag must point at a commit on `main`; otherwise the `guard` job fails and nothing is published.

The version comes from the tag; the version in the manifest is overwritten during the build, so bump it in the repo afterwards to match. A pre-release such as `client-typescript-v0.3.0-rc.1` goes to npm under `next`.

### Upgrading, restarts and migrations
```bash
docker compose pull && docker compose up -d      # or set ABACUS_VERSION=1.2.3 in .env first
```
**The database is migrated every time the stack is started.** `docker compose up` runs the one-shot `migrate` container first (it applies any `migrations/*.sql` not yet recorded in `schema_migrations`, each in one transaction, and skips the rest), and the API only starts once it has succeeded. After a host reboot Docker restarts the containers itself, which does not re-run `migrate`; the schema is already current then, because the previous `up` applied it. A bare `docker compose restart api` does not run it either. After pulling a new version always use `docker compose up -d`, not `restart`.

## Concepts

- **Namespace**: grouping of flags (`default` exists out of the box). **Environment**: dev/staging/prod, created by an admin.
- **Flag**: `boolean` (variants `true`/`false`) or `multivariate` (your own variants with JSON values).
  A boolean flag is just a 2-variant A/B test.
- **Env config**: per (flag, environment): `enabled` (kill switch), `off_variant`, `salt`, `strategy`, `overrides`. Versioned.
  This is the unit that gets **promoted** between environments.
- **Evaluate**: `namespace` (default `default`), `environment`, `flag`, plus optional `subject_id`, `attempt`, `event_id`.

## Tags
Flags carry up to 10 free-form tags (`a-z 0-9 - _ .`). Send `tags` when creating a flag, or replace the set with
`PUT /v1/namespaces/:ns/flags/:key/tags`; both need edit access to the namespace, and unknown names are created.
`release`, `kill-switch`, `backend` and `frontend` are seeded (migration `0010`). A tag can have a `#rrggbb` colour
(`PUT /v1/tags/:name`; empty = automatic). Only the tag's creator or an admin can recolour it (seeded tags: admins only); `GET /v1/tags` reports `can_edit`. The dashboard picks black or white text per tag by WCAG contrast.
Tags are returned as `tags` on flag list and detail responses. Deleting a tag is not supported yet.
## Strategies

Checked in order: `enabled=false` → `off_variant`; `overrides[subject_id]` → that variant; then the strategy.

| `type` | Needs | Behaviour |
|---|---|---|
| `static` | – | Always one variant. |
| `percentage` | `subject_id` (unless `stickiness: "random"`) | Fixed % buckets (weights sum to 100). `stickiness: "id"` (default): same id → same bucket, via `sha256(salt:id)`. `"random"`: new draw every call. |
| `phased` | `subject_id` (unless random) | Buckets that change over time: `steps: [{at, buckets}]`. `ramp: "step"` (default) jumps at each `at`; `"linear"` interpolates. Before the first step: `off_variant`. Members are never dropped when a rollout grows (see below). |
| `rotation` | `subject_id`, `attempt` (≥1) | Each subject gets a stable, weighted-random ordering of the variants; attempt N returns the Nth. Past the last: `after` = `random` (default) / `cycle` / `first` / `last`. |
| `scheduled` | – | `default` variant plus `changes: [{at, variant}]`: timed flips ("false at midnight, true tomorrow morning"). |
| `window` | – | `variant` between `from` and `to` (`"HH:MM"`, wall-clock in `timezone`, IANA name, default `UTC`), `default` otherwise. `from` after `to` wraps midnight. Optional `days` (`["Mon", …]`). "True 08:00–20:00 Asia/Kolkata, false otherwise": `{"type":"window","variant":"true","default":"false","from":"08:00","to":"20:00","timezone":"Asia/Kolkata"}`. |

**Why rollouts stay stable:** variants own cumulative ranges of `[0,100)` in list order. Raising the *first* variant's
weight (25 → 50) only adds new subjects to it. Put the variant that grows first; the one that shrinks last.
Changing `salt` reshuffles everyone.

## API

## Users, permissions, approvals

**Break-glass (lost super admin password).** Run it where the database lives; no password is typed on the command line:

```bash
docker compose run --rm api break-glass          # first super admin
docker compose run --rm api break-glass --username <name>
./abacus break-glass                             # natively, same database as ABACUS_DATABASE_URL
```

It prints a generated temporary password once, forces a change at next sign-in, ends that user's sessions and writes an audit entry (`user.break_glass`).

Auth: `Authorization: Bearer <token>`. A token is either a **session** (`abs_…`, from login, for the web UI)
or an **API key** (`abk_…`, for services). Both resolve to the same permission set.

**Users** carry: namespace list, environment list (`["*"]` = all), `write` (may change flags; otherwise read/evaluate only),
`approval_envs`, `add_users`, `delete_users`. Roles:

| Role | Permissions |
|---|---|
| `user` | exactly what is granted above |
| `admin` | everything: all namespaces/environments, write, add/delete users, create namespaces/environments, global audit |
| `super_admin` | seeded `admin` user. Same as admin; cannot be deleted or created through the API |

- **Add / delete users** needs `add_users` / `delete_users` (or admin). You can only grant, or delete, a user whose permissions
  are ≤ yours: scopes are subsets of yours, no `write`/`add_users`/`delete_users` you lack, and the role is not above yours.
  You also cannot delete yourself.
- **Environments are an ordered pipeline** (`dev → uat → prod`): new ones are appended, admins reorder them
  (`PUT /v1/environments/order`) and can give each a colour (`#rrggbb`) and an approval policy
  (`PUT /v1/environments/:name`). `GET /v1/environments/details` returns the pipeline with colours and policy.
- **Approvals:** an environment with `required_approvals: N` can't be edited directly by *anyone*, admins included.
  `POST …/promote` into it creates a pending request that needs **N different approvers**. The requester may approve
  their own request if they have permission (it counts as one); each person decides once. Every request and every
  decision (approve, reject, cancel) carries a **required plain-text reason**. A user's `approval_envs: ["prod"]` is a
  separate, per-user restriction (they can't edit `prod` directly or approve into it; it counts as at least 1 required).
  Approving needs write access to the target; the final approval fails with 409 if the target changed since the request.
  Anyone you create must inherit your `approval_envs`, so approval can't be shed by delegating.
- **Pipeline rules** (per environment, `PUT /v1/environments/:name`, admin): `direct_writes: false` makes the environment
  promotion-only (like an approval gate, but with no approvers). `promotes_to` lists where it may be promoted
  (`["*"]` = anywhere, the default): `dev: ["uat"]`, `uat: ["prod"]` blocks dev→prod and uat→dev. `copy_from` on the
  receiving side opts in to copies from higher environments: `dev.copy_from: ["uat"]` lets uat be copied into dev.
  Order in the pipeline is not enforced, only these lists. Changing a rule does not affect promotions already waiting for approval.
- **Read vs edit scope:** `namespaces` / `environments` are what a user or key can read; `edit_namespaces` / `edit_environments`
  narrow where `write` applies (default: same as the read scope). Example: read `["*"]`, edit `["dev"]`. Grants follow the same
  "no more than you hold" rule. Existing users and keys keep `["*"]`, so nothing changes until you narrow it.
- **API keys** (`POST /v1/keys`, users only) are never broader than their creator, inherit the creator's `approval_envs`, and
  can't manage users, mint keys or decide approvals. Deleting a user revokes the keys they made. The token is returned once.
- **Identity:** each user has a unique `username` (the login name, a-z 0-9 - _ .), an optional display `name`, and an optional
  unique `email`. Emails are stored lowercased. You can sign in with either the username or the email. The profile picture is
  the Gravatar for the email (`avatar_url`, computed from its MD5 hash); users without an email get initials.
- **Login:** users are created with a temporary password and must change it first (until then only password/passkey/`me`/logout
  endpoints work). A user has one password or none (passkey-only), plus any number of passkeys.
  Removing the password needs at least one passkey; the last passkey can't be removed from a passwordless account.
- Keys can also be inserted into `api_keys` by hand (`init.sql` has an example). Roles `read` / `write` / `admin` there.

### Passkeys (WebAuthn)

Both ceremonies are two calls. `options` is `{"publicKey": {...}}`, the shape `navigator.credentials.create/get` expects
(binary fields are base64url, so use `@simplewebauthn/browser` or convert). Send the browser's result back as `credential`.

```
POST /v1/me/passkeys/register/start    (session)  -> {challenge_id, options}
POST /v1/me/passkeys/register/finish   (session)  {challenge_id, name?, credential}
POST /v1/auth/passkey/start            (no body)  -> {challenge_id, options}
POST /v1/auth/passkey/finish           {challenge_id, credential} -> same response as password login
GET /v1/me/passkeys      DELETE /v1/me/passkeys/:id
```

- **Login needs no username.** Passkeys are discoverable: the browser offers this site's passkeys, and the server finds the
  account from the credential id. The login page also starts a *conditional* request, so passkeys appear in the username
  field's autofill as the user types. If the user ignores it, the password form still works.
- Passkeys are registered with `user.name` = the username (what the authenticator shows). webauthn-rs needs a UUID user handle,
  so the handle is not the username itself. Registration asks for a resident key, because conditional login needs one.
  Passkeys registered before this change may not be resident and won't be offered for sign-in: delete and re-add them.

## API

```
POST /v1/auth/login {identifier, password}  ·  POST /v1/auth/logout  ·  GET /v1/me  ·  PATCH /v1/me/profile {name, email}
POST /v1/me/password {current_password?, new_password}  ·  DELETE /v1/me/password   (go passkey-only)
POST /v1/users  GET /v1/users  DELETE /v1/users/:username
POST /v1/keys   GET /v1/keys   DELETE /v1/keys/:id
GET /v1/approvals?status=&namespace=  ·  GET /v1/approvals/:id  ·  POST /v1/approvals/:id/{approve,reject,cancel}

POST /v1/evaluate                                   {namespace?, environment, flag, subject_id?, attempt?, event_id?}
POST /v1/namespaces            GET /v1/namespaces                 (admin to create)
POST /v1/environments {name, color?, required_approvals?}   GET /v1/environments   GET /v1/environments/details
PUT /v1/environments/order {order}   PUT /v1/environments/:name {color?, required_approvals?}   (admin)
POST /v1/namespaces/:ns/flags  GET /v1/namespaces/:ns/flags
GET|DELETE /v1/namespaces/:ns/flags/:key
PUT /v1/namespaces/:ns/flags/:key/tags {tags}  ·  GET /v1/tags  ·  PUT /v1/tags/:name {color?}   (tags: see below)
GET|PUT /v1/namespaces/:ns/flags/:key/envs/:env     PUT body: {config, if_version?}
POST /v1/namespaces/:ns/promote                     {from, to, flags?, dry_run?, reason?}  -> {pending_approval?, results}
GET /v1/audit?namespace=&limit=
GET /healthz
GET /v1/ping                                         (any key; 200, or 401 "key does not exist" for every kind of bad key)
```

`if_version`: `0` = create only, `n` = update only if current version is `n`, omitted = overwrite.

```bash
# 50/50, sticky per user
curl -X PUT $H/v1/namespaces/default/flags/new-checkout/envs/dev -H "Authorization: Bearer $KEY" \
  -d '{"config":{"strategy":{"type":"percentage","buckets":[{"variant":"true","weight":50},{"variant":"false","weight":50}]}}}'

# 25% now, 50% tomorrow, 100% the day after
'{"config":{"strategy":{"type":"phased","steps":[
  {"at":"2026-12-03T00:00:00Z","buckets":[{"variant":"true","weight":25},{"variant":"false","weight":75}]},
  {"at":"2026-12-04T00:00:00Z","buckets":[{"variant":"true","weight":50},{"variant":"false","weight":50}]},
  {"at":"2026-12-05T00:00:00Z","buckets":[{"variant":"true","weight":100},{"variant":"false","weight":0}]}]}}}'

# off at midnight, back on in the morning
'{"config":{"strategy":{"type":"scheduled","default":"true","changes":[
  {"at":"2026-12-04T00:00:00Z","variant":"false"},{"at":"2026-12-04T08:00:00Z","variant":"true"}]}}}'

# A -> B -> C per user across attempts 1..3, random after
'{"config":{"off_variant":"A","strategy":{"type":"rotation","variants":[{"variant":"A"},{"variant":"B"},{"variant":"C"}],"after":"random"}}}'

# preview, then promote dev -> prod
curl -X POST $H/v1/namespaces/default/promote -d '{"from":"dev","to":"prod","dry_run":true}'
```

## Not in iteration 1

No config cache (every evaluation reads the DB), no batch evaluate, no attribute/segment targeting,
no mutual-exclusion groups, no event/metric counters, no rate limiting (login included) or request-size limits,
no persisted sticky assignments (stickiness is purely hash-based).
Users: no endpoint to edit a user's permissions or reset another user's password (delete and recreate), no email/invite flow,
no password-reset or lost-passkey recovery, no MFA on top of passwords.

## Dashboard, API reference and docs

- `ui/`: React dashboard (Vite, Mantine). `/` is the landing page with sign-in, and links to the documentation and API reference. Login (password or passkey), flags and per-environment config editing, promotion with approvals, users, API keys, audit log. Dev: `cd ui && npm ci && npm run dev` (port 5173).
- `site/`: documentation and API reference (Fumadocs on Next.js, **static export** to `site/out`). The API reference is generated from `openapi.yaml` (one page per endpoint, with schemas, code samples in several languages and a try-it console). ``NEXT_PUBLIC_APP_URL` is baked in at build time. Visitors enter their API URL in the docs, so add the docs origin to `ABACUS_CORS_ORIGINS` on the API so the console works. See `site/README.md`.
- The dashboard reads `/config.json` at runtime (`apiUrl`, `docsUrl`), so one build runs anywhere.

## Build and deploy

```bash
scripts/build.sh            # produces build/
```

`build/` holds the `abacus` binary, `ui/`, `site/`, `.env`, `data/abacus.db` (schema applied), `init.sql`, `migrations/`, `scripts/migrate.sh` and `run.sh`. Copy it to the target, edit `.env`, run `./run.sh` (it also serves `ui/` and `site/` with miniserve if installed). Set `ABACUS_RP_ORIGIN` to the dashboard's public origin (CORS and passkeys depend on it) and `ABACUS_PUBLIC_API_URL` to the API's public URL. Use `TARGET=<triple>` to cross-compile. Existing databases are upgraded with `scripts/migrate.sh <db> .`; the app never migrates itself.

Docker: `cp .env.example .env && docker compose up --build`. Services: `migrate` (one-shot), `api` (:8080), `ui` (miniserve, :5173), and `docs` (:4321, only with `--profile docs`). First login is `admin` / `admin`, and you must change it.

On a volume that refuses `chmod` (some external drives), `npm` and the `libsql-ffi` build fail in place; `build.sh` builds front-ends in a temp dir, and you can set `CARGO_TARGET_DIR` to a local disk.

## Frontend and backend on separate hosts

The dashboard reads its API address at runtime from `/config.json`, so the same UI image works anywhere. For example, a Cloud Run API and a Cloud Run dashboard:

| Service | Set |
|---|---|
| API (`api`) | `ABACUS_RP_ORIGIN=https://<dashboard-url>` (the browser origin; CORS always allows it), `ABACUS_CORS_ORIGINS=https://<docs-url>` (the docs origin, so its try-it console can call the API), `ABACUS_RP_ID=<dashboard host>`, `ABACUS_PUBLIC_DOCS_URL=<docs url>` |
| Dashboard (`ui`) | `ABACUS_PUBLIC_API_URL=https://<api-url>` (written to `/config.json` at container start), `ABACUS_PUBLIC_DOCS_URL=<docs url>` |

- The API listens on `$PORT` when `ABACUS_BIND` is unset, and the dashboard container serves on `$PORT`, as Cloud Run sets it.
- Passkeys are bound to the dashboard's origin, so `ABACUS_RP_ORIGIN` must be the URL users open, not the API URL.
- The docs container reads `ABACUS_PUBLIC_API_URL` and `ABACUS_PUBLIC_APP_URL` (the dashboard URL) when it starts, so one docs image works anywhere. Restart it after changing them.
- The API's database is a single libSQL file. Cloud Run needs it on a mounted volume or a remote libSQL server (`ABACUS_DATABASE_URL=libsql://…` with `ABACUS_DATABASE_TOKEN`); with more than one instance, use the remote option.

## Email

Both transports (SMTP and Amazon SES) are compiled into the default build, including the Docker image. Email stays off until you set `ABACUS_EMAIL_ENABLED=true`; `ABACUS_EMAIL_TRANSPORT` chooses `smtp` or `ses` at run time. All credentials come from environment variables (see `.env.example`).

For a build without email: `cargo build --release --no-default-features`. To build just one transport: `--no-default-features --features email-smtp` (or `email-ses`); `email` alone does not compile.

| Env var | Default | |
|---|---|---|
| `ABACUS_EMAIL_ENABLED` | `false` | run-time switch |
| `ABACUS_EMAIL_FROM` | required | sender, e.g. `Abacus <noreply@example.com>` |
| `ABACUS_EMAIL_TRANSPORT` | required | `smtp` or `ses` |
| `ABACUS_SMTP_HOST` / `_PORT` | required / `587` | |
| `ABACUS_SMTP_USER` / `_PASSWORD` | – | set both or neither |
| `ABACUS_SMTP_TLS` | `starttls` | `starttls`, `tls` (implicit, port 465) or `none` |
| `ABACUS_SES_REGION` | AWS chain | e.g. `us-east-1` |
| `ABACUS_SES_ACCESS_KEY_ID` / `_SECRET_ACCESS_KEY` / `_SESSION_TOKEN` | AWS chain | key and secret together; token optional. Unset: standard AWS credentials (`AWS_*` vars, profile, instance/task role) |
| `ABACUS_SES_CONFIGURATION_SET` | – | optional |
Emails cover account, flag, promotion and key events: user invitations and password resets (new random password, sent by email), password and passkey changes, flag toggles and config changes, namespace/environment/tag/flag saves, promotion requests, approvals, rejections and cancellations, API keys and approve access. Admins turn each email on or off and set CC lists under System > Email notifications; the settings live in the `email_settings` table (migration 0012). Password emails never go to CC lists. Sending runs in the background; a failure is logged and never fails the request that caused it. Code lives in `src/notice.rs` (events, recipients, settings) and `src/mail/` (delivery). Templates (askama, HTML extends `mail/_layout.html`) are in `templates/mail/<event>/template.{html,txt}`.

## Redis cache (optional)

Set `ABACUS_ENABLE_REDIS=true` to cache flag definitions and per-environment configs (the evaluate hot path). libSQL stays the source of truth.

Which Redis is used:

| `ABACUS_ENABLE_REDIS` | `ABACUS_REDIS_URL` | Result |
|---|---|---|
| off | (any) | no cache (a URL on its own only logs a warning) |
| on | set | that Redis: a hosted instance (`rediss://…`), a localhost one, anything reachable |
| on | unset | the bundled Redis: the compose `redis` service in Docker, `redis-server` on `127.0.0.1:6379` when run natively (`run.sh` starts it if installed) |

If the cache is on and Redis can't be reached at startup, the API exits with an error. Once running, a Redis outage only costs speed.

- **Write-through:** creating a flag, saving a config, promoting, and approving store the new value in Redis right after the database commit; deleting a flag removes its keys.
- **Read-through:** evaluate and the flag/config GETs read Redis first and fill it on a miss.
- **Ordering:** configs are stored with their version and only replaced by a newer one, so a slow reader can't overwrite a fresh write.
- **Failures:** Redis errors or >250 ms stalls are logged and the request uses the database. A lost cache write deletes the key, and every entry expires after `ABACUS_CACHE_TTL_SECS`.
- **Not cached:** users, sessions, API keys, approvals, the audit log (auth is checked against the database on every request).
- The compose `redis` service runs whether or not the cache is on (it is idle when off). It has no volume.

## Access log

Every successful `POST /v1/evaluate` is recorded in the `access_log` table (migration `0004`), written in the background in
batches so evaluation is never slowed down. In the dashboard each flag has an **Access log** tab: a sortable table you can filter by
event id, subject, variant and reason (with a live mode), and a **SQL** box over the same entries.

- `GET /v1/access-log?namespace=&flag=&env=&event_id=&subject_id=&variant=&reason=&since=&until=&sort=&order=&limit=&offset=`
- `POST /v1/access-log/query {namespace, flag?, env?, since?, until?, sql}`
- **Subjects are hashed by default.** `ABACUS_ACCESS_LOG_SUBJECTS=hash` (default) stores a sha256 prefix, so equal subjects still match
  and the `subject_id` filter hashes what you type; `plain` stores it as sent; `off` stores nothing.
- **The SQL box is sandboxed, and nothing is copied.** Your query runs on the real table behind a CTE named `access_log` that holds only
  the newest 20,000 entries you may read for the scope you picked, so that name never reaches other namespaces' rows. A query that names
  the schema (`main.access_log`) is rejected, since that would bypass the CTE. The connection is `query_only` under an engine-level
  authorizer that allows only `SELECT`, that table and a short list of plain functions, so users, sessions and keys cannot be read.
  Writes, `PRAGMA`, `ATTACH`, recursive CTEs and `;` are refused; a query is stopped after 3 s and returns at most 1,000 rows.
  This needs a local libSQL file: the authorizer is a client-side hook and does not exist on a remote (`libsql://`) connection.
- Rows are never pruned by the app. Delete old ones yourself, e.g. `DELETE FROM access_log WHERE ts < strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days');`.
- Rows still queued when the process is killed are lost (at most a fraction of a second of traffic).
