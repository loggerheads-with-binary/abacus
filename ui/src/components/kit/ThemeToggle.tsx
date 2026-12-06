import { ActionIcon, Tooltip } from "@mantine/core";
import { IconMoon, IconSun } from "@tabler/icons-react";
import { useTheme } from "../../theme/ThemeProvider";

/** Sun and moon cross-fade and rotate; the page colours ease via the transition on :root tokens (see styles.css). */
export function ThemeToggle() {
  const { theme, toggle } = useTheme();
  const dark = theme === "dark";
  return (
    <Tooltip label={dark ? "Switch to light" : "Switch to dark"}>
      <ActionIcon variant="subtle" color="gray" size="lg" radius="md" onClick={toggle} aria-label={dark ? "Switch to light theme" : "Switch to dark theme"} className="ab-theme-toggle" data-dark={dark || undefined}>
        <IconSun size={18} stroke={1.6} className="ab-sun" />
        <IconMoon size={18} stroke={1.6} className="ab-moon" />
      </ActionIcon>
    </Tooltip>
  );
}
