# abacus

**Feature flags and A/B tests you host yourself.**

[![CI](https://github.com/loggerheads-with-binary/abacus/actions/workflows/ci.yml/badge.svg)](https://github.com/loggerheads-with-binary/abacus/actions/workflows/ci.yml)
[![Release](https://github.com/loggerheads-with-binary/abacus/actions/workflows/release.yml/badge.svg)](https://github.com/loggerheads-with-binary/abacus/actions/workflows/release.yml)
[![Release clients](https://github.com/loggerheads-with-binary/abacus/actions/workflows/release-clients.yml/badge.svg)](https://github.com/loggerheads-with-binary/abacus/actions/workflows/release-clients.yml)<br>
[![Latest release](https://img.shields.io/github/v/release/loggerheads-with-binary/abacus?label=server&sort=semver)](https://github.com/loggerheads-with-binary/abacus/releases)
[![License](https://img.shields.io/github/license/loggerheads-with-binary/abacus)](LICENSE)


[![Documentation](https://img.shields.io/badge/docs-loggerheads--with--binary.github.io%2Fabacus-blue?logo=readthedocs&logoColor=white)](https://loggerheads-with-binary.github.io/abacus/)
[![Docker images on GHCR](https://img.shields.io/badge/ghcr.io-abacus--api%20%C2%B7%20ui%20%C2%B7%20migrate%20%C2%B7%20docs-2496ED?logo=docker&logoColor=white)](https://github.com/orgs/loggerheads-with-binary/packages?repo_name=abacus)

**SDKs**

[![PyPI](https://img.shields.io/pypi/v/abacus-flags-client?label=python&logo=pypi&logoColor=white)](https://pypi.org/project/abacus-flags-client/)
[![npm](https://img.shields.io/npm/v/abacus-flags-client?label=typescript&logo=npm)](https://www.npmjs.com/package/abacus-flags-client)
[![crates.io](https://img.shields.io/crates/v/abacus-flags-client?label=rust&logo=rust)](https://crates.io/crates/abacus-flags-client)
[![Go](https://img.shields.io/github/v/tag/loggerheads-with-binary/abacus?filter=client-go-v*&label=go&logo=go&logoColor=white)](https://pkg.go.dev/github.com/loggerheads-with-binary/abacus/clients/go/abacus-flags-client)

---

## What is abacus?

abacus lets you change what your product does without shipping new code.

You wrap a piece of behaviour in a **flag**: a new checkout page, a risky database change, a pricing experiment. Your app asks abacus "what should this user see?" and abacus answers. Turn the flag on for 5% of users, then 50%, then everyone. If something breaks, switch it off in one click. No deploy needed.

A simple on/off flag is just an experiment with two outcomes. A/B tests with three or four outcomes work the same way, so there is one idea to learn and not two.

abacus runs on your own servers. Your flags, your users' identifiers and your audit history stay with you.

## What you get

**Roll out gradually, and keep it stable.**
Send a fixed share of users to a new feature, or grow the share over time ("25% today, 50% tomorrow, everyone on Friday"). A user who got the new version keeps getting it as the share grows. Nobody flips back and forth.

**Several ways to split traffic.**
Fixed percentages, rollouts that change on a schedule, time-of-day windows ("on from 08:00 to 20:00 in Mumbai"), timed switches, and "try A, then B, then C" for users who retry something. See [strategies](https://loggerheads-with-binary.github.io/abacus/docs/strategies/).

**Target the right people.**
Serve a variant by country, region or plan, to named groups of users, or to one specific person while you test. A targeting rule can run any strategy, so a phased rollout for one plan or a daily window for one region is a single rule. Group countries by continent (built in), EU or your own lists, and give a region aliases (`asia-south-1` = Mumbai = BOM = Asia/Mumbai) so every system's spelling matches.

**Move safely from dev to production.**
Each flag has its own settings per environment (dev, staging, prod). Try a change in dev, preview what a promotion would do, then promote it. Sensitive environments can demand that one or more people approve first, and each approval needs a written reason.

**A kill switch for every flag.**
One toggle turns a flag off in an environment and serves a safe fallback.

**Know who changed what.**
Every change is recorded in an audit log. Every evaluation can be recorded too, so you can see which user got which variant and why. User ids are stored hashed by default. The Analytics page turns both logs into charts and plain-language findings: traffic over time against the previous period, how each variant was split per flag, plan, country and region, when calls arrive, who changed what, and which callers ask for flags that do not exist.

**People and permissions.**
Give each person access to only the namespaces and environments they need, and decide who may edit, approve or manage users. Permissions can be changed after a user is created and apply from their next request. Sign-in works with passwords or passkeys. Services get their own API keys that can never do more than the person who made them.

**A dashboard your whole team can use.**
Product managers can run a rollout and engineers can search the access log. Neither needs a terminal.

**Optional extras.**
A Redis cache for busy services. Email notifications over SMTP or Amazon SES. Tags to organise flags. Both are off until you turn them on.

## How it fits together

```
 your apps ──(SDK)──▶  abacus API  ──▶  database (one file, or a remote libSQL server)
                          ▲
 your team ──▶ dashboard ─┘          documentation site (optional)
```

- **The API** is a single small program. It answers "which variant?" and stores all configuration.
- **The dashboard** is where your team manages flags, people and approvals.
- **The database** is [libSQL](https://github.com/tursodatabase/libsql), a SQLite-compatible database. By default it is one file, so backup is copying a file.
- **SDKs** let your apps ask abacus for answers in a few lines of code.

## Quick look

A few lines in your app:

```python
from abacus_flags_client import Client

abacus = Client("https://flags.example.com/backend", API_KEY, environment="prod")

if abacus.evaluate("new-checkout", subject_id=user.id).value:
    show_new_checkout()
```

The same call exists in every SDK:

| Language | Install | Version | Guide |
|---|---|---|---|
| Python | `pip install abacus-flags-client` | [![PyPI](https://img.shields.io/pypi/v/abacus-flags-client?label=)](https://pypi.org/project/abacus-flags-client/) | [clients/python](clients/python) |
| TypeScript / JavaScript | `npm install abacus-flags-client` | [![npm](https://img.shields.io/npm/v/abacus-flags-client?label=)](https://www.npmjs.com/package/abacus-flags-client) | [clients/typescript](clients/typescript) |
| Rust | `cargo add abacus-flags-client` | [![crates.io](https://img.shields.io/crates/v/abacus-flags-client?label=)](https://crates.io/crates/abacus-flags-client) | [clients/rust](clients/rust) |
| Go | `go get github.com/loggerheads-with-binary/abacus/clients/go/abacus-flags-client` | [![Go](https://img.shields.io/github/v/tag/loggerheads-with-binary/abacus?filter=client-go-v*&label=)](https://pkg.go.dev/github.com/loggerheads-with-binary/abacus/clients/go/abacus-flags-client) | [clients/go](clients/go/abacus-flags-client) |

SDKs only ask questions ("what should this user see?"). They cannot change flags or create keys, so a leaked key in a mobile app or web page can do little harm. Browser keys can read only flags tagged for the front end.

For every endpoint, request and response, see the [API reference](https://loggerheads-with-binary.github.io/abacus/docs/api-overview/).

## Self-hosting

You need a server with Docker and the Compose plugin. The images are already built and published on GitHub Container Registry (`ghcr.io/loggerheads-with-binary/abacus-api`, `-ui`, `-migrate` and `-docs`), so nothing is compiled on your machine.

### 1. Start it

```bash
mkdir abacus && cd abacus
curl -fsSLO https://raw.githubusercontent.com/loggerheads-with-binary/abacus/main/docker-compose.yml
curl -fsSL  https://raw.githubusercontent.com/loggerheads-with-binary/abacus/main/.env.example -o .env
docker compose up -d
```

This starts:

| Part | What it does | Where |
|---|---|---|
| `migrate` | Prepares or upgrades the database, then exits | runs on every start |
| `api` | The abacus service | `127.0.0.1:8080` |
| `ui` | The dashboard | `127.0.0.1:5173` |
| `redis` | Cache, used only if you turn it on | internal |
| `docs` | Your own copy of the documentation | optional, `--profile docs` |

Both ports listen on `127.0.0.1` only, so nothing is reachable from the internet yet. Your data lives in the `abacus-data` Docker volume. **Back that volume up.**

### 2. Change the default password first

A new install has one user: `admin` with password `admin`. Anyone who can reach the sign-in page can use it, so change it while the server is still private.

1. Keep `.env` as it is and run `docker compose up -d`.
2. From your laptop, open a tunnel: `ssh -L 5173:127.0.0.1:5173 -L 8080:127.0.0.1:8080 you@your-server`
3. Open `http://localhost:5173`, sign in as `admin` / `admin` and choose a new password. Create your real users now too.

abacus has no login rate limiting yet, so also add one at your proxy for `POST /v1/auth/login`.

### 3. Put it behind a reverse proxy

abacus does not handle HTTPS itself. Put a reverse proxy in front of it. [Caddy](https://caddyserver.com) is the easiest because it gets and renews certificates for you. Pick one of the two layouts.

#### Option A: one address, two prefixes

Everyone uses `https://flags.example.com`. The dashboard lives under `/frontend` and the API under `/backend`. This is the simplest to run, because the dashboard and API share one origin.

In `.env`:

```bash
ABACUS_UI_BASE_PATH=/frontend
ABACUS_PUBLIC_API_URL=https://flags.example.com/backend
ABACUS_RP_ORIGIN=https://flags.example.com
ABACUS_RP_ID=flags.example.com
ABACUS_TRUSTED_PROXY_HOPS=1
```

`Caddyfile`:

```
flags.example.com {
	handle_path /backend/* {
		reverse_proxy 127.0.0.1:8080
	}
	handle /frontend/* {
		reverse_proxy 127.0.0.1:5173
	}
}
```

The two `handle` kinds differ on purpose. `handle_path` removes `/backend` before passing the request on, because the API does not know about the prefix. `handle` keeps `/frontend`, because the dashboard does. Restart the dashboard after changing the prefix.

Your SDKs then use `https://flags.example.com/backend` as their address.

#### Option B: one host name each

The dashboard and API get their own host names.

In `.env`:

```bash
ABACUS_RP_ORIGIN=https://flags.example.com
ABACUS_RP_ID=flags.example.com
ABACUS_PUBLIC_API_URL=https://flags-api.example.com
ABACUS_TRUSTED_PROXY_HOPS=1
```

`Caddyfile`:

```
flags.example.com     { reverse_proxy 127.0.0.1:5173 }
flags-api.example.com { reverse_proxy 127.0.0.1:8080 }
```

Apply the changes with `docker compose up -d`.

Things to know:

- **Passkeys are tied to the dashboard's exact address.** Register them after the final address is live. A passkey made on `localhost` will not work on `flags.example.com`.
- **`ABACUS_TRUSTED_PROXY_HOPS`** is the number of proxies in front of abacus. It lets abacus see real client addresses. If you are unsure, the dashboard shows the right number under System > Maintenance > Proxy hops.
- nginx and Traefik work the same way. The [deployment guide](https://loggerheads-with-binary.github.io/abacus/docs/deployment/) has examples.

### 4. Host your own documentation (optional)

`.env` points the dashboard at the published documentation by default, which is fine for most people. To serve your own copy, with samples pointing at your API:

```bash
docker compose --profile docs up -d
```

### Upgrading

```bash
docker compose pull && docker compose up -d
```

To stay on a specific version, set `ABACUS_VERSION=1.2.3` in `.env` first. Database changes are applied for you on every start, and each is applied once. Back up the volume before a major upgrade.

### Locked out?

If the only admin loses their password, run this on the server. It prints a temporary password once and forces a change at next sign-in:

```bash
docker compose run --rm api break-glass
```

### Settings

Everything is configured through `.env`. The file is commented, and every setting is listed in the [configuration guide](https://loggerheads-with-binary.github.io/abacus/docs/configuration/).

### Other ways to run it

- **Separate hosts.** The dashboard and API can live apart, for example as two Cloud Run services. See the [deployment guide](https://loggerheads-with-binary.github.io/abacus/docs/deployment/).
- **Without Docker.** `scripts/build.sh` produces a `build/` folder with the program, dashboard, database and a `run.sh`. Copy it to a server and run it.
- **Remote database.** Point `ABACUS_DATABASE_URL` at a Turso or sqld server (`libsql://...`) when you need more than one API instance.

## Good to know

abacus is young. Before you rely on it in production, know that it does not yet have:

- login rate limiting, or built-in HTTPS (use your proxy for both);
- multi-factor sign-in on top of passwords (passkeys are supported);
- editing a user's permissions after creation (delete and recreate);
- stored assignments. Stability comes from hashing the user id, so changing a flag's salt reshuffles everyone;
- experiment results or metrics. abacus tells you who saw what, and the analysis is up to you.

The documentation's [limitations page](https://loggerheads-with-binary.github.io/abacus/docs/limitations/) tracks the full list.

## Versions and releases

The server and each SDK are released on their own, so their versions differ. The badges at the top always show the latest of each.

| What | How it is released | Where it appears |
|---|---|---|
| Server, dashboard, docs | Push a tag like `v1.2.0` | GitHub release, images on GHCR, docs on GitHub Pages |
| Python SDK | Push `client-python-v0.2.0` | PyPI |
| TypeScript SDK | Push `client-typescript-v0.2.0` | npm (pre-releases such as `-rc.1` go to the `next` tag) |
| Rust SDK | Push `client-rust-v0.2.0` | crates.io |
| Go SDK | Push `client-go-v0.2.0` | Go module proxy |

Tags must point at a commit on `main`. See the [changelog](CHANGELOG.md) for what changed.

## Learn more

- [Documentation](https://loggerheads-with-binary.github.io/abacus/): quickstart, concepts, strategies and recipes
- [API reference](https://loggerheads-with-binary.github.io/abacus/docs/api-overview/): every endpoint, with a try-it console
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md): how to report a vulnerability

## Contributing

abacus is a Rust service (axum, libSQL) with a React dashboard in `ui/` and a documentation site in `site/`. Run `cargo test` for the server tests. Building on an external drive can fail in `libsql-ffi`. If it does, set `CARGO_TARGET_DIR` to a folder on your internal disk.

## License

[MIT](LICENSE)
