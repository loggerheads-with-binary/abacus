import { Alert, Badge, Card, Code, Group, Select, SimpleGrid, Stack, Switch, Table, Text, ThemeIcon } from "@mantine/core";
import { Tabs } from "../components/kit/Tabs";
import { IconAlertTriangle, IconBulb, IconChartBar, IconCircleCheck, IconEdit, IconFlagOff, IconKey, IconTargetArrow, IconWorld } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { get } from "../api";
import { ChartCard, Donut, Heatmap, Ranking, Stat, StackedColumns, VariantSplits, buckets, num, pct, seriesColor, toMatrix } from "../components/charts";
import { variantColor } from "../components/Split";
import { EmptyState, PageHeader, ago } from "../components/ui";
import { useEnvironments, useFlags } from "../hooks";
import { useNs } from "../ns";
import type { ApiKey, ChangeActivity, KeyUsageRow, Stats, UnknownFlagRow } from "../types";
import { fmtTime } from "../util";
import { insights } from "./analytics/insights";

const RANGES: Record<string, { label: string; ms: number; bucket: "hour" | "day" }> = {
  "1h": { label: "Last hour", ms: 3600e3, bucket: "hour" },
  "24h": { label: "Last 24 hours", ms: 86400e3, bucket: "hour" },
  "7d": { label: "Last 7 days", ms: 7 * 86400e3, bucket: "day" },
  "30d": { label: "Last 30 days", ms: 30 * 86400e3, bucket: "day" },
  "90d": { label: "Last 90 days", ms: 90 * 86400e3, bucket: "day" },
};
/** What the `reason` on an evaluation means, in words. */
const REASONS: Record<string, string> = {
  static: "The environment serves one fixed variant.",
  percentage: "A fixed percentage split picked the variant.",
  phased: "A rollout whose split changes over time picked it.",
  before_first_phase: "A phased rollout has not started yet, so the off variant was served.",
  rotation: "The subject's n-th attempt in its own stable order.",
  rotation_exhausted: "More attempts than variants; the rotation's fallback applied.",
  scheduled: "A timed switch picked the variant.",
  window: "Inside the daily time window.",
  window_off: "Outside the daily time window.",
  override: "A per-subject override.",
  disabled: "The flag is turned off in that environment.",
  rule: "A targeting rule served one fixed variant.",
  rule_percentage: "A targeting rule split its subjects by percentage.",
  rule_strategy: "A targeting rule ran its own strategy.",
};
const qs = (o: Record<string, string | boolean | null | undefined>) => {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(o)) if (v !== undefined && v !== null && v !== "") p.set(k, String(v));
  return p.toString();
};

function Insights({ stats, period }: { stats: Stats; period: string }) {
  const list = insights(stats, period);
  if (!list.length) return null;
  const icon = { good: IconCircleCheck, info: IconBulb, warn: IconAlertTriangle } as const;
  const color = { good: "teal", info: "blue", warn: "orange" } as const;
  return (
    <ChartCard title="What stands out" hint={`Read from the ${period}. Times are UTC.`}>
      <Stack gap={8}>
        {list.map((i, n) => {
          const I = icon[i.tone];
          return (
            <Group key={n} gap="xs" wrap="nowrap" align="flex-start">
              <ThemeIcon variant="light" size="sm" color={color[i.tone]} radius="xl" mt={1}>
                <I size={12} />
              </ThemeIcon>
              <Text size="sm">{i.text}</Text>
            </Group>
          );
        })}
      </Stack>
    </ChartCard>
  );
}

