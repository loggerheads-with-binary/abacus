import { Tabs as MTabs, type TabsListProps } from "@mantine/core";
import { useLayoutEffect, useRef, useState } from "react";

/**
 * Tab list with an underline that slides to the active tab.
 * Roles, arrow-key navigation and aria-selected come from Mantine's Tabs (WAI-ARIA tabs pattern).
 */
function List({ children, className, ...rest }: TabsListProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [bar, setBar] = useState({ x: 0, w: 0 });

  // runs after every render: the active tab changes through the parent's state, and setState bails out when nothing moved
  useLayoutEffect(() => {
    const list = ref.current;
    const tab = list?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    if (!list || !tab) return;
    const x = tab.offsetLeft;
    const w = tab.offsetWidth;
    setBar((b) => (b.x === x && b.w === w ? b : { x, w }));
  });

  useLayoutEffect(() => {
    const list = ref.current;
    if (!list || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      const tab = list.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      if (tab) setBar({ x: tab.offsetLeft, w: tab.offsetWidth });
    });
    ro.observe(list);
    return () => ro.disconnect();
  }, []);

  return (
    <MTabs.List ref={ref} className={`ab-tablist ${className ?? ""}`} {...rest}>
      {children}
      <span className="ab-tab-bar" aria-hidden style={{ transform: `translateX(${bar.x}px)`, width: bar.w, opacity: bar.w ? 1 : 0 }} />
    </MTabs.List>
  );
}

export const Tabs = Object.assign((props: React.ComponentProps<typeof MTabs>) => <MTabs {...props} />, {
  List,
  Tab: MTabs.Tab,
  Panel: MTabs.Panel,
});
