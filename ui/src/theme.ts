import { createTheme, type CSSVariablesResolver, type MantineColorsTuple } from "@mantine/core";

/** 10-step ramp around a base colour (index 6): lighter steps mix toward ivory, darker toward ink. */
function ramp(base: string): MantineColorsTuple {
  const n = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const mix = (to: number[], t: number) =>
    "#" +
    n(base)
      .map((c, i) => Math.round(c + (to[i] - c) * t).toString(16).padStart(2, "0"))
      .join("");
  const light = [244, 240, 228];
  const ink = [14, 20, 16];
  return [mix(light, 0.9), mix(light, 0.78), mix(light, 0.6), mix(light, 0.42), mix(light, 0.24), mix(light, 0.1), base, mix(ink, 0.2), mix(ink, 0.4), mix(ink, 0.58)] as unknown as MantineColorsTuple;
}

// Brand is forest. The other named colours are muted so existing `color="teal"` etc. read as part of one palette.
const brand = ramp("#2c4a39");
const brass = ramp("#a4802f");

const order: ("label" | "input" | "description" | "error")[] = ["label", "input", "description", "error"];

export const theme = createTheme({
  primaryColor: "brand",
  primaryShade: { light: 6, dark: 3 },
  autoContrast: true,
  colors: {
    brand,
    yellow: brass,
    orange: ramp("#b0642c"),
    red: ramp("#9c3a2c"),
    teal: ramp("#3e7a6b"),
    green: ramp("#4a7a4f"),
    lime: ramp("#7a8a3a"),
    blue: ramp("#4a6a85"),
    cyan: ramp("#3f7f86"),
    grape: ramp("#7a5a78"),
    violet: ramp("#6b6385"),
    pink: ramp("#a0566a"),
    gray: ["#f4f1e8", "#ece8db", "#d9d3c2", "#c3bca8", "#a39d8a", "#7f8a80", "#566459", "#3b4a40", "#25332a", "#19271f"],
    dark: ["#ece8da", "#c9cfc4", "#9aa99e", "#6f8076", "#35473b", "#25332a", "#19241d", "#111a15", "#0b110e", "#070b09"],
  },
  fontFamily: `"Inter Variable", Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif`,
  fontFamilyMonospace: `ui-monospace, "SF Mono", "JetBrains Mono", Menlo, Consolas, monospace`,
  headings: {
    fontFamily: `"Fraunces Variable", Fraunces, "Iowan Old Style", Georgia, serif`,
    fontWeight: "500",
    sizes: {
      h1: { fontSize: "2.5rem", lineHeight: "1.1" },
      h2: { fontSize: "2rem", lineHeight: "1.15" },
      h3: { fontSize: "1.5rem", lineHeight: "1.25" },
      h4: { fontSize: "1.2rem", lineHeight: "1.3" },
    },
  },
  radius: { xs: "6px", sm: "8px", md: "12px", lg: "16px", xl: "20px" },
  defaultRadius: "md",
  spacing: { xs: "8px", sm: "12px", md: "16px", lg: "24px", xl: "32px" },
  shadows: {
    xs: "var(--shadow-1)",
    sm: "var(--shadow-1)",
    md: "var(--shadow-2)",
    lg: "var(--shadow-3)",
    xl: "var(--shadow-3)",
  },
  focusRing: "auto",
  cursorType: "pointer",
  components: {
    Card: { defaultProps: { radius: "lg", withBorder: true, shadow: "xs" } },
    Paper: { defaultProps: { radius: "lg" } },
    Modal: { defaultProps: { radius: "xl", overlayProps: { blur: 4, backgroundOpacity: 0.5 }, centered: true, transitionProps: { transition: "fade-up", duration: 200 } } },
    Drawer: { defaultProps: { radius: "xl" } },
    Button: { defaultProps: { fw: 500 } },
    Badge: { defaultProps: { fw: 500, radius: "xl" } },
    Tabs: { defaultProps: { variant: "default" } },
    SegmentedControl: { defaultProps: { radius: "md" } },
    // helper text sits under the field so the label is followed directly by the input; examples live in placeholders
    TextInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    Textarea: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    PasswordInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    NumberInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    JsonInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    ColorInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    FileInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    Select: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    MultiSelect: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    TagsInput: { defaultProps: { radius: "md", inputWrapperOrder: order } },
    Tooltip: { defaultProps: { withArrow: false, openDelay: 150, radius: "sm" } },
    Menu: { defaultProps: { radius: "lg", shadow: "md" } },
    Alert: { defaultProps: { radius: "lg" } },
    Skeleton: { defaultProps: { radius: "sm" } },
    Table: { defaultProps: { verticalSpacing: "sm" } },
  },
});

const bridge = {
  "--mantine-color-body": "var(--bg)",
  "--mantine-color-text": "var(--text)",
  "--mantine-color-dimmed": "var(--muted)",
  "--mantine-color-placeholder": "var(--muted)",
  "--mantine-color-default": "var(--surface)",
  "--mantine-color-default-hover": "var(--surface-2)",
  "--mantine-color-default-color": "var(--text)",
  "--mantine-color-default-border": "var(--border)",
  "--mantine-color-anchor": "var(--primary)",
};
/** Points Mantine's semantic variables at our tokens so every Mantine component follows the active theme. */
export const cssVariablesResolver: CSSVariablesResolver = () => ({ variables: {}, light: bridge, dark: bridge });
