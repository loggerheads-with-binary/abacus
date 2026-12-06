import { Alert, Badge, Button, Card, Code, Collapse, Group, Pagination, ScrollArea, SegmentedControl, Select, Stack, Switch, Table, Text, Textarea, TextInput, UnstyledButton } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconChevronDown, IconChevronUp, IconHistory, IconPlayerPlay, IconSelector } from "@tabler/icons-react";
import { keepPreviousData, useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { get, post } from "../../api";
import type { AccessPage, Flag, QueryResult } from "../../types";
import { showValue } from "../../util";
import { EmptyState, ago } from "../ui";
import { variantColor } from "../Split";

const PAGE = 25;
const RANGES: Record<string, { label: string; ms: number | null }> = {
  "1h": { label: "Last hour", ms: 3600e3 },
  "24h": { label: "Last 24 hours", ms: 86400e3 },
  "7d": { label: "Last 7 days", ms: 7 * 86400e3 },
  all: { label: "All time", ms: null },
};
const REASONS = ["disabled", "override", "static", "percentage", "phased", "rotation", "rotation_exhausted", "scheduled", "before_first_phase"];
const sinceOf = (range: string) => {
  const ms = RANGES[range].ms;
  return ms ? new Date(Date.now() - ms).toISOString() : undefined;
};
const qs = (o: Record<string, string | number | undefined | null>) => {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(o)) if (v !== undefined && v !== null && v !== "") p.set(k, String(v));
  return p.toString();
};

const EXAMPLES: { label: string; sql: string }[] = [
  { label: "Variant split", sql: "SELECT variant, COUNT(*) AS n,\n       ROUND(100.0 * COUNT(*) / SUM(COUNT(*)) OVER (), 1) AS pct\nFROM access_log\nGROUP BY variant\nORDER BY n DESC" },
  { label: "Latest 20", sql: "SELECT ts, event_id, variant, reason\nFROM access_log\nORDER BY id DESC\nLIMIT 20" },
  { label: "Per hour", sql: "SELECT strftime('%Y-%m-%d %H:00', ts) AS hour, variant, COUNT(*) AS n\nFROM access_log\nGROUP BY hour, variant\nORDER BY hour DESC" },
  { label: "Why variants were served", sql: "SELECT reason, variant, COUNT(*) AS n\nFROM access_log\nGROUP BY reason, variant\nORDER BY n DESC" },
  { label: "Subjects that got more than one variant", sql: "SELECT subject_id, COUNT(*) AS evaluations, group_concat(DISTINCT variant) AS variants\nFROM access_log\nWHERE subject_id IS NOT NULL\nGROUP BY subject_id\nHAVING COUNT(DISTINCT variant) > 1\nORDER BY evaluations DESC\nLIMIT 50" },
  { label: "Look up an event", sql: "SELECT *\nFROM access_log\nWHERE event_id = 'your-event-id'" },
];

type Sort = "ts" | "event_id" | "subject_id" | "variant" | "reason" | "version" | "actor" | "env" | "client_name" | "ip" | "country" | "region" | "plan";

function Th({ col, label, sort, order, onSort }: { col: Sort; label: string; sort: Sort; order: "asc" | "desc"; onSort: (c: Sort) => void }) {
  const active = sort === col;
  const Icon = !active ? IconSelector : order === "asc" ? IconChevronUp : IconChevronDown;
  return (
    <Table.Th>
      <UnstyledButton onClick={() => onSort(col)} style={{ font: "inherit", textTransform: "inherit", letterSpacing: "inherit", color: active ? "var(--mantine-color-text)" : undefined }}>
        <Group gap={2} wrap="nowrap">
          {label}
          <Icon size={14} opacity={active ? 1 : 0.5} />
        </Group>
      </UnstyledButton>
    </Table.Th>
  );
}

