import { Badge, Button, Card, Group, Progress, SimpleGrid, Skeleton, Stack, Text, ThemeIcon, Timeline, Title, Tooltip, UnstyledButton } from "@mantine/core";
import { IconArrowRight, IconChecklist, IconFlag, IconGitMerge, IconHistory, IconPlus } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { get } from "../api";
import { useAuth } from "../auth";
import { FlagIcon } from "../components/FlagIcon";
import { Stat, num } from "../components/charts";
import { ApprovalRoute, EmptyState, EnvDot, ago } from "../components/ui";
import { useApprovals, useEnvironments, useFlags } from "../hooks";
import { useNs } from "../ns";
import type { AuditEntry, Stats } from "../types";
import { covers, describeScope } from "../util";

const hello = () => {
  const h = new Date().getHours();
  return h < 5 ? "Burning the midnight oil" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
};

const tone = (a: string) => (a.startsWith("flag.delete") || a.includes("reject") ? "red" : a.includes("rollback") ? "orange" : a.includes("approv") ? "teal" : a.startsWith("user") || a.startsWith("key") ? "grape" : a.includes("promot") ? "orange" : "brand");

/** A titled card with a "view all" link, the building block of the page. */
function Panel({ title, to, link = "View all", children }: { title: string; to?: string; link?: string; children: React.ReactNode }) {
  return (
    <Card padding="lg" h="100%">
      <Group justify="space-between" mb="md">
        <Title order={5}>{title}</Title>
        {to && (
          <Button component={Link} to={to} variant="subtle" size="compact-sm" rightSection={<IconArrowRight size={14} />}>
            {link}
          </Button>
        )}
      </Group>
      {children}
    </Card>
  );
}

