import { ActionIcon, Tabs as MTabs, type TabsListProps } from "@mantine/core";
import { IconChevronLeft, IconChevronRight } from "@tabler/icons-react";
import { useLayoutEffect, useRef, useState } from "react";

/**
 * Tab list with an underline that slides to the active tab.
 * Roles, arrow-key navigation and aria-selected come from Mantine's Tabs (WAI-ARIA tabs pattern).
 */
function List({ children, className, ...rest }: TabsListProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState({ x: 0, w: 0 });
  const [more, setMore] = useState({ left: false, right: false });
  const measure = () => {
    const l = ref.current;
    if (!l) return;
    const left = l.scrollLeft > 1, right = l.scrollLeft + l.clientWidth < l.scrollWidth - 1;
    setMore((m) => (m.left === left && m.right === right ? m : { left, right }));
  };

  // runs after every render: the active tab changes through the parent's state, and setState bails out when nothing moved
  useLayoutEffect(() => {
    const list = ref.current;
    const tab = list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    if (!list || !tab) return;
    const x = tab.offsetLeft;
    const w = tab.offsetWidth;
    setBar((b) => (b.x === x && b.w === w ? b : { x, w }));
    measure();
  });

  useLayoutEffect(() => {
    const list = ref.current;
    if (!list || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      const tab = list.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      if (tab) setBar({ x: tab.offsetLeft, w: tab.offsetWidth });
      measure();
    });
    ro.observe(list);
    return () => ro.disconnect();
  }, []);

  const scroll = (d: number) => ref.current?.scrollBy({ left: d * ref.current.clientWidth * 0.6, behavior: "smooth" });
  const arrow = (side: "left" | "right") => (
    <ActionIcon variant="default" size="sm" radius="xl" aria-label={`Scroll tabs ${side}`} className={`ab-tab-arrow ab-tab-arrow-${side}`} onClick={() => scroll(side === "left" ? -1 : 1)}>
      {side === "left" ? <IconChevronLeft size={14} /> : <IconChevronRight size={14} />}
    </ActionIcon>
  );
  return (
    <div className="ab-tablist-wrap">
      {more.left && arrow("left")}
      <MTabs.List ref={ref} onScroll={measure} className={`ab-tablist ${className ?? ""}`} {...rest}>
        {children}
        <span className="ab-tab-bar" aria-hidden style={{ transform: `translateX(${bar.x}px)`, width: bar.w, opacity: bar.w ? 1 : 0 }} />
      </MTabs.List>
      {more.right && arrow("right")}
    </div>
  );
}

export const Tabs = Object.assign((props: React.ComponentProps<typeof MTabs>) => <MTabs {...props} />, {
  List,
  Tab: MTabs.Tab,
  Panel: MTabs.Panel,
});
