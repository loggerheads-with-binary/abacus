import { loader, multiple } from 'fumadocs-core/source';
import { defineDocs } from 'fumadocs-mdx/macro';
import { metaSchema, pageSchema } from 'fumadocs-core/source/schema';
import { docsRoute } from './shared';
import { openapi } from './openapi';

// "Environments & namespaces" -> environments-namespaces, "createKey" -> create-key
const slugify = (name: string) =>
  name
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');

const docs = defineDocs({
  dir: 'content/docs',
  docs: { schema: pageSchema },
  meta: { schema: metaSchema },
});

// Hand-written pages come from content/docs; every endpoint in openapi.yaml becomes a page under /docs/api/<tag>/…
export const source = loader({
  baseUrl: docsRoute,
  source: multiple({
    docs: docs.toFumadocsSource(),
    api: await openapi.staticSource({
      baseDir: 'api',
      per: 'operation',
      groupBy: 'tag',
      meta: true,
      slugify,
      // /docs/api/flags/create-flag/ rather than .../createFlag/
      name(output) {
        // only operations exist here (no webhooks); the typings can't know that
        const item = output.item as { path: string; method: string };
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const op = (this.document.paths as any)[item.path]?.[item.method];
        return slugify(op?.operationId ?? `${item.path}-${item.method}`);
      },
    }),
  }),
  plugins: [openapi.loaderPlugin()],
});
