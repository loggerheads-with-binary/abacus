// Writes .generated/openapi.yaml from the repo's openapi.yaml:
//  - makes the server a `{server}` variable with no default: the visitor types their abacus URL, which the
//    playground and code samples then use (kept in localStorage; see components/api-connection.tsx)
//  - orders `paths` by the document's `tags` list, so the reference sidebar reads Evaluation, Flags, ... not file order
import { mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { parse, stringify } from 'yaml';

const here = dirname(new URL(import.meta.url).pathname);
const candidates = [process.env.OPENAPI_PATH, resolve(here, '../openapi.yaml'), resolve(here, '../../openapi.yaml')].filter(Boolean);
const src = candidates.find((p) => existsSync(p));
if (!src) throw new Error(`openapi.yaml not found (looked in: ${candidates.join(', ')}). Set OPENAPI_PATH.`);

const doc = parse(readFileSync(src, 'utf8'));
doc.servers = [
  { url: '{server}', variables: { server: { default: '', description: 'Your abacus server URL, e.g. https://api.example.com' } } },
];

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
console.log(`openapi: ${src} -> ${out} (${Object.keys(doc.paths).length} paths)`);
