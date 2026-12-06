import { WebAuthnAbortService, browserSupportsWebAuthnAutofill } from "@simplewebauthn/browser";
import { Alert, Anchor, Box, Button, Center, Divider, Group, Paper, PasswordInput, SimpleGrid, Stack, Text, TextInput, Title, Code, ThemeIcon } from "@mantine/core";
import { post } from "../api";
import { IconApi, IconBook, IconFingerprint, IconFlag, IconGitMerge, IconKey, IconRoute, IconShieldCheck } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { useAuth } from "../auth";
import { config } from "../config";
import { Brand, Logo } from "../components/ui";
import { errMsg } from "../util";

function friendly(e: unknown) {
  const m = errMsg(e);
  // the browser reports a cancelled or timed-out passkey prompt as NotAllowedError
  return /NotAllowed/i.test(`${(e as Error)?.name} ${m}`) ? "Passkey sign-in was cancelled or timed out." : m;
}

/** Top bar shared by the landing page and the public API reference. */
export function SiteHeader() {
  const { user } = useAuth();
  return (
    <Group h={64} px={{ base: "md", md: 40 }} justify="space-between" wrap="nowrap" style={{ borderBottom: "1px solid var(--mantine-color-default-border)" }}>
      <Link to="/" style={{ textDecoration: "none", color: "inherit" }}>
        <Brand size={28} />
      </Link>
      <Group gap="lg" wrap="nowrap">
        <Anchor component={Link} to="/api-docs" size="sm" fw={600} c="inherit" underline="never">
          API docs
        </Anchor>
        <Anchor href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer" size="sm" fw={600} c="inherit" underline="never">
          Documentation
        </Anchor>
        {user && (
          <Button component={Link} to="/" size="xs" variant="light">
            Dashboard
          </Button>
        )}
      </Group>
    </Group>
  );
}

const features = [
  { icon: IconFlag, title: "Flags and A/B tests", text: "Boolean flags and multivariate experiments. Same subject, same answer, every time." },
  { icon: IconRoute, title: "Rollout strategies", text: "Static, percentage, phased ramps, rotation through variants, and scheduled changes." },
  { icon: IconGitMerge, title: "Environments and promotion", text: "Move a config from dev to uat to prod. Protected stages need a second person to approve." },
  { icon: IconShieldCheck, title: "Access you can scope", text: "Namespaces, environments, roles and API keys that are read-only or limited. Every change is audited." },
];

