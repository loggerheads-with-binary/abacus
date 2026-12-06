import { Alert, Badge, Card, Code, Group, Select, SimpleGrid, Stack, Switch, Table, Text } from "@mantine/core";
import { Tabs } from "../components/kit/Tabs";
import { IconChartBar, IconFlagOff, IconKey } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { get } from "../api";
import { EmptyState, PageHeader, ago } from "../components/ui";
import { variantColor } from "../components/Split";
import { useEnvironments, useFlags } from "../hooks";
import { useNs } from "../ns";
import type { ApiKey, KeyUsageRow, Stats, UnknownFlagRow } from "../types";
import { fmtTime } from "../util";

const RANGES: Record<string, { label: string; ms: number; bucket: "hour" | "day" }> = {
  "1h": { label: "Last hour", ms: 3600e3, bucket: "hour" },
  "24h": { label: "Last 24 hours", ms: 86400e3, bucket: "hour" },
  "7d": { label: "Last 7 days", ms: 7 * 86400e3, bucket: "day" },
  "30d": { label: "Last 30 days", ms: 30 * 86400e3, bucket: "day" },
};
const qs = (o: Record<string, string | boolean | null | undefined>) => {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(o)) if (v !== undefined && v !== null && v !== "") p.set(k, String(v));
  return p.toString();
};

function Breakdown({ title, rows }: { title: string; rows: { key: string | null; count: number }[] }) {
  const max = Math.max(1, ...rows.map((r) => r.count));
  return (
    <Card>
      <Text fw={600} mb="xs">{title}</Text>
      {rows.length === 0 && <Text size="sm" c="dimmed">No data</Text>}
      <Stack gap={6}>
        {rows.map((r) => (
          <div key={r.key ?? "none"}>
            <Group justify="space-between" gap="xs" wrap="nowrap">
              <Text size="xs" truncate>{r.key ?? "(none)"}</Text>
              <Text size="xs" ff="monospace">{r.count.toLocaleString()}</Text>
            </Group>
            <div style={{ height: 4, borderRadius: 2, background: "var(--mantine-color-blue-5)", width: `${(100 * r.count) / max}%` }} />
          </div>
        ))}
      </Stack>
    </Card>
  );
}

function Series({ stats }: { stats: Stats }) {
  const variants = stats.by_variant.map((v) => v.key ?? "");
  const times = [...new Set(stats.series.map((s) => s.t))];
  const count = (t: string, v: string) => stats.series.find((s) => s.t === t && s.variant === v)?.count ?? 0;
  const max = Math.max(1, ...times.map((t) => variants.reduce((a, v) => a + count(t, v), 0)));
  return (
    <Card>
      <Group justify="space-between" mb="xs">
        <Text fw={600}>Evaluations over time</Text>
        <Group gap="xs">
          {variants.map((v) => (
            <Badge key={v} variant="light" tt="none" color={variantColor(variants, v)}>{v}</Badge>
          ))}
        </Group>
      </Group>
      <div style={{ display: "flex", alignItems: "flex-end", gap: 2, height: 140, overflowX: "auto" }}>
        {times.map((t) => (
          <div key={t} title={`${t}: ${variants.map((v) => `${v} ${count(t, v)}`).join(", ")}`} style={{ flex: "1 0 8px", maxWidth: 40, display: "flex", flexDirection: "column-reverse", height: "100%", justifyContent: "flex-start" }}>
            {variants.map((v) => (
              <div key={v} style={{ height: `${(100 * count(t, v)) / max}%`, background: `var(--mantine-color-${variantColor(variants, v)}-5)` }} />
            ))}
          </div>
        ))}
      </div>
    </Card>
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
  const since = new Date(Math.floor(Date.now() / 60e3) * 60e3 - r.ms).toISOString();

  const stats = useQuery({
    queryKey: ["analytics", ns, env, flag, range, noTest],
    queryFn: () => get<Stats>(`/v1/analytics?${qs({ namespace: ns, env, flag, since, bucket: r.bucket, exclude_test: noTest })}`),
    refetchInterval: 30_000,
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
  return (
    <Stack>
      <PageHeader title="Analytics" description="How your flags are being evaluated, and who is asking for flags that do not exist." />
      <Group align="flex-end" wrap="wrap">
        <Select label="Namespace" w={170} allowDeselect={false} data={namespaces} value={ns} onChange={(v) => { if (v) { setNs(v); setFlag(null); } }} />
        <Select label="Environment" w={160} clearable placeholder="All" data={envs.data ?? []} value={env} onChange={setEnv} />
        <Select label="Flag" w={200} clearable searchable placeholder="All" data={(flags.data ?? []).map((f) => f.key)} value={flag} onChange={setFlag} />
        <Select label="Period" w={160} allowDeselect={false} data={Object.entries(RANGES).map(([value, x]) => ({ value, label: x.label }))} value={range} onChange={(v) => v && setRange(v)} />
        <Switch label="Hide test calls" checked={noTest} onChange={(e) => setNoTest(e.currentTarget.checked)} mb={6} />
      </Group>
      <Tabs defaultValue="overview" keepMounted={false}>
        <Tabs.List mb="md">
          <Tabs.Tab value="overview" leftSection={<IconChartBar size={14} />}>Evaluations</Tabs.Tab>
          <Tabs.Tab value="unknown" leftSection={<IconFlagOff size={14} />} rightSection={unknown.data?.length ? <Badge size="xs" color="red">{unknown.data.length}</Badge> : undefined}>
            Unknown flags
          </Tabs.Tab>
          <Tabs.Tab value="keys" leftSection={<IconKey size={14} />}>API keys</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="overview">
          {stats.isError && <Alert color="red">{stats.error.message}</Alert>}
          {s && s.total === 0 && <EmptyState icon={IconChartBar} title="No evaluations in this period" text="Calls to /v1/evaluate show up here." />}
          {s && s.total > 0 && (
            <Stack>
              <Card>
                <Text size="xs" c="dimmed">Evaluations</Text>
                <Text fz={28} fw={700}>{s.total.toLocaleString()}</Text>
              </Card>
              <Series stats={s} />
              <SimpleGrid cols={{ base: 1, md: 2, xl: 3 }}>
                <Breakdown title="By variant" rows={s.by_variant} />
                <Breakdown title="By reason" rows={s.by_reason} />
                <Breakdown title="By flag" rows={s.by_flag} />
                <Breakdown title="By environment" rows={s.by_env} />
                <Breakdown title="By API key" rows={s.by_key} />
                <Breakdown title="By country" rows={s.by_country} />
                <Breakdown title="By region" rows={s.by_region} />
                <Breakdown title="By plan" rows={s.by_plan} />
                <Breakdown title="By key / client name" rows={s.by_client} />
              </SimpleGrid>
            </Stack>
          )}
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