export default function Overview() {
  const { user, isAdmin } = useAuth();
  const { ns } = useNs();
  const flags = useFlags(ns);
  const envs = useEnvironments();
  const pending = useApprovals("pending", 30_000);
  const since = new Date(Math.floor(Date.now() / 60e3) * 60e3 - 24 * 3600e3).toISOString();
  // evaluations need access-log rights; the tile simply stays empty without them
  const stats = useQuery({ queryKey: ["analytics", "overview", ns], queryFn: () => get<Stats>(`/v1/analytics?namespace=${ns}&since=${since}&bucket=hour&exclude_test=true`), retry: false, refetchInterval: 60_000 });
  const audit = useQuery({
    queryKey: ["audit", "overview", isAdmin ? "*" : ns],
    queryFn: () => get<AuditEntry[]>(`/v1/audit?limit=8${isAdmin ? "" : `&namespace=${ns}`}`),
    retry: false,
  });
  const p = user!.permissions;
  const canWrite = p.write && covers(p.namespaces, ns);
  const list = flags.data ?? [];
  const envList = envs.data ?? [];
  const queue = pending.data ?? [];
  // per environment: how many of the flags that have a config there are on
  const rollout = envList.map((e) => {
    const configured = list.filter((f) => f.states?.[e]);
    return { env: e, on: configured.filter((f) => f.states![e].enabled).length, total: configured.length };
  });
  const unconfigured = list.filter((f) => envList.length > 0 && envList.every((e) => !f_has(f, e)));
  const k = stats.data?.kpis;
  return (
    <Stack gap="lg">
      <Group justify="space-between" align="flex-end" wrap="wrap">
        <div>
          <Title order={1} style={{ letterSpacing: "-0.03em" }}>
            {hello()}, <span className="ab-gradient-text">{user?.name || user?.username}</span>
          </Title>
          <Group gap="xs" mt={6}>
            <Badge variant="light">{user?.role.replace("_", " ")}</Badge>
            <Text size="sm" c="dimmed">
              {ns} · environments {describeScope(p.environments)} · {p.write ? "can edit flags" : "read only"}
              {p.approval_envs.length > 0 && ` · approval needed for ${describeScope(p.approval_envs)}`}
            </Text>
          </Group>
        </div>
        <Group gap="xs">
          <Button component={Link} to="/flags" variant="default" leftSection={<IconGitMerge size={16} />}>
            Promote
          </Button>
          <Button component={Link} to="/flags" leftSection={<IconPlus size={16} />} disabled={!canWrite}>
            Create flag
          </Button>
        </Group>
      </Group>

      <SimpleGrid cols={{ base: 1, xs: 2, lg: 4 }}>
        <UnstyledButton component={Link} to="/flags" display="block">
          <Card padding="md" className="ab-lift" h="100%">
            <Text size="xs" c="dimmed" tt="uppercase" fw={700} style={{ letterSpacing: "0.06em" }}>
              Flags in {ns}
            </Text>
            <Text fz={28} fw={700} lh={1.2}>
              {flags.data ? num(list.length) : "–"}
            </Text>
            <Text size="xs" c="dimmed">
              {unconfigured.length > 0 ? `${unconfigured.length} not configured anywhere yet` : "all configured"}
            </Text>
          </Card>
        </UnstyledButton>
        {k ? <Stat label="Evaluations, 24h" value={k.served} previous={stats.data?.previous?.calls} hint={`${num(k.subjects)} subjects`} /> : <PlaceholderStat label="Evaluations, 24h" loading={stats.isLoading} />}
        {k ? <Stat label="Failed calls, 24h" value={k.failed} previous={stats.data?.previous?.failed} goodWhen="down" hint={`${num(k.calls)} calls in all`} /> : <PlaceholderStat label="Failed calls, 24h" loading={stats.isLoading} />}
        <UnstyledButton component={Link} to="/approvals" display="block">
          <Card padding="md" className="ab-lift" h="100%">
            <Text size="xs" c="dimmed" tt="uppercase" fw={700} style={{ letterSpacing: "0.06em" }}>
              Awaiting approval
            </Text>
            <Text fz={28} fw={700} lh={1.2} c={queue.length ? "yellow.8" : undefined}>
              {pending.data ? queue.length : "–"}
            </Text>
            <Text size="xs" c="dimmed">
              {queue.length ? "promotions and rollbacks" : "nothing waiting"}
            </Text>
          </Card>
        </UnstyledButton>
      </SimpleGrid>

      <SimpleGrid cols={{ base: 1, lg: 3 }} style={{ alignItems: "stretch" }}>
        <Stack gap="lg" className="ab-overview-main">
          <Panel title="Rollout by environment" to="/flags" link="Flags">
            {flags.isLoading || envs.isLoading ? (
              <Stack>
                <Skeleton h={18} />
                <Skeleton h={18} w="80%" />
              </Stack>
            ) : envList.length === 0 ? (
              <Text size="sm" c="dimmed">
                No environments are visible to you yet.
              </Text>
            ) : (
              <Stack gap="md">
                {rollout.map((r) => (
                  <div key={r.env}>
                    <Group justify="space-between" mb={4}>
                      <Group gap={8}>
                        <EnvDot name={r.env} />
                        <Text size="sm" fw={600}>
                          {r.env}
                        </Text>
                      </Group>
                      <Text size="xs" c="dimmed">
                        {r.on} on · {r.total - r.on} off · {list.length - r.total} not set
                      </Text>
                    </Group>
                    <Tooltip label={`${r.on} of ${list.length} flags are on in ${r.env}`}>
                      <Progress value={list.length ? (100 * r.on) / list.length : 0} size="md" radius="xl" color="teal" />
                    </Tooltip>
                  </div>
                ))}
              </Stack>
            )}
          </Panel>

          <Panel title="Flags" to="/flags">
            {flags.isLoading ? (
              <Skeleton h={18} />
            ) : list.length === 0 ? (
              <EmptyState icon={IconFlag} title="No flags yet" text={canWrite ? "Create the first flag in this namespace." : "Nothing has been created in this namespace."} />
            ) : (
              <Stack gap={4}>
                {list.slice(0, 7).map((f) => (
                  <UnstyledButton key={f.key} component={Link} to={`/flags/${f.namespace}/${f.key}`} className="ab-row-link" py={6}>
                    <Group justify="space-between" wrap="nowrap">
                      <Group gap="sm" wrap="nowrap" miw={0}>
                        <FlagIcon icon={f.icon} kind={f.kind} size={18} />
                        <Text size="sm" fw={600} truncate>
                          {f.key}
                        </Text>
                        {f.tags.slice(0, 2).map((t) => (
                          <Badge key={t} size="xs" variant="light" color="gray" tt="none">
                            {t}
                          </Badge>
                        ))}
                      </Group>
                      <Group gap={10} wrap="nowrap">
                        {envList.map((e) => (
                          <Tooltip key={e} label={`${e}: ${f.states?.[e] ? (f.states[e].enabled ? "on" : "off") : "not set"}`}>
                            <span className="ab-state" data-state={f.states?.[e] ? (f.states[e].enabled ? "on" : "off") : "unset"} data-size="sm">
                              <span className="ab-state-dot" aria-hidden />
                              <Text span size="xs">
                                {e}
                              </Text>
                            </span>
                          </Tooltip>
                        ))}
                      </Group>
                    </Group>
                  </UnstyledButton>
                ))}
              </Stack>
            )}
          </Panel>
        </Stack>

        <Stack gap="lg">
          {queue.length > 0 && (
            <Panel title="Needs a decision" to="/approvals" link="Review">
              <Stack gap="sm">
                {queue.slice(0, 4).map((a) => (
                  <UnstyledButton key={a.id} component={Link} to="/approvals">
                    <Group wrap="nowrap" align="flex-start">
                      <ThemeIcon variant="light" color="yellow" radius="md" size={30}>
                        <IconChecklist size={16} />
                      </ThemeIcon>
                      <div style={{ minWidth: 0 }}>
                        <Text size="sm" fw={600} truncate>
                          {a.changes.map((c) => c.flag).join(", ")}
                        </Text>
                        <Text size="xs" c="dimmed">
                          <ApprovalRoute a={a} /> · {a.requested_by} · {ago(a.created_at)}
                        </Text>
                      </div>
                    </Group>
                  </UnstyledButton>
                ))}
              </Stack>
            </Panel>
          )}
          <Panel title="Recent activity" to="/audit">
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
              <Timeline active={-1} bulletSize={12} lineWidth={2}>
                {(audit.data ?? []).map((a) => (
                  <Timeline.Item key={a.id} color={tone(a.action)} title={<Text size="sm" fw={600}>{a.action.replace(/[:_]/g, " ")}</Text>}>
                    <Text size="xs" c="dimmed">
                      {a.actor}
                      {[a.flag, a.env].filter(Boolean).length > 0 && ` · ${[a.flag, a.env].filter(Boolean).join(" / ")}`}
                      {" · "}
                      {ago(a.ts)}
                    </Text>
                  </Timeline.Item>
                ))}
              </Timeline>
            )}
          </Panel>
        </Stack>
      </SimpleGrid>
    </Stack>
  );
}

const f_has = (f: { states?: Record<string, unknown> }, e: string) => !!f.states?.[e];

function PlaceholderStat({ label, loading }: { label: string; loading: boolean }) {
  return (
    <Card padding="md">
      <Text size="xs" c="dimmed" tt="uppercase" fw={700} style={{ letterSpacing: "0.06em" }}>
        {label}
      </Text>
      <Text fz={28} fw={700} lh={1.2}>
        –
      </Text>
      <Text size="xs" c="dimmed">
        {loading ? "loading…" : "not available to you"}
      </Text>
    </Card>
  );
}
