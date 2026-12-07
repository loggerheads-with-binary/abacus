import "@fontsource-variable/fraunces";
import "@fontsource-variable/inter";
import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import "./styles/tokens.css";
import "json-diff-kit/dist/viewer.css";
import "./styles.css";
import { MantineProvider } from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import App from "./App";
import { AuthProvider } from "./auth";
import { loadConfig } from "./config";
import { NsProvider } from "./ns";
import { theme, cssVariablesResolver } from "./theme";
import { ThemeProvider, useTheme } from "./theme/ThemeProvider";

/** Mantine follows our ThemeProvider (single source of truth for light/dark). */
function Mantine({ children }: { children: React.ReactNode }) {
  const { theme: scheme } = useTheme();
  return (
    <MantineProvider theme={theme} cssVariablesResolver={cssVariablesResolver} forceColorScheme={scheme}>
      {children}
    </MantineProvider>
  );
}
const qc = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } } });

void loadConfig().then(() => {
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <ThemeProvider>
        <Mantine>
        <Notifications position="top-right" />
        <QueryClientProvider client={qc}>
          <BrowserRouter basename={new URL(document.baseURI).pathname.replace(/\/$/, "") || undefined}>
            <AuthProvider>
              <NsProvider>
                <App />
              </NsProvider>
            </AuthProvider>
          </BrowserRouter>
        </QueryClientProvider>
      </Mantine>
        </ThemeProvider>
    </React.StrictMode>,
  );
});
