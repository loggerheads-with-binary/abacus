import { Alert, Badge, Button, Card, Group, SimpleGrid, Skeleton, Stack, Text, ThemeIcon, Timeline, Title, UnstyledButton } from "@mantine/core";
import { IconArrowRight, IconChecklist, IconFingerprint, IconFlag, IconGitMerge, IconHistory, IconKey, IconPlus } from "@tabler/icons-react";
import type { Icon } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { get } from "../api";
import { useAuth } from "../auth";
import { EmptyState, ago } from "../components/ui";
import { useApprovals, useFlags } from "../hooks";
import { useNs } from "../ns";
import type { AuditEntry } from "../types";
import { covers, describeScope } from "../util";

function Stat({ label, value, to, icon: I, color }: { label: string; value: string | number; to: string; icon: Icon; color: string }) {
  return (
    <UnstyledButton component={Link} to={to} display="block">
      <Card padding="lg" className="ab-lift" h="100%">
        <Group justify="space-between" align="flex-start" wrap="nowrap">
          <div>
            <Text size="xs" c="dimmed" tt="uppercase" fw={700} style={{ letterSpacing: "0.06em" }}>
              {label}
            </Text>
            <Title order={1} mt={6} style={{ letterSpacing: "-0.03em" }}>
              {value}
            </Title>
          </div>
          <ThemeIcon size={42} radius="md" variant="light" color={color}>
            <I size={22} stroke={1.6} />
          </ThemeIcon>
        </Group>
      </Card>
    </UnstyledButton>
  );
}

function Quick({ to, icon: I, title, text }: { to: string; icon: Icon; title: string; text: string }) {
  return (
    <UnstyledButton component={Link} to={to}>
      <Card padding="md" className="ab-lift" h="100%">
        <Group wrap="nowrap" align="flex-start">
          <ThemeIcon variant="light" radius="md" size={34}>
            <I size={18} stroke={1.7} />
          </ThemeIcon>
          <div style={{ flex: 1 }}>
            <Text fw={650} size="sm">
              {title}
            </Text>
            <Text size="xs" c="dimmed">
              {text}
            </Text>
          </div>
          <IconArrowRight size={16} opacity={0.4} />
        </Group>
      </Card>
    </UnstyledButton>
  );
}

const hello = () => {
  const h = new Date().getHours();
  return h < 5 ? "Burning the midnight oil" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
};

const tone = (a: string) => (a.startsWith("flag.delete") || a.includes("reject") ? "red" : a.includes("approv") ? "teal" : a.startsWith("user") || a.startsWith("key") ? "grape" : a.includes("promot") ? "orange" : "brand");

export default function Overview() {
  const { user, isAdmin } = useAuth();
  const { ns } = useNs();
  const flags = useFlags(ns);
  const pending = useApprovals("pending");
  // admins can read the global log; everyone else the namespace they are looking at (if they may)
  const audit = useQuery({
    queryKey: ["audit", "overview", isAdmin ? "*" : ns],
    queryFn: () => get<AuditEntry[]>(`/v1/audit?limit=8${isAdmin ? "" : `&namespace=${ns}`}`),
    retry: false,
  });
  const p = user!.permissions;
  const canWrite = p.write && covers(p.namespaces, ns);
  const nPending = pending.data?.length ?? 0;
  return (
    <Stack gap="xl">
      <div>
        <Title order={1} style={{ letterSpacing: "-0.03em" }}>
          {hello()}, <span className="ab-gradient-text">{user?.name || user?.username}</span>
        </Title>
        <Group gap="xs" mt={6}>
          <Badge variant="light">{user?.role.replace("_", " ")}</Badge>
          <Text size="sm" c="dimmed">
            namespaces {describeScope(p.namespaces)} · environments {describeScope(p.environments)} · {p.write ? "can edit flags" : "read only"}
            {p.approval_envs.length > 0 && ` · approval needed for ${describeScope(p.approval_envs)}`}
          </Text>
        </Group>
      </div>

      {nPending > 0 && (
        <Alert color="yellow" variant="light" radius="lg" icon={<IconChecklist size={20} />} title={`${nPending} promotion${nPending > 1 ? "s" : ""} waiting for approval`}>
          <Group justify="space-between">
            <Text size="sm">Someone is waiting on a decision before their change reaches a protected environment.</Text>
            <Button component={Link} to="/approvals" size="xs" color="yellow" variant="filled" rightSection={<IconArrowRight size={14} />}>
              Review
            </Button>
          </Group>
        </Alert>
      )}

      <SimpleGrid cols={{ base: 1, sm: 3 }}>
        <Stat label={`Flags in ${ns}`} value={flags.data?.length ?? "–"} to="/flags" icon={IconFlag} color="brand" />
        <Stat label="Pending approvals" value={pending.data ? nPending : "–"} to="/approvals" icon={IconChecklist} color="yellow" />
        <Stat label="Your passkeys" value={user?.passkeys ?? 0} to="/account" icon={IconFingerprint} color="teal" />
      </SimpleGrid>

      <div>
        <Title order={4} mb="sm">
          Quick actions
        </Title>
        <SimpleGrid cols={{ base: 1, sm: 2, lg: 4 }}>
          <Quick to="/flags" icon={IconPlus} title="Create a flag" text={canWrite ? "Boolean or A/B/n, in seconds." : "Browse flags in this namespace."} />
          <Quick to="/flags" icon={IconGitMerge} title="Promote a config" text="Move a tested config up an environment." />
          <Quick to="/keys" icon={IconKey} title="Make an API key" text="For services that evaluate flags." />
          <Quick to="/audit" icon={IconHistory} title="See what changed" text="Who changed what, and when." />
        </SimpleGrid>
      </div>

      <Card padding="lg">
        <Group justify="space-between" mb="md">
          <Title order={4}>Recent activity</Title>
          <Button component={Link} to="/audit" variant="subtle" size="compact-sm" rightSection={<IconArrowRight size={14} />}>
            View all
          </Button>
        </Group>
        {audit.isLoading ? (
          <Stack>
            <Skeleton h={18} />
            <Skeleton h={18} w="80%" />
            <Skeleton h={18} w="65%" />
          </Stack>
        ) : audit.isError ? (
          <Text size="sm" c="dimmed">
            Activity for this namespace isn't available to you.
          </Text>
        ) : audit.data?.length === 0 ? (
          <EmptyState icon={IconHistory} title="Nothing yet" text="Changes to flags, users and keys will show up here as they happen." />
        ) : (
          <Timeline active={-1} bulletSize={14} lineWidth={2}>
            {(audit.data ?? []).map((a) => (
              <Timeline.Item key={a.id} color={tone(a.action)} title={<Text size="sm" fw={600}>{a.action.replace(/[:_]/g, " ")}</Text>}>
                <Text size="xs" c="dimmed">
                  {a.actor}
                  {[a.namespace, a.flag, a.env].filter(Boolean).length > 0 && ` · ${[a.namespace, a.flag, a.env].filter(Boolean).join(" / ")}`}
                  {" · "}
                  {ago(a.ts)}
                </Text>
              </Timeline.Item>
            ))}
          </Timeline>
        )}
      </Card>
    </Stack>
  );
}
