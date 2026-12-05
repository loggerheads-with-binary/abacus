import { startAuthentication } from "@simplewebauthn/browser";
import { useQueryClient } from "@tanstack/react-query";
import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { get, post, setUnauthorizedHandler, tokenStore } from "./api";
import type { User } from "./types";

interface Session {
  token: string;
}

interface AuthCtx {
  user: User | null;
  loading: boolean;
  isAdmin: boolean;
  /** Username or email. */
  login: (identifier: string, password: string) => Promise<void>;
  /** No username needed. `conditional` runs in the background and waits for the user to pick a passkey from autofill. */
  loginWithPasskey: (conditional?: boolean) => Promise<void>;
  logout: () => Promise<void>;
  refresh: () => Promise<void>;
}

const Ctx = createContext<AuthCtx>(null as unknown as AuthCtx);
export const useAuth = () => useContext(Ctx);

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<User | null>(null);
  const [loading, setLoading] = useState(!!tokenStore.get());
  const qc = useQueryClient();

  const refresh = useCallback(async () => {
    try {
      setUser(await get<User>("/v1/me"));
    } catch {
      tokenStore.clear();
      setUser(null);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    setUnauthorizedHandler(() => {
      tokenStore.clear();
      setUser(null);
      qc.clear();
    });
    if (tokenStore.get()) void refresh();
  }, [qc, refresh]);

  const start = async (s: Session) => {
    tokenStore.set(s.token);
    await refresh();
  };

  const login = async (identifier: string, password: string) => {
    await start(await post<Session>("/v1/auth/login", { identifier, password }));
  };

  const loginWithPasskey = async (conditional = false) => {
    const { challenge_id, options } = await post<{ challenge_id: string; options: { publicKey: any } }>("/v1/auth/passkey/start");
    const credential = await startAuthentication({ optionsJSON: options.publicKey, useBrowserAutofill: conditional });
    await start(await post<Session>("/v1/auth/passkey/finish", { challenge_id, credential }));
  };

  const logout = async () => {
    try {
      await post("/v1/auth/logout");
    } catch {
      // the session may already be gone; clearing locally is what matters
    }
    tokenStore.clear();
    setUser(null);
    qc.clear();
  };

  return (
    <Ctx.Provider value={{ user, loading, isAdmin: user?.role === "admin" || user?.role === "super_admin", login, loginWithPasskey, logout, refresh }}>
      {children}
    </Ctx.Provider>
  );
}
