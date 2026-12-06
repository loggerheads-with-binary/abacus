import { Button, Group, Loader, Text } from "@mantine/core";
import { useEffect, useRef } from "react";

/** Sits under a grid and loads the next page shortly before it scrolls into view. The button is the fallback for keyboards and no-IntersectionObserver browsers. */
export function InfiniteSentinel({ hasMore, loading, onMore, shown, total, noun = "results" }: { hasMore: boolean; loading: boolean; onMore: () => void; shown: number; total: number; noun?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const more = useRef(onMore);
  more.current = onMore;
  useEffect(() => {
    const el = ref.current;
    if (!el || !hasMore || loading || typeof IntersectionObserver === "undefined") return;
    const io = new IntersectionObserver((e) => e[0].isIntersecting && more.current(), { rootMargin: "480px 0px" });
    io.observe(el);
    return () => io.disconnect();
  }, [hasMore, loading, shown]);
  return (
    <div ref={ref}>
      <Group justify="center" gap="sm" py="md" role="status" aria-live="polite">
        {loading ? (
          <Loader size="xs" />
        ) : hasMore ? (
          <Button variant="default" size="xs" onClick={onMore}>
            Load more
          </Button>
        ) : (
          total > 0 && (
            <Text size="sm" c="dimmed">
              All {total.toLocaleString()} {noun} shown
            </Text>
          )
        )}
      </Group>
    </div>
  );
}
