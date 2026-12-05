export const appName = 'abacus';
export const docsRoute = '/docs';
export const AUTHOR = { name: 'Aniruddh Radhakrishnan' };

// Baked in at build time (the site is static): where the dashboard lives.
//   NEXT_PUBLIC_APP_URL=https://flags.example.com npm run build
export const appUrl = (process.env.NEXT_PUBLIC_APP_URL ?? 'http://localhost:5173').replace(/\/$/, '');