function Overview({ s, since, bucket, variants, period }: { s: Stats; since: Date; bucket: "hour" | "day"; variants: string[]; period: string }) {
  const times = useMemo(() => buckets(since, new Date(), bucket), [since, bucket]);
  const k = s.kpis;
  const prev = s.previous;
  const errRate = k.calls ? (100 * k.failed) / k.calls : 0;
  const colorOf = (v: string) => variantColor(variants, v);
  return (
    <Stack>
      <SimpleGrid cols={{ base: 2, md: 3, xl: 6 }}>
        <Stat label="Calls" value={k.calls} previous={prev?.calls} hint={`${num(k.served)} served`} />
        <Stat label="Subjects" value={k.subjects} previous={prev?.subjects} hint={k.subjects ? "distinct ids" : "not logged, or none sent"} />
        <Stat label="Failed" value={k.failed} previous={prev?.failed} goodWhen="down" hint={`${errRate.toFixed(errRate && errRate < 10 ? 1 : 0)}% of calls`} />
        <Stat label="Flags" value={k.flags} goodWhen="none" hint="evaluated" />
        <Stat label="API keys" value={k.keys} goodWhen="none" hint={`${num(k.clients)} client names`} />
        <Stat label="Countries" value={k.countries} goodWhen="none" hint={`${num(k.ips)} addresses`} />
      </SimpleGrid>
      <Insights stats={s} period={period} />
      <ChartCard title="Evaluations over time" hint="Served calls, stacked by the variant they got." right={<Group gap="xs">{variants.map((v) => <Badge key={v} variant="light" tt="none" color={colorOf(v)}>{v}</Badge>)}</Group>}>
        <StackedColumns times={times} keys={variants} data={toMatrix(s.series.map((r) => ({ t: r.t, count: r.count, key: r.variant })))} bucket={bucket} colorOf={colorOf} />
      </ChartCard>
      {k.failed > 0 && (
        <ChartCard title="Failed calls over time" hint="Unknown flags and wrong kinds: authorized callers that got an error.">
          <StackedColumns times={times} keys={["count"]} data={toMatrix(s.failed_series)} bucket={bucket} colorOf={() => "red"} height={110} />
        </ChartCard>
      )}
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <ChartCard title="Variants served">
          <Donut items={s.by_variant} colorOf={colorOf} />
        </ChartCard>
        <ChartCard title="Outcomes" hint="Every call, including the ones that got an error.">
          <Donut items={s.by_outcome} colorOf={(key) => (key === "ok" ? "teal" : "red")} />
        </ChartCard>
      </SimpleGrid>
    </Stack>
  );
}

