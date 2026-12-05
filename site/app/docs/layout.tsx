import { source } from '@/lib/source';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import { baseOptions } from '@/lib/layout.shared';
import { AUTHOR } from '@/lib/shared';

export default function Layout({ children }: LayoutProps<'/docs'>) {
  const base = baseOptions();
  return (
    <DocsLayout
      tree={source.getPageTree()}
      {...base}
      nav={{ ...base.nav, mode: 'top' }}
      sidebar={{ footer: <p className="px-2 pt-2 text-xs text-fd-muted-foreground">Built by {AUTHOR.name}</p> }}
    >
      {children}
    </DocsLayout>
  );
}
