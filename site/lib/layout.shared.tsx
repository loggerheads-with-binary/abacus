import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';
import { appName, appUrl } from './shared';

function Logo() {
  return (
    <span className="flex items-center gap-2 font-semibold tracking-tight">
      <svg width="22" height="22" viewBox="0 0 32 32" aria-hidden>
        <rect width="32" height="32" rx="8" fill="url(#g)" />
        <defs>
          <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#6f58f0" />
            <stop offset="1" stopColor="#c158e6" />
          </linearGradient>
        </defs>
        <g stroke="#fff" strokeWidth="2" strokeLinecap="round">
          <line x1="7" y1="10" x2="25" y2="10" />
          <line x1="7" y1="16" x2="25" y2="16" />
          <line x1="7" y1="22" x2="25" y2="22" />
        </g>
        <g fill="#fff">
          <circle cx="12" cy="10" r="2.4" />
          <circle cx="19" cy="16" r="2.4" />
          <circle cx="14" cy="22" r="2.4" />
        </g>
      </svg>
      {appName}
    </span>
  );
}

export function baseOptions(): BaseLayoutProps {
  return {
    nav: { title: <Logo />, url: '/docs' },
    links: [
      { text: 'Documentation', url: '/docs', active: 'nested-url' },
      { text: 'API reference', url: '/docs/api-overview', active: 'nested-url' },
      { text: 'Dashboard', url: appUrl, external: true },
    ],
  };
}
