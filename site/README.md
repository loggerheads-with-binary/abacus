# abacus docs

Documentation and API reference, built with [Fumadocs](https://fumadocs.dev) on Next.js and exported as **static files**
(`next build` writes the whole site to `out/`; any static host can serve it, no Node at runtime).

```bash
npm install
npm run dev     # http://localhost:3000
npm run build   # exports to out/, then fails if any internal link or #anchor is broken
```

## Where things are

| What | Where |
|---|---|
| Guides (Markdown / MDX) | `content/docs/**` (URL = path under `/docs`) |
| Sidebar order and groups | `content/docs/meta.json` (and `strategies/meta.json`) |
| API reference | generated from the repo's `openapi.yaml` on every build, one page per endpoint under `/docs/api/<tag>/<operation>/` |
| API intro and endpoint finder | `content/docs/api-overview.mdx` |
| Header links, logo | `lib/layout.shared.tsx` |
| Author credit, dashboard URL | `lib/shared.ts` |
| Hover-preview overlay on links | `public/hover-preview.js` (styles in `app/global.css`) |
| Spec preparation (server variable, tag order) | `scripts/prepare-spec.mjs` |
| Link checker | `scripts/check-links.mjs` |

## Build-time settings

The site is static, so the dashboard URL is baked in when you build. (The `abacus-docs` container image builds with a placeholder; `docker/site-entrypoint.sh` swaps in `ABACUS_PUBLIC_APP_URL` when the container starts.)

```bash
NEXT_PUBLIC_APP_URL=https://flags.example.com \
npm run build
```

- `NEXT_PUBLIC_APP_URL` (default `http://localhost:5173`): the "Dashboard" link in the header.

The API reference has no built-in server: visitors enter their abacus server URL and an authorization token on the
[API overview](content/docs/api-overview.mdx) page (or in any endpoint's playground), and the API must allow this
site's origin (`ABACUS_CORS_ORIGINS`).

Rebuild after any API change: the reference follows `openapi.yaml`.

## Writing docs

- Link to other pages with absolute paths and a trailing slash, e.g. `[phased](/docs/strategies/phased/)`, and to
  headings with `/docs/glossary/#salt`. The build checks them.
- Start each page with a plain paragraph: the hover preview shows it (title and first paragraph, or heading and
  paragraph for `#anchor` links).
- Use `.md` for plain pages. Use `.mdx` only for components such as `<Callout>` and `<Cards>`; in MDX, wrap anything that
  looks like a tag (`<token>`) in backticks.

## Building on an external volume

`npm` needs `chmod`, which some mounted volumes (e.g. `/Volumes/…` on macOS) refuse. Build in a copy on the internal disk:
`rsync -a --exclude node_modules --exclude .next --exclude out ./ /tmp/abacus-site/` and run npm there (and copy the
repo's `openapi.yaml` to `/tmp/openapi.yaml`, or set `OPENAPI_PATH`). `scripts/build.sh` and the Docker image do this for you.