function Browse({ flag, env, range }: { flag: Flag; env: string | null; range: string }) {
  const [event, setEvent] = useState("");
  const [subject, setSubject] = useState("");
  const [variant, setVariant] = useState<string | null>(null);
  const [reason, setReason] = useState<string | null>(null);
  const [sort, setSort] = useState<Sort>("ts");
  const [order, setOrder] = useState<"asc" | "desc">("desc");
  const [page, setPage] = useState(1);
  const [live, setLive] = useState(false);
  const [dEvent] = useDebouncedValue(event.trim(), 300);
  const [dSubject] = useDebouncedValue(subject.trim(), 300);

  const q = useQuery({
    queryKey: ["access-log", flag.namespace, flag.key, env, dEvent, dSubject, variant, reason, range, sort, order, page],
    queryFn: () =>
      get<AccessPage>(
        `/v1/access-log?${qs({ namespace: flag.namespace, flag: flag.key, env, event_id: dEvent, subject_id: dSubject, variant, reason, since: sinceOf(range), sort, order, limit: PAGE, offset: (page - 1) * PAGE })}`,
      ),
    placeholderData: keepPreviousData,
    refetchInterval: live ? 4000 : false,
  });
  const onSort = (c: Sort) => {
    if (c === sort) setOrder(order === "asc" ? "desc" : "asc");
    else {
      setSort(c);
      setOrder(c === "ts" ? "desc" : "asc");
    }
    setPage(1);
  };
  const reset = <T,>(set: (v: T) => void) => (v: T) => {
    set(v);
    setPage(1);
  };
  const keys = flag.variants.map((v) => v.key);
  const filtered = !!(dEvent || dSubject || variant || reason);
  const total = q.data?.total ?? 0;

  return (
    <Stack gap="md">
      <Group align="flex-end" wrap="wrap">
        <TextInput label="Event ID" placeholder="contains…" w={200} value={event} onChange={(e) => reset(setEvent)(e.currentTarget.value)} />
        <TextInput label="Subject" placeholder="exact subject_id" w={190} value={subject} onChange={(e) => reset(setSubject)(e.currentTarget.value)} />
        <Select label="Variant" placeholder="Any" w={140} clearable data={keys} value={variant} onChange={reset(setVariant)} />
        <Select label="Reason" placeholder="Any" w={170} clearable data={REASONS} value={reason} onChange={reset(setReason)} />
        <Switch label="Live" checked={live} onChange={(e) => setLive(e.currentTarget.checked)} mb={6} />
      </Group>

      {q.isError && <Alert color="red">{q.error.message}</Alert>}
      <Card p={0} style={{ opacity: q.isPlaceholderData ? 0.6 : 1, transition: "opacity .15s" }}>
        <ScrollArea>
          <Table highlightOnHover verticalSpacing="xs" horizontalSpacing="md" miw={1300}>
            <Table.Thead>
              <Table.Tr>
                <Th col="ts" label="Time" sort={sort} order={order} onSort={onSort} />
                {!env && <Th col="env" label="Env" sort={sort} order={order} onSort={onSort} />}
                <Th col="event_id" label="Event ID" sort={sort} order={order} onSort={onSort} />
                <Th col="subject_id" label="Subject" sort={sort} order={order} onSort={onSort} />
                <Th col="variant" label="Variant" sort={sort} order={order} onSort={onSort} />
                <Table.Th>Value</Table.Th>
                <Th col="reason" label="Reason" sort={sort} order={order} onSort={onSort} />
                <Th col="country" label="Country" sort={sort} order={order} onSort={onSort} />
                <Th col="region" label="Region" sort={sort} order={order} onSort={onSort} />
                <Th col="plan" label="Plan" sort={sort} order={order} onSort={onSort} />
                <Th col="version" label="Ver" sort={sort} order={order} onSort={onSort} />
                <Th col="actor" label="Caller" sort={sort} order={order} onSort={onSort} />
                <Th col="client_name" label="Client" sort={sort} order={order} onSort={onSort} />
                <Th col="ip" label="IP" sort={sort} order={order} onSort={onSort} />
                <Table.Th>Tags</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {(q.data?.rows ?? []).map((r) => (
                <Table.Tr key={r.id}>
                  <Table.Td title={new Date(r.ts).toLocaleString()}>
                    <Text size="xs" style={{ whiteSpace: "nowrap" }}>
                      {ago(r.ts)}
                    </Text>
                  </Table.Td>
                  {!env && <Table.Td>{r.env}</Table.Td>}
                  <Table.Td>{r.event_id ? <Code>{r.event_id}</Code> : <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>{r.subject_id ? <Code>{r.subject_id}</Code> : <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>
                    <Badge variant="light" tt="none" color={variantColor(keys, r.variant)}>
                      {r.variant}
                    </Badge>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs" ff="monospace" truncate maw={140}>
                      {showValue(r.value)}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Text size="xs">{r.reason}</Text>
                  </Table.Td>
                  <Table.Td>{r.country ?? <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>{r.region ?? <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>{r.plan ?? <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>{r.version}</Table.Td>
                  <Table.Td>
                    <Text size="xs">{r.key_name ?? r.actor}</Text>
                  </Table.Td>
                  <Table.Td>{r.client_name ?? <Text span c="dimmed">–</Text>}</Table.Td>
                  <Table.Td>
                    <Text size="xs" ff="monospace">{r.ip ?? "–"}</Text>
                  </Table.Td>
                  <Table.Td>
                    <Group gap={4}>
                      {r.tags.map((t) => (
                        <Badge key={t} size="xs" variant="outline" color="gray">{t}</Badge>
                      ))}
                    </Group>
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </ScrollArea>
        {q.data?.rows.length === 0 && (
          <EmptyState
            icon={IconHistory}
            title={filtered ? "No entries match" : "Nothing evaluated yet"}
            text={filtered ? "Try fewer filters or a wider time range." : "Every call to /v1/evaluate for this flag shows up here, including the ones you make from Try it."}
          />
        )}
      </Card>
      {total > 0 && (
        <Group justify="space-between">
          <Text size="sm" c="dimmed">
            {total.toLocaleString()} {total === 1 ? "entry" : "entries"}
            {filtered ? " match" : ""}
          </Text>
          <Pagination total={Math.ceil(total / PAGE)} value={page} onChange={setPage} size="sm" />
        </Group>
      )}
    </Stack>
  );
}

function Cell({ v }: { v: unknown }) {
  if (v === null) return <Text span c="dimmed" size="xs">null</Text>;
  return <Text span size="xs" ff={typeof v === "number" ? "monospace" : undefined}>{String(v)}</Text>;
}

function Sql({ flag, env, range }: { flag: Flag; env: string | null; range: string }) {
  const [sql, setSql] = useState(EXAMPLES[0].sql);
  const [schema, setSchema] = useState(false);
  const run = useMutation({
    mutationFn: () => post<QueryResult>("/v1/access-log/query", { namespace: flag.namespace, flag: flag.key, env: env ?? undefined, since: sinceOf(range), sql }),
  });
  const r = run.data;
  return (
    <Stack gap="md">
      <Text size="sm" c="dimmed">
        Query the log with SQL. <Code>access_log</Code> is a read-only table of this flag's entries
        {env ? <> in <b>{env}</b></> : " in every environment you can read"}, newest first. Only <Code>SELECT</Code> over that table is allowed (use <Code>WITH</Code> freely).
      </Text>
      <Group gap="xs">
        {EXAMPLES.map((e) => (
          <Button key={e.label} size="compact-xs" variant="light" onClick={() => setSql(e.sql)}>
            {e.label}
          </Button>
        ))}
      </Group>
      <Textarea
        autosize
        minRows={5}
        maxRows={14}
        spellCheck={false}
        styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: 13 } }}
        value={sql}
        onChange={(e) => setSql(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && sql.trim()) run.mutate();
        }}
      />
      <Group justify="space-between">
        <Button variant="subtle" size="compact-sm" onClick={() => setSchema(!schema)}>
          {schema ? "Hide" : "Show"} columns
        </Button>
        <Group gap="sm">
          <Text size="xs" c="dimmed" visibleFrom="sm">
            ⌘/Ctrl + Enter to run
          </Text>
          <Button leftSection={<IconPlayerPlay size={16} />} loading={run.isPending} disabled={!sql.trim()} onClick={() => run.mutate()}>
            Run
          </Button>
        </Group>
      </Group>
      <Collapse in={schema}>
        <Card padding="sm">
          <Text size="xs" ff="monospace" style={{ whiteSpace: "pre-wrap" }}>
            {"id INTEGER · ts TEXT (UTC, 2026-12-03T09:30:00.123Z) · namespace · flag · env · event_id · subject_id (hashed by default)\nattempt INTEGER · variant · value (JSON text) · reason · version INTEGER · actor\noutcome · key_name · client_name · ip · tags (JSON array) · country · region · plan"}
          </Text>
        </Card>
      </Collapse>

      {run.error && (
        <Alert color="red" title="Query failed">
          {run.error.message}
        </Alert>
      )}
      {r && (
        <Stack gap="xs">
          <Group gap="xs">
            <Badge variant="light" color="gray">
              {r.rows.length}
              {r.more_rows ? "+" : ""} {r.rows.length === 1 ? "row" : "rows"}
            </Badge>
            <Text size="xs" c="dimmed">
              over {r.scanned.toLocaleString()} log {r.scanned === 1 ? "entry" : "entries"}
            </Text>
          </Group>
          {r.windowed && (
            <Alert color="yellow" variant="light">
              This flag has more than {r.scan_limit.toLocaleString()} entries, so the query only saw the newest {r.scan_limit.toLocaleString()}. Narrow the time range to look at a specific period.
            </Alert>
          )}
          {r.more_rows && (
            <Alert color="yellow" variant="light">
              Showing the first {r.row_limit.toLocaleString()} rows. Add a LIMIT or aggregate to see the rest.
            </Alert>
          )}
          {r.columns.length > 0 && (
            <Card p={0}>
              <ScrollArea mah={420}>
                <Table highlightOnHover stickyHeader verticalSpacing={6} horizontalSpacing="md">
                  <Table.Thead>
                    <Table.Tr>
                      {r.columns.map((c, i) => (
                        <Table.Th key={i}>{c}</Table.Th>
                      ))}
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {r.rows.map((row, i) => (
                      <Table.Tr key={i}>
                        {row.map((v, j) => (
                          <Table.Td key={j}>
                            <Cell v={v} />
                          </Table.Td>
                        ))}
                      </Table.Tr>
                    ))}
                  </Table.Tbody>
                </Table>
              </ScrollArea>
              {r.rows.length === 0 && (
                <Text size="sm" c="dimmed" ta="center" py="lg">
                  The query ran and returned no rows.
                </Text>
              )}
            </Card>
          )}
        </Stack>
      )}
    </Stack>
  );
}

/** Evaluation history for one flag: a sortable, filterable table, and a SQL box over the same entries. */
export function AccessLog({ flag, env }: { flag: Flag; env: string }) {
  const [mode, setMode] = useState("browse");
  const [range, setRange] = useState("24h");
  const [allEnvs, setAllEnvs] = useState(false);
  const scope = allEnvs ? null : env;
  return (
    <Stack gap="md">
      <Group justify="space-between" wrap="wrap">
        <SegmentedControl value={mode} onChange={setMode} data={[{ value: "browse", label: "Browse" }, { value: "sql", label: "SQL" }]} />
        <Group gap="md">
          <Switch label="All environments" checked={allEnvs} onChange={(e) => setAllEnvs(e.currentTarget.checked)} />
          <Select w={150} aria-label="Time range" allowDeselect={false} data={Object.entries(RANGES).map(([value, r]) => ({ value, label: r.label }))} value={range} onChange={(v) => v && setRange(v)} />
        </Group>
      </Group>
      {mode === "browse" ? <Browse flag={flag} env={scope} range={range} /> : <Sql flag={flag} env={scope} range={range} />}
    </Stack>
  );
}