export default function Landing() {
  const { login, loginWithPasskey } = useAuth();
  const nav = useNavigate();
  const [identifier, setIdentifier] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [forgot, setForgot] = useState(false);
  const [forgotDone, setForgotDone] = useState<string | null>(null);

  // Conditional UI: if this browser can autofill passkeys, the username field offers them as the user types.
  useEffect(() => {
    let live = true;
    void browserSupportsWebAuthnAutofill().then((ok) => {
      if (ok && live) {
        loginWithPasskey(true).then(
          () => live && nav("/", { replace: true }),
          () => {},
        );
      }
    });
    return () => {
      live = false;
      void WebAuthnAbortService.cancelCeremony();
    };
    // mount only: re-running would start a second ceremony
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const run = async (f: () => Promise<void>) => {
    void WebAuthnAbortService.cancelCeremony();
    setBusy(true);
    setError(null);
    try {
      await f();
      nav("/", { replace: true });
    } catch (e) {
      setError(friendly(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Box style={{ minHeight: "100vh" }}>
      <SiteHeader />

      <Box style={{ display: "flex", minHeight: "calc(100vh - 64px)" }}>
        <Box
          visibleFrom="md"
          p={56}
          style={{ flex: "1 1 52%", background: "var(--ab-grad)", color: "#fff", display: "flex", flexDirection: "column", justifyContent: "center", position: "relative", overflow: "hidden" }}
        >
          <Stack gap="lg" maw={480} style={{ position: "relative", zIndex: 1 }}>
            <Logo size={44} />
            <Title order={1} style={{ fontSize: "2.6rem", lineHeight: 1.1, letterSpacing: "-0.03em" }}>
              Ship behind a flag.
              <br />
              Learn with every rollout.
            </Title>
            <Text size="lg" style={{ opacity: 0.92 }}>
              abacus is a self-hosted feature flag and A/B testing service. One place for every flag, environment and experiment, with the audit trail to match.
            </Text>
          </Stack>
          {/* decorative beads */}
          <svg viewBox="0 0 400 400" style={{ position: "absolute", right: -80, bottom: -80, width: 520, opacity: 0.18 }} aria-hidden>
            {[80, 160, 240, 320].map((y, r) => (
              <g key={y}>
                <line x1="20" y1={y} x2="380" y2={y} stroke="#e9dfc4" strokeWidth="4" />
                {[0, 1, 2, 3, 4].map((b) => (
                  <circle key={b} cx={60 + b * 56 + ((r * 37 + b * 23) % 90)} cy={y} r="22" fill="#d9b869" style={{ animation: `ab-float ${4 + ((r + b) % 3)}s ease-in-out ${b * 0.3}s infinite` }} />
                ))}
              </g>
            ))}
          </svg>
        </Box>

        <Center p="md" style={{ flex: "1 1 48%" }}>
          <Stack w={400} maw="100%" gap="lg">
            <Stack gap={6}>
              <Box hiddenFrom="md">
                <Brand size={36} />
              </Box>
              <Title order={2} mt={4} style={{ letterSpacing: "-0.02em" }}>
                Sign in
              </Title>
              <Text c="dimmed" size="sm">
                Manage your flags and experiments.
              </Text>
            </Stack>
            <Paper withBorder shadow="md" p="xl" radius="lg">
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  void run(() => login(identifier.trim(), password));
                }}
              >
                <Stack>
                  <TextInput label="Username or email" placeholder="you@example.com" autoComplete="username webauthn" autoFocus value={identifier} onChange={(e) => setIdentifier(e.currentTarget.value)} />
                  <PasswordInput label="Password" placeholder="Your password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.currentTarget.value)} />
                  <Button type="submit" loading={busy} disabled={!identifier || !password}>
                    Sign in
                  </Button>
                </Stack>
              </form>
              <Divider label="or" labelPosition="center" my="md" />
              <Button variant="default" fullWidth leftSection={<IconFingerprint size={16} />} loading={busy} onClick={() => void run(() => loginWithPasskey(false))}>
                Sign in with a passkey
              </Button>
              {error && (
                <Alert color="red" mt="md">
                  {error}
                </Alert>
              )}
              <Anchor component="button" type="button" size="sm" mt="md" onClick={() => setForgot(!forgot)}>
                Forgot password?
              </Anchor>
              {forgot && (
                <Stack mt="xs" gap="sm">
                  {forgotDone ? (
                    <Alert color="green">{forgotDone}</Alert>
                  ) : (
                    <>
                      <Text size="sm" c="dimmed">
                        Enter your username or email above. A new password is emailed to you, and you must choose a new one when you sign in.
                      </Text>
                      <Button
                        variant="default"
                        disabled={!identifier.trim()}
                        loading={busy}
                        onClick={() => {
                          setBusy(true);
                          setError(null);
                          post<{ message: string }>("/v1/auth/forgot-password", { identifier: identifier.trim() })
                            .then((r) => setForgotDone(r.message))
                            .catch((e) => setError(friendly(e)))
                            .finally(() => setBusy(false));
                        }}
                      >
                        Email me a new password
                      </Button>
                    </>
                  )}
                </Stack>
              )}
            </Paper>
            <Group justify="center" gap="lg">
              <Anchor size="sm" component={Link} to="/api-docs">
                API docs
              </Anchor>
              <Anchor size="sm" href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer">
                Documentation
              </Anchor>
            </Group>
          </Stack>
        </Center>
      </Box>

      <Box px={{ base: "md", md: 56 }} py={64} maw={1200} mx="auto">
        <Title order={2} ta="center" mb="xs" style={{ letterSpacing: "-0.02em" }}>
          What you get
        </Title>
        <Text ta="center" c="dimmed" mb={40}>
          The basics, without reading the docs first.
        </Text>
        <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="lg">
          {features.map((f) => (
            <Paper key={f.title} withBorder p="lg" radius="lg">
              <Group wrap="nowrap" align="flex-start">
                <ThemeIcon variant="light" size={40} radius="md">
                  <f.icon size={22} />
                </ThemeIcon>
                <div>
                  <Text fw={700}>{f.title}</Text>
                  <Text size="sm" c="dimmed">
                    {f.text}
                  </Text>
                </div>
              </Group>
            </Paper>
          ))}
        </SimpleGrid>

        <Paper withBorder p="lg" radius="lg" mt="lg">
          <Group gap="xs" mb="sm">
            <IconKey size={18} />
            <Text fw={700}>Ask for a flag from your service</Text>
          </Group>
          <Text size="sm" c="dimmed" mb="md">
            One request returns the variant for a subject. Use an API key from your account. Full reference in the{" "}
            <Anchor component={Link} to="/api-docs" size="sm">
              API docs
            </Anchor>
            .
          </Text>
          <Code block>{`curl -X POST ${config.apiUrl}/v1/evaluate \\
  -H "Authorization: Bearer abk_…" \\
  -H "Content-Type: application/json" \\
  -d '{"environment":"prod","flag":"checkout-button","subject_id":"user-42"}'`}</Code>
        </Paper>

        <Group justify="center" gap="md" mt={48}>
          <Button component={Link} to="/api-docs" variant="default" leftSection={<IconApi size={16} />}>
            API docs
          </Button>
          <Button component="a" href={`${config.docsUrl}/docs/`} target="_blank" rel="noreferrer" variant="default" leftSection={<IconBook size={16} />}>
            Documentation
          </Button>
        </Group>

        <Text ta="center" size="sm" c="dimmed" mt={64}>
          Built by Aniruddh Radhakrishnan
        </Text>
      </Box>
    </Box>
  );
}
