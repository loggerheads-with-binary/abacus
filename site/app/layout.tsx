import { Inter } from 'next/font/google';
import Script from 'next/script';
import type { Metadata } from 'next';
import { Provider } from '@/components/provider';
import './global.css';

const inter = Inter({ subsets: ['latin'] });

export const metadata: Metadata = {
  title: { default: 'abacus docs', template: '%s | abacus' },
  description: 'Self-hosted feature flags and A/B testing: guides and the complete API reference.',
};

export default function Layout({ children }: LayoutProps<'/'>) {
  return (
    <html lang="en" className={inter.className} suppressHydrationWarning>
      <body className="flex flex-col min-h-screen">
        <Provider>{children}</Provider>
        <Script src={`${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/hover-preview.js`} strategy="afterInteractive" />
      </body>
    </html>
  );
}
