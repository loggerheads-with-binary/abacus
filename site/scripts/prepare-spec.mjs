// Writes .generated/openapi.yaml from the repo's openapi.yaml:
//  - adds this deployment's API URL as its server (the "try it" panel calls it from the visitor's browser, so it is
//    baked in at build time:  NEXT_PUBLIC_API_URL=https://api.example.com npm run build)
//  - orders `paths` by the document's `tags` list, so the reference sidebar reads Evaluation, Flags, ... not file order
import { mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { parse, stringify } from 'yaml';

const here = dirname(new URL(import.meta.url).pathname);
const candidates = [process.env.OPENAPI_PATH, resolve(here, '../openapi.yaml'), resolve(here, '../../openapi.yaml')].filter(Boolean);
const src = candidates.find((p) => existsSync(p));
if (!src) throw new Error(`openapi.yaml not found (looked in: ${candidates.join(', ')}). Set OPENAPI_PATH.`);

const doc = parse(readFileSync(src, 'utf8'));
const api = (process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8080').replace(/\/$/, '');
doc.servers = [{ url: api }];

const order = (doc.tags ?? []).map((t) => t.name);
const rank = (item) => {
  const tags = Object.values(item).flatMap((op) => (op && typeof op === 'object' ? (op.tags ?? []) : []));
  const i = Math.min(...tags.map((t) => order.indexOf(t)).filter((n) => n >= 0), order.length);
  return i;
};
doc.paths = Object.fromEntries(Object.entries(doc.paths).sort(([, a], [, b]) => rank(a) - rank(b)));

const out = resolve(here, '../.generated/openapi.yaml');
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, stringify(doc, { lineWidth: 0 }));
console.log(`openapi: ${src} -> ${out} (server ${api}, ${Object.keys(doc.paths).length} paths)`);
