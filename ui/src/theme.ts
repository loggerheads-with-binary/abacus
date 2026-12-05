import { createTheme, type MantineColorsTuple } from "@mantine/core";

// indigo -> violet brand ramp
const brand: MantineColorsTuple = ["#f3f1ff", "#e5e1ff", "#cbc4ff", "#ada1ff", "#9486ff", "#7f6dfb", "#6f58f0", "#5e48d6", "#503cbd", "#4230a0"];

const system = `-apple-system, BlinkMacSystemFont, "Inter", "Segoe UI Variable", "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`;

export const theme = createTheme({
  primaryColor: "brand",
  primaryShade: { light: 6, dark: 5 },
  colors: { brand },
  fontFamily: system,
  fontFamilyMonospace: `ui-monospace, "SF Mono", "JetBrains Mono", Menlo, Consolas, monospace`,
  headings: { fontFamily: system, fontWeight: "700", sizes: { h1: { fontSize: "2rem" }, h2: { fontSize: "1.6rem" }, h3: { fontSize: "1.25rem" }, h4: { fontSize: "1.05rem" } } },
  defaultRadius: "md",
  cursorType: "pointer",
  components: {
    Card: { defaultProps: { radius: "lg", withBorder: true, shadow: "xs" } },
    Paper: { defaultProps: { radius: "lg" } },
    Modal: { defaultProps: { radius: "lg", overlayProps: { blur: 6, backgroundOpacity: 0.45 }, centered: true } },
    Button: { defaultProps: { fw: 600 } },
    Badge: { defaultProps: { fw: 600 } },
    Tabs: { defaultProps: { variant: "pills" } },
    SegmentedControl: { defaultProps: { radius: "md" } },
    TextInput: { defaultProps: { radius: "md" } },
    Select: { defaultProps: { radius: "md" } },
    Tooltip: { defaultProps: { withArrow: true } },
    Table: { defaultProps: { verticalSpacing: "sm" } },
  },
});
