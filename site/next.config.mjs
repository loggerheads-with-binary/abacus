import { createMDX } from 'fumadocs-mdx/next';

const withMDX = createMDX();

/** @type {import('next').NextConfig} */
const config = {
  // Fully static: `next build` writes the site to out/, which any static host (miniserve, nginx, S3) can serve.
  output: 'export',
  // /docs/foo/ -> out/docs/foo/index.html, which plain file servers resolve without rewrites.
  trailingSlash: true,
  images: { unoptimized: true },
  // Set only for GitHub Pages project hosting (e.g. /abacus); empty means served from the root.
  basePath: process.env.NEXT_PUBLIC_BASE_PATH || undefined,
  reactStrictMode: true,
};

export default withMDX(config);
