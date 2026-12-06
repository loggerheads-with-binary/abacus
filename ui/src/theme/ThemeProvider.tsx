import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

export type Resolved = "light" | "dark";
/** "system" follows prefers-color-scheme; the other two are explicit choices that persist. */
export type Choice = Resolved | "system";

const KEY = "abacus-theme";
const query = () => window.matchMedia("(prefers-color-scheme: dark)");
const stored = (): Choice => {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "dark" ? v : "system";
  } catch {
    return "system";
  }
};

interface Ctx {
  choice: Choice;
  theme: Resolved;
  setChoice: (c: Choice) => void;
  toggle: () => void;
}
const ThemeCtx = createContext<Ctx | null>(null);

/** Applies data-theme on <html>. The inline script in index.html sets it before first paint, so there is no flash. */
export function ThemeProvider({ children }: { children: ReactNode }) {
  const [choice, setChoiceState] = useState<Choice>(stored);
  const [system, setSystem] = useState<Resolved>(() => (query().matches ? "dark" : "light"));
  const theme: Resolved = choice === "system" ? system : choice;

  useEffect(() => {
    const mq = query();
    const on = () => setSystem(mq.matches ? "dark" : "light");
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const setChoice = useCallback((c: Choice) => {
    setChoiceState(c);
    try {
      if (c === "system") localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, c);
    } catch {
      /* storage blocked: the choice still applies for this session */
    }
  }, []);
  const toggle = useCallback(() => setChoice(theme === "dark" ? "light" : "dark"), [theme, setChoice]);

  const value = useMemo(() => ({ choice, theme, setChoice, toggle }), [choice, theme, setChoice, toggle]);
  return <ThemeCtx.Provider value={value}>{children}</ThemeCtx.Provider>;
}

export function useTheme() {
  const c = useContext(ThemeCtx);
  if (!c) throw new Error("useTheme must be used inside <ThemeProvider>");
  return c;
}
