// Fails the build on a broken internal link or #anchor in the exported site (out/).
import { readdirSync, readFileSync, existsSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const out = resolve(process.argv[2] ?? 'out');
if (!existsSync(out)) throw new Error(`${out} not found: run \`next build\` first`);

const html = [];
(function walk(dir) {
  for (const f of readdirSync(dir)) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) walk(p);
    else if (f.endsWith('.html')) html.push(p);
  }
})(out);

const base = process.env.NEXT_PUBLIC_BASE_PATH ?? ''; // links carry it; files in out/ do not
const decode = (s) => s.replace(/&amp;/g, '&').replace(/&#x27;|&#39;/g, "'").replace(/&quot;/g, '"');
const ids = new Map(); // file -> Set of ids
const read = (file) => {
  if (!ids.has(file)) ids.set(file, new Set([...readFileSync(file, 'utf8').matchAll(/\sid="([^"]+)"/g)].map((m) => decode(m[1]))));
  return ids.get(file);
};
const fileFor = (pathname) => {
  const p = join(out, decodeURIComponent(pathname));
  if (existsSync(p) && statSync(p).isFile()) return p;
  const idx = join(p, 'index.html');
  return existsSync(idx) ? idx : null;
};

const errors = [];
for (const file of html) {
  const page = '/' + file.slice(out.length + 1).replace(/index\.html$/, '');
  const text = readFileSync(file, 'utf8');
  for (const m of text.matchAll(/<a\s[^>]*?href="([^"]*)"/g)) {
    const href = decode(m[1]);
    if (!href || /^(https?:|mailto:|tel:|\/\/)/.test(href)) continue;
    const [pathAndQuery, hash] = href.split('#');
    let pathname = (pathAndQuery.split('?')[0] || page);
    if (base && pathname.startsWith(base + '/')) pathname = pathname.slice(base.length);
    const target = fileFor(pathname.startsWith('/') ? pathname : join(page, pathname));
    if (!target) {
      errors.push(`${page}: broken link ${href}`);
      continue;
    }
    if (hash && target.endsWith('.html') && !read(target).has(decodeURIComponent(hash))) errors.push(`${page}: missing anchor ${href}`);
  }
}
if (errors.length) {
  console.error(errors.sort().join('\n'));
  console.error(`\n${errors.length} broken link(s) in ${html.length} pages`);
  process.exit(1);
}
console.log(`links ok: ${html.length} pages`);
