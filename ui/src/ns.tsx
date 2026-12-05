import { useLocalStorage } from "@mantine/hooks";
import { createContext, useContext, type ReactNode } from "react";
import { useNamespaces } from "./hooks";

interface NsCtx {
  ns: string;
  setNs: (n: string) => void;
  namespaces: string[];
}
const Ctx = createContext<NsCtx>({ ns: "default", setNs: () => {}, namespaces: [] });
export const useNs = () => useContext(Ctx);

/** The namespace the dashboard is currently looking at (remembered per browser). */
export function NsProvider({ children }: { children: ReactNode }) {
  const q = useNamespaces();
  const [stored, setNs] = useLocalStorage({ key: "abacus.ns", defaultValue: "default" });
  const namespaces = q.data ?? [];
  const ns = namespaces.includes(stored) ? stored : (namespaces[0] ?? stored);
  return <Ctx.Provider value={{ ns, setNs, namespaces }}>{children}</Ctx.Provider>;
}