function Results({ s, variants }: { s: Stats; variants: string[] }) {
  const total = s.total;
  return (
    <Stack>
      <Text size="sm" c="dimmed">
        How the variants came out, for every group of callers. Each bar adds up to 100% of that group's served calls. Compare them with the splits you configured to see whether a rollout is landing as planned.
      </Text>
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <ChartCard title="By flag" hint="Top 20 flags by calls">
          <VariantSplits rows={s.flag_variants} variants={variants} />
        </ChartCard>
        <ChartCard title="By environment">
          <VariantSplits rows={s.env_variants} variants={variants} />
        </ChartCard>
        <ChartCard title="By plan" hint="Only calls that sent a plan">
          <VariantSplits rows={s.plan_variants} variants={variants} empty="No call sent a plan." />
        </ChartCard>
        <ChartCard title="By country" hint="Top 10 countries; only calls that sent one">
          <VariantSplits rows={s.country_variants} variants={variants} empty="No call sent a country." />
        </ChartCard>
        <ChartCard title="By region" hint="Registered aliases are shown as the canonical region.">
          <VariantSplits rows={s.region_variants} variants={variants} empty="No call sent a region." />
        </ChartCard>
        <ChartCard title="Why each variant was served" hint="The reason recorded with each evaluation">
          <Table verticalSpacing={4}>
            <Table.Tbody>
              {s.by_reason.map((r) => (
                <Table.Tr key={r.key}>
                  <Table.Td>
                    <Code>{r.key}</Code>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed">
                      {REASONS[r.key ?? ""] ?? ""}
                    </Text>
                  </Table.Td>
                  <Table.Td ta="right">
                    <Text size="xs" ff="monospace">
                      {num(r.count)} · {pct(r.count, total, 1)}
                    </Text>
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </ChartCard>
      </SimpleGrid>
      <ChartCard title="Config versions served" hint="Which version of each flag's config answered. A version that keeps appearing after a change means a stale cache or an old service.">
        <Ranking rows={s.by_version} color="grape" />
      </ChartCard>
    </Stack>
  );
}

function Audience({ s }: { s: Stats }) {
  const located = s.by_continent.filter((c) => c.key !== "unknown");
  return (
    <Stack>
      <Text size="sm" c="dimmed">
        Where calls come from, as far as callers say. Country, region and plan are only known when your service sends them with the evaluation.
      </Text>
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <ChartCard title="Continents" hint="Countries rolled up with the built-in country groups">
          <Donut items={s.by_continent.map((c) => ({ ...c, key: c.key === "unknown" ? "no country" : c.key }))} empty="No call sent a country." colorOf={(_, i) => seriesColor(i)} />
          {!located.length && s.total > 0 && (
            <Text size="xs" c="dimmed" mt="xs">
              Send `country` with evaluations to see this.
            </Text>
          )}
        </ChartCard>
        <ChartCard title="Plans">
          <Donut items={s.by_plan.map((c) => ({ ...c, key: c.key ?? "no plan" }))} empty="No data" colorOf={(_, i) => seriesColor(i + 3)} />
        </ChartCard>
        <ChartCard title="Countries" hint="Top 50">
          <Ranking rows={s.by_country} color="teal" nullLabel="no country sent" total={s.total} />
        </ChartCard>
        <ChartCard title="Regions" hint="Aliases are counted under the canonical region.">
          <Ranking rows={s.by_region} color="cyan" nullLabel="no region sent" total={s.total} />
        </ChartCard>
      </SimpleGrid>
    </Stack>
  );
}

function Usage({ s }: { s: Stats }) {
  return (
    <Stack>
      <ChartCard title="When calls arrive" hint="Weekday and hour of day, UTC. Darker means more calls.">
        <Heatmap cells={s.heatmap} />
      </ChartCard>
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <ChartCard title="Flags" hint="Top 20 by calls">
          <Ranking rows={s.by_flag} color="blue" total={s.total} />
        </ChartCard>
        <ChartCard title="Environments">
          <Ranking rows={s.by_env} color="violet" total={s.total} />
        </ChartCard>
        <ChartCard title="API keys">
          <Ranking rows={s.by_key} color="orange" nullLabel="dashboard (no key)" total={s.total} />
        </ChartCard>
        <ChartCard title="Clients" hint="Key and X-Client-Name header">
          <Ranking rows={s.by_client} color="pink" total={s.total} />
        </ChartCard>
        <ChartCard title="Source addresses" hint="As seen by the server; see ABACUS_TRUSTED_PROXY_HOPS behind a proxy.">
          <Ranking rows={s.by_ip} color="gray" nullLabel="unknown" total={s.total} />
        </ChartCard>
        <ChartCard title="Attempts" hint="Calls that sent an attempt number, used by rotation strategies">
          <Ranking rows={s.by_attempt.filter((a) => a.key !== null)} color="lime" total={s.total} />
        </ChartCard>
      </SimpleGrid>
    </Stack>
  );
}

function Changes({ c, since, bucket }: { c: ChangeActivity; since: Date; bucket: "hour" | "day" }) {
  const times = useMemo(() => buckets(since, new Date(), bucket), [since, bucket]);
  if (!c.total) return <EmptyState icon={IconEdit} title="No changes in this period" text="Edits, promotions, approvals and user changes in this namespace show up here." />;
  return (
    <Stack>
      <ChartCard title={`${num(c.total)} changes over time`} hint="From the audit log. Who changed what, rather than who asked for what.">
        <StackedColumns times={times} keys={["count"]} data={toMatrix(c.series)} bucket={bucket} colorOf={() => "grape"} height={140} />
      </ChartCard>
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <ChartCard title="By kind of change">
          <Ranking rows={c.by_action} color="grape" total={c.total} />
        </ChartCard>
        <ChartCard title="By person or key">
          <Ranking rows={c.by_actor} color="blue" total={c.total} />
        </ChartCard>
        <ChartCard title="Most changed flags">
          <Ranking rows={c.by_flag.filter((f) => f.key)} color="teal" total={c.total} />
        </ChartCard>
        <ChartCard title="By environment">
          <Ranking rows={c.by_env.filter((f) => f.key)} color="violet" total={c.total} />
        </ChartCard>
      </SimpleGrid>
    </Stack>
  );
}

export default function Analytics() {
  const { ns, namespaces, setNs } = useNs();
  const [env, setEnv] = useState<string | null>(null);
  const [flag, setFlag] = useState<string | null>(null);
  const [range, setRange] = useState("24h");
  const [noTest, setNoTest] = useState(true);
  const envs = useEnvironments();
  const flags = useFlags(ns);
  const r = RANGES[range];
  const sinceMs = Math.floor(Date.now() / 60e3) * 60e3 - r.ms;
  const since = new Date(sinceMs).toISOString();
  const stats = useQuery({
    queryKey: ["analytics", ns, env, flag, range, noTest],
    queryFn: () => get<Stats>(`/v1/analytics?${qs({ namespace: ns, env, flag, since, bucket: r.bucket, exclude_test: noTest })}`),
    refetchInterval: 30_000,
  });
  const changes = useQuery({
    queryKey: ["analytics-changes", ns, env, flag, range],
    queryFn: () => get<ChangeActivity>(`/v1/analytics/changes?${qs({ namespace: ns, env, flag, since, bucket: r.bucket })}`),
    refetchInterval: 60_000,
  });
  const unknown = useQuery({
    queryKey: ["unknown-flags", ns, env, range],
    queryFn: () => get<UnknownFlagRow[]>(`/v1/access-log/unknown-flags?${qs({ namespace: ns, env, since })}`),
    refetchInterval: 30_000,
  });
  const usage = useQuery({
    queryKey: ["key-usage", ns, env, flag, range, noTest],
    queryFn: () => get<KeyUsageRow[]>(`/v1/analytics/keys?${qs({ namespace: ns, env, flag, since, exclude_test: noTest })}`),
    refetchInterval: 30_000,
  });
  const keys = useQuery({ queryKey: ["keys", "all"], queryFn: () => get<ApiKey[]>("/v1/keys?status=all") });
  const keyByName = new Map((keys.data ?? []).map((k) => [k.name, k]));
  const usedNames = new Set((usage.data ?? []).map((u) => u.key_name));
  const idle = (keys.data ?? []).filter((k) => !k.revoked && !k.expired && !usedNames.has(k.name));
  const s = stats.data;
  // sorted, so a variant keeps its colour from one refresh to the next
  const variants = (s?.by_variant ?? []).map((v) => v.key ?? "").sort();
  const period = r.label.toLowerCase();
  const sinceDate = new Date(sinceMs);
  return (
    <Stack>
      <PageHeader title="Analytics" description="Who evaluates your flags, what they get, where from and when, what changed, and who is asking for flags that do not exist." />
      <Group align="flex-end" wrap="wrap">
        <Select label="Namespace" w={170} allowDeselect={false} data={namespaces} value={ns} onChange={(v) => { if (v) { setNs(v); setFlag(null); } }} />
        <Select label="Environment" w={160} clearable placeholder="All" data={envs.data ?? []} value={env} onChange={setEnv} />
        <Select label="Flag" w={200} clearable searchable placeholder="All" data={(flags.data ?? []).map((f) => f.key)} value={flag} onChange={setFlag} />
        <Select label="Period" w={160} allowDeselect={false} data={Object.entries(RANGES).map(([value, x]) => ({ value, label: x.label }))} value={range} onChange={(v) => v && setRange(v)} />
        <Switch label="Hide test calls" checked={noTest} onChange={(e) => setNoTest(e.currentTarget.checked)} mb={6} />
      </Group>
      {stats.isError && <Alert color="red">{stats.error.message}</Alert>}
      <Tabs defaultValue="overview" keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="overview" leftSection={<IconChartBar size={14} />}>Overview</Tabs.Tab>
          <Tabs.Tab value="results" leftSection={<IconTargetArrow size={14} />}>Results</Tabs.Tab>
          <Tabs.Tab value="audience" leftSection={<IconWorld size={14} />}>Audience</Tabs.Tab>
          <Tabs.Tab value="usage" leftSection={<IconChartBar size={14} />}>Usage</Tabs.Tab>
          <Tabs.Tab value="changes" leftSection={<IconEdit size={14} />}>Changes</Tabs.Tab>
          <Tabs.Tab value="keys" leftSection={<IconKey size={14} />}>API keys</Tabs.Tab>
          <Tabs.Tab value="unknown" leftSection={<IconFlagOff size={14} />} rightSection={unknown.data?.length ? <Badge size="xs" color="red">{unknown.data.length}</Badge> : undefined}>
            Unknown flags
          </Tabs.Tab>
        </Tabs.List>
        {(["overview", "results", "audience", "usage"] as const).map((tab) => (
          <Tabs.Panel key={tab} value={tab}>
            {s && s.kpis.calls === 0 && <EmptyState icon={IconChartBar} title="No evaluations in this period" text="Calls to /v1/evaluate show up here." />}
            {s && s.kpis.calls > 0 && tab === "overview" && <Overview s={s} since={sinceDate} bucket={r.bucket} variants={variants} period={period} />}
            {s && s.kpis.calls > 0 && tab === "results" && <Results s={s} variants={variants} />}
            {s && s.kpis.calls > 0 && tab === "audience" && <Audience s={s} />}
            {s && s.kpis.calls > 0 && tab === "usage" && <Usage s={s} />}
          </Tabs.Panel>
        ))}
        <Tabs.Panel value="changes">
          {changes.isError && <Alert color="red">{changes.error.message}</Alert>}
          {changes.data && <Changes c={changes.data} since={sinceDate} bucket={r.bucket} />}
        </Tabs.Panel>
        <Tabs.Panel value="keys">
          <Text size="sm" c="dimmed" mb="sm">
            Evaluation calls per API key in <b>{ns}</b>. Keys minted by a generator count under the generator. Only evaluations are recorded.
          </Text>
          {usage.isError && <Alert color="red">{usage.error.message}</Alert>}
          {usage.data?.length === 0 && <EmptyState icon={IconKey} title="No API key calls in this period" text="Nothing evaluated flags with an API key." />}
          {!!usage.data?.length && (
            <Card p={0} style={{ overflowX: "auto" }}>
              <Table highlightOnHover verticalSpacing="xs" horizontalSpacing="md">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>API key</Table.Th>
                    <Table.Th>Type</Table.Th>
                    <Table.Th>Calls</Table.Th>
                    <Table.Th>Failed</Table.Th>
                    <Table.Th>IPs</Table.Th>
                    <Table.Th>Clients</Table.Th>
                    <Table.Th>Last used</Table.Th>
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {usage.data.map((u) => (
                    <Table.Tr key={u.key_name}>
                      <Table.Td fw={600}>{u.key_name}</Table.Td>
                      <Table.Td>{keyByName.get(u.key_name) ? <Badge variant="light" color="gray">{keyByName.get(u.key_name)!.kind}</Badge> : <Text span c="dimmed">deleted</Text>}</Table.Td>
                      <Table.Td>{u.calls.toLocaleString()}</Table.Td>
                      <Table.Td>{u.failed > 0 ? <Text span c="red">{u.failed.toLocaleString()}</Text> : 0}</Table.Td>
                      <Table.Td title={u.ip_list ?? ""}>{u.ips}</Table.Td>
                      <Table.Td>{u.clients}</Table.Td>
                      <Table.Td><Text size="xs" title={fmtTime(u.last_seen)}>{ago(u.last_seen)}</Text></Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Card>
          )}
          {idle.length > 0 && (
            <Text size="sm" mt="md">
              <b>No calls in this period:</b> {idle.map((k) => k.name).join(", ")}
            </Text>
          )}
        </Tabs.Panel>
        <Tabs.Panel value="unknown">
          <Text size="sm" c="dimmed" mb="sm">
            Authorized callers that asked for a flag that does not exist in <b>{ns}</b>: usually a typo, a deleted flag or a service that is ahead of its config.
          </Text>
          {unknown.isError && <Alert color="red">{unknown.error.message}</Alert>}
          {unknown.data?.length === 0 && <EmptyState icon={IconFlagOff} title="No unknown-flag requests" text="Nothing asked for a missing flag in this period." />}
          {!!unknown.data?.length && (
            <Card p={0} style={{ overflowX: "auto" }}>
              <Table highlightOnHover verticalSpacing="xs" horizontalSpacing="md">
                <Table.Thead>
                  <Table.Tr>
                    <Table.Th>Flag asked for</Table.Th>
                    <Table.Th>Env</Table.Th>
                    <Table.Th>API key</Table.Th>
                    <Table.Th>Client</Table.Th>
                    <Table.Th>IPs</Table.Th>
                    <Table.Th>Requests</Table.Th>
                    <Table.Th>Last seen</Table.Th>
                  </Table.Tr>
                </Table.Thead>
                <Table.Tbody>
                  {unknown.data.map((u) => (
                    <Table.Tr key={`${u.flag}|${u.env}|${u.key_name}|${u.client_name}`}>
                      <Table.Td><Code>{u.flag}</Code> {u.test && <Badge size="xs" variant="outline" color="gray">test</Badge>}</Table.Td>
                      <Table.Td>{u.env}</Table.Td>
                      <Table.Td>{u.key_name}</Table.Td>
                      <Table.Td>{u.client_name ?? <Text span c="dimmed">–</Text>}</Table.Td>
                      <Table.Td><Text size="xs" ff="monospace">{u.ips}</Text></Table.Td>
                      <Table.Td>{u.count.toLocaleString()}</Table.Td>
                      <Table.Td><Text size="xs" title={fmtTime(u.last_seen)}>{ago(u.last_seen)}</Text></Table.Td>
                    </Table.Tr>
                  ))}
                </Table.Tbody>
              </Table>
            </Card>
          )}
        </Tabs.Panel>
      </Tabs>
    </Stack>
  );
}
