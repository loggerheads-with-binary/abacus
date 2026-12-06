import { ActionIcon, Alert, Badge, Button, Card, Group, Modal, MultiSelect, SegmentedControl, Select, SimpleGrid, Skeleton, Stack, Table, TagsInput, Text, Textarea, TextInput, ThemeIcon, Tooltip, UnstyledButton } from "@mantine/core";
import { useDebouncedValue, useDisclosure, useLocalStorage } from "@mantine/hooks";
import { IconFlag, IconGitMerge, IconPlus, IconSearch, IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { post } from "../api";
import { useAuth } from "../auth";
import { FlagIcon, IconPicker } from "../components/FlagIcon";
import { PromoteModal } from "../components/PromoteModal";
import { EmptyState, EnvDot, PageHeader, SchemaFile, StateBadge, TagBadge, type FlagState } from "../components/ui";
import { variantColor } from "../components/Split";
import { useEnvDetails, useEnvironments, useInfinitePaged, usePaged, useSchemas, useTags } from "../hooks";
import { InfiniteSentinel } from "../components/kit/InfiniteSentinel";
import { Pager } from "../components/kit/Pager";
import { ViewToggle, type View } from "../components/kit/ViewToggle";
import { useNs } from "../ns";
import { covers, notifyError, parseValue, showValue } from "../util";
import type { Flag } from "../types";
const STATE_LABEL: Record<FlagState, string> = { on: "On", off: "Off", unset: "Not set" };
const stateIn = (f: Flag, env: string): FlagState => (f.states?.[env] ? (f.states[env].enabled ? "on" : "off") : "unset");

function CreateFlagModal({ ns, opened, onClose }: { ns: string; opened: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const nav = useNavigate();
  const [key, setKey] = useState("");
  const [kind, setKind] = useState<"boolean" | "multivariate">("boolean");
  const [description, setDescription] = useState("");
  const [icon, setIcon] = useState<string | null>(null);
  const schemas = useSchemas();
  const knownTags = useTags();
  const [tags, setTags] = useState<string[]>([]);
  const [schemaId, setSchemaId] = useState<string | null>(null);
  const [variants, setVariants] = useState([
    { key: "A", value: "A" },
    { key: "B", value: "B" },
  ]);
  const m = useMutation({
    mutationFn: () =>
      post(`/v1/namespaces/${ns}/flags`, {
        key,
        kind,
        description,
        tags,
        icon: icon ?? undefined,
        schema_id: kind === "multivariate" ? (schemaId ?? undefined) : undefined,
        variants: kind === "multivariate" ? variants.map((v) => ({ key: v.key.trim(), value: parseValue(v.value) })) : undefined,
      }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["flags", ns] });
      onClose();
      nav(`/flags/${ns}/${key}`);
    },
    onError: (e) => notifyError(e, "Could not create flag"),
  });
  // an uploaded schema is saved as a named schema (named after the file) and selected
  const upload = useMutation({
    mutationFn: ({ schema, name }: { schema: unknown; name: string }) => post<{ id: string }>("/v1/schemas", { name, description: "", schema }),
    onSuccess: (r) => {
      void qc.invalidateQueries({ queryKey: ["schemas"] });
      setSchemaId(r.id);
    },
    onError: (e) => notifyError(e, "Could not save schema"),
  });
  const keyOk = /^[a-z0-9._-]{1,64}$/.test(key);
  return (
    <Modal opened={opened} onClose={onClose} title={`New flag in ${ns}`} size="lg">
      <Stack>
        <TextInput
          label="Key"
          description="Lowercase letters, digits, - _ . (max 64). Cannot be changed later."
          placeholder="new-checkout"
          value={key}
          error={key && !keyOk ? "Use a-z 0-9 - _ ." : undefined}
          onChange={(e) => setKey(e.currentTarget.value)}
          data-autofocus
        />
        <div>
          <Text size="sm" fw={500} mb={4}>
            Kind
          </Text>
          <SegmentedControl
            value={kind}
            onChange={(v) => setKind(v as typeof kind)}
            data={[
              { value: "boolean", label: "Boolean (true / false)" },
              { value: "multivariate", label: "Multivariate (A/B/n)" },
            ]}
          />
        </div>
        {kind === "multivariate" && (
          <Stack gap="xs">
            <Text size="sm" fw={500}>
              Variants
            </Text>
            <Text size="xs" c="dimmed">
              Each variant has a key (what strategies refer to) and a value (what your code receives). Values can be plain text or JSON.
            </Text>
            <Select
              label="JSON Schema"
              description={schemas.data?.find((s) => s.id === schemaId)?.description || "Optional. Every value must then be JSON matching the schema."}
              placeholder="None (any value)"
              clearable
              searchable
              data={(schemas.data ?? []).map((s) => ({ value: s.id, label: s.uses ? `${s.name} · ${s.uses} flag${s.uses === 1 ? "" : "s"}` : s.name }))}
              value={schemaId}
              onChange={setSchemaId}
            />
            <SchemaFile loading={upload.isPending} onLoad={(schema, name) => upload.mutate({ schema, name })} />
            {variants.map((v, i) => (
              <Group key={i} gap="xs" wrap="nowrap">
                <TextInput w={150} placeholder="key" value={v.key} onChange={(e) => setVariants(variants.map((x, j) => (j === i ? { ...x, key: e.currentTarget.value } : x)))} />
                <TextInput style={{ flex: 1 }} placeholder='value, e.g. blue, 42, {"a":1}' value={v.value} onChange={(e) => setVariants(variants.map((x, j) => (j === i ? { ...x, value: e.currentTarget.value } : x)))} />
                <ActionIcon variant="subtle" color="red" disabled={variants.length <= 2} onClick={() => setVariants(variants.filter((_, j) => j !== i))} aria-label="Remove variant">
                  <IconTrash size={16} />
                </ActionIcon>
              </Group>
            ))}
            <Button variant="default" size="xs" w="fit-content" leftSection={<IconPlus size={14} />} onClick={() => setVariants([...variants, { key: "", value: "" }])}>
              Add variant
            </Button>
          </Stack>
        )}
        <Group gap="xs">
          <Text size="sm" fw={500}>
            Icon
          </Text>
          <IconPicker value={icon} kind={kind} onChange={setIcon} />
        </Group>
        <Textarea label="Description" placeholder="What this flag controls and who owns it" autosize minRows={2} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <TagsInput label="Tags" placeholder="Pick or type, then Enter" data={(knownTags.data ?? []).map((t) => t.name)} value={tags} onChange={setTags} maxTags={10} />
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>
            Cancel
          </Button>
          <Button loading={m.isPending} disabled={!keyOk || (kind === "multivariate" && variants.some((v) => !v.key.trim()))} onClick={() => m.mutate()}>
            Create flag
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

const SORTS = [
  { value: "key", label: "Name A–Z" },
  { value: "-key", label: "Name Z–A" },
  { value: "-created", label: "Newest first" },
  { value: "created", label: "Oldest first" },
  { value: "-updated", label: "Recently changed" },
  { value: "updated", label: "Least recently changed" },
];
/** Dots for the flag's state in every environment, with a text alternative. */
function Pips({ f, envs }: { f: Flag; envs: string[] }) {
  if (envs.length < 2) return null;
  return (
    <span className="ab-pips" role="img" aria-label={envs.map((e) => `${e}: ${STATE_LABEL[stateIn(f, e)]}`).join(", ")}>
      {envs.map((e) => (
        <Tooltip key={e} label={`${e}: ${STATE_LABEL[stateIn(f, e)]}`}>
          <span className="ab-pip" data-state={stateIn(f, e)} />
        </Tooltip>
      ))}
    </span>
  );
}
function FlagCard({ f, env, envs }: { f: Flag; env: string; envs: string[] }) {
  const keys = f.variants.map((x) => x.key);
  const st = stateIn(f, env);
  return (
    <UnstyledButton component={Link} to={`/flags/${f.namespace}/${f.key}`}>
      <Card padding="lg" className="ab-lift ab-flag" data-state={st} h="100%">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Group gap="sm" wrap="nowrap" style={{ minWidth: 0 }}>
            <ThemeIcon variant="light" radius="md" size={34} color={st === "on" ? (f.kind === "boolean" ? "brand" : "grape") : "gray"}>
              <FlagIcon icon={f.icon} kind={f.kind} size={19} />
            </ThemeIcon>
            <div style={{ minWidth: 0 }}>
              <Text fw={700} truncate className="ab-flag-key">
                {f.key}
              </Text>
              <Text size="xs" c="dimmed">
                {f.kind === "boolean" ? "Boolean flag" : `A/B/${f.variants.length} experiment`}
              </Text>
            </div>
          </Group>
          {env && <StateBadge state={st} detail={st === "on" ? f.states?.[env]?.strategy : undefined} size="sm" />}
        </Group>
        <Text size="sm" c="dimmed" mt="sm" lineClamp={2} mih={40}>
          {f.description || "No description."}
        </Text>
        {f.tags.length > 0 && (
          <Group gap={6} mt="sm">
            {f.tags.map((t) => (
              <TagBadge key={t} name={t} size="xs" />
            ))}
          </Group>
        )}
        <Group justify="space-between" mt="sm" wrap="nowrap" gap="sm">
          <Group gap={6}>
            {f.variants.map((v) => (
              <Badge key={v.key} variant="dot" size="sm" tt="none" color={variantColor(keys, v.key)} title={showValue(v.value)}>
                {v.key}
              </Badge>
            ))}
          </Group>
          <Pips f={f} envs={envs} />
        </Group>
      </Card>
    </UnstyledButton>
  );
}
function FlagTable({ rows, env, envs }: { rows: Flag[]; env: string; envs: string[] }) {
  const nav = useNavigate();
  return (
    <Card p={0} style={{ overflowX: "auto" }}>
      <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Flag</Table.Th>
            {env && <Table.Th>State in {env}</Table.Th>}
            <Table.Th>Description</Table.Th>
            <Table.Th>Tags</Table.Th>
            <Table.Th>Variants</Table.Th>
            {envs.length > 1 && <Table.Th>Environments</Table.Th>}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.map((f) => {
            const st = stateIn(f, env);
            const keys = f.variants.map((x) => x.key);
            return (
              <Table.Tr key={f.key} className="ab-flag-row" data-state={st} style={{ cursor: "pointer" }} onClick={() => nav(`/flags/${f.namespace}/${f.key}`)}>
                <Table.Td>
                  <Group gap="sm" wrap="nowrap">
                    <ThemeIcon variant="light" radius="md" size={30} color={st === "on" ? (f.kind === "boolean" ? "brand" : "grape") : "gray"}>
                      <FlagIcon icon={f.icon} kind={f.kind} size={17} />
                    </ThemeIcon>
                    <div>
                      <Link to={`/flags/${f.namespace}/${f.key}`} className="ab-flag-key ab-row-link" onClick={(e) => e.stopPropagation()}>
                        {f.key}
                      </Link>
                      <Text size="xs" c="dimmed">
                        {f.kind === "boolean" ? "Boolean" : `A/B/${f.variants.length}`}
                      </Text>
                    </div>
                  </Group>
                </Table.Td>
                {env && (
                  <Table.Td>
                    <StateBadge state={st} detail={st === "on" ? f.states?.[env]?.strategy : undefined} size="sm" />
                  </Table.Td>
                )}
                <Table.Td maw={320}>
                  <Text size="sm" c="dimmed" lineClamp={2}>
                    {f.description || "—"}
                  </Text>
                </Table.Td>
                <Table.Td>
                  <Group gap={6}>
                    {f.tags.map((t) => (
                      <TagBadge key={t} name={t} size="xs" />
                    ))}
                  </Group>
                </Table.Td>
                <Table.Td>
                  <Group gap={6}>
                    {f.variants.map((v) => (
                      <Badge key={v.key} variant="dot" size="sm" tt="none" color={variantColor(keys, v.key)} title={showValue(v.value)}>
                        {v.key}
                      </Badge>
                    ))}
                  </Group>
                </Table.Td>
                {envs.length > 1 && (
                  <Table.Td>
                    <Pips f={f} envs={envs} />
                  </Table.Td>
                )}
              </Table.Tr>
            );
          })}
        </Table.Tbody>
      </Table>
    </Card>
  );
}
export default function Flags() {
  const { ns } = useNs();
  const { user } = useAuth();
  const [creating, c] = useDisclosure();
  const [promoting, p] = useDisclosure();
  const [view, setView] = useLocalStorage<View>({ key: "abacus-flags-view", defaultValue: "grid", getInitialValueInEffect: false });
  const [q, setQ] = useState("");
  const [term] = useDebouncedValue(q.trim(), 300);
  const [kind, setKind] = useState("all");
  const [tagFilter, setTagFilter] = useState<string[]>([]);
  const [tagMode, setTagMode] = useState<"any" | "all">("any");
  const [status, setStatus] = useState<"all" | FlagState>("all");
  const [sort, setSort] = useState("key");
  const [perPage, setPerPage] = useState(25);
  const envNames = useEnvironments().data ?? [];
  const pipeline = useEnvDetails().data;
  // environments in promotion order; the choice is remembered between visits
  const envs = pipeline ? [...pipeline.map((e) => e.name).filter((n) => envNames.includes(n)), ...envNames.filter((n) => !pipeline.some((e) => e.name === n))] : envNames;
  const [envPref, setEnvPref] = useLocalStorage({ key: "abacus-flags-env", defaultValue: "", getInitialValueInEffect: false });
  const env = envs.includes(envPref) ? envPref : (envs[0] ?? "");
  const allTags = useTags().data ?? [];
  const canWrite = !!user?.permissions.write && covers(user.permissions.namespaces, ns);

  // every filter and the sort order are applied by the server; the page only renders what comes back
  const needsEnv = status !== "all" || sort.endsWith("updated");
  const params = { env: needsEnv ? env : undefined, state: status === "all" ? undefined : status, q: term, kind: kind === "all" ? undefined : kind, tags: tagFilter.join(","), tag_mode: tagFilter.length > 1 ? tagMode : undefined, sort };
  const path = `/v1/namespaces/${ns}/flags`;
  const enabled = !!ns && (!needsEnv || !!env);
  const grid = useInfinitePaged<Flag>(["flags", ns], path, params, { perPage: 24, enabled: enabled && view === "grid" });
  const list = usePaged<Flag>(["flags", ns], path, params, { perPage, enabled: enabled && view === "list" });
  const active = view === "grid" ? grid : list;
  const rows = view === "grid" ? grid.items : (list.data?.items ?? []);
  const total = view === "grid" ? grid.total : (list.data?.total ?? 0);
  const filtered = !!term || kind !== "all" || tagFilter.length > 0 || status !== "all";
  const loading = active.isLoading || (needsEnv && !env);
  const empty = !loading && !active.isError && total === 0;
  const clear = () => {
    setQ("");
    setKind("all");
    setTagFilter([]);
    setStatus("all");
  };
  const newBtn = (
    <Button leftSection={<IconPlus size={16} />} disabled={!canWrite} onClick={c.open}>
      New flag
    </Button>
  );
  return (
    <Stack gap="lg">
      <PageHeader
        title="Flags"
        description={
          <>
            Everything toggled or experimented on in <b>{ns}</b>. Open a flag to set its behaviour per environment.
          </>
        }
        actions={
          <>
            <Button variant="default" leftSection={<IconGitMerge size={16} />} disabled={!canWrite} onClick={p.open}>
              Promote…
            </Button>
            {newBtn}
          </>
        }
      />
      <Stack gap="md">
        {envs.length > 0 && (
          <Group justify="space-between" align="flex-end" gap="md" wrap="wrap">
            <div style={{ maxWidth: "100%", overflowX: "auto" }}>
              <Text className="ab-eyebrow" mb={6} id="flags-env-label">
                Environment
              </Text>
              <SegmentedControl
                aria-labelledby="flags-env-label"
                value={env}
                onChange={setEnvPref}
                data={envs.map((e) => ({
                  value: e,
                  label: (
                    <Group gap={8} wrap="nowrap" justify="center">
                      <EnvDot name={e} />
                      <span>{e}</span>
                    </Group>
                  ),
                }))}
              />
            </div>
            <div>
              <Text className="ab-eyebrow" mb={6} id="flags-state-label">
                State in {env}
              </Text>
              <SegmentedControl
                aria-labelledby="flags-state-label"
                value={status}
                onChange={(v) => setStatus(v as typeof status)}
                data={[
                  { value: "all", label: "All" },
                  { value: "on", label: "On" },
                  { value: "off", label: "Off" },
                  { value: "unset", label: "Not set" },
                ]}
              />
            </div>
          </Group>
        )}
        <Group justify="space-between" gap="sm" align="flex-end">
          <Group gap="sm" align="flex-end">
            <TextInput w={{ base: "100%", sm: 260 }} placeholder="Search flags…" aria-label="Search flags" leftSection={<IconSearch size={16} />} value={q} onChange={(e) => setQ(e.currentTarget.value)} />
            <MultiSelect
              w={{ base: "100%", sm: 240 }}
              aria-label="Filter by tag"
              placeholder={tagFilter.length ? undefined : "Filter by tag"}
              data={allTags.filter((t) => t.uses > 0 || tagFilter.includes(t.name)).map((t) => t.name)}
              value={tagFilter}
              onChange={setTagFilter}
              clearable
              renderOption={({ option }) => <TagBadge name={option.value} />}
            />
            {tagFilter.length > 1 && (
              <SegmentedControl size="xs" value={tagMode} onChange={(v) => setTagMode(v as typeof tagMode)} data={[{ value: "any", label: "Any" }, { value: "all", label: "All" }]} aria-label="Match any or all selected tags" />
            )}
            <SegmentedControl
              aria-label="Kind"
              value={kind}
              onChange={setKind}
              data={[
                { value: "all", label: "All kinds" },
                { value: "boolean", label: "Boolean" },
                { value: "multivariate", label: "A/B/n" },
              ]}
            />
          </Group>
          <Group gap="sm" align="flex-end">
            <Select w={190} aria-label="Sort by" allowDeselect={false} data={SORTS} value={sort} onChange={(v) => v && setSort(v)} />
            <ViewToggle value={view} onChange={setView} />
          </Group>
        </Group>
        {!loading && total > 0 && (
          <Text size="sm" c="dimmed" aria-live="polite">
            {total.toLocaleString()} {total === 1 ? "flag" : "flags"}
            {filtered ? " match" : ""}
          </Text>
        )}
      </Stack>
      {active.isError && (
        <Alert color="red" title="Could not load flags" variant="light">
          <Group justify="space-between">
            <Text size="sm">{active.error.message}</Text>
            <Button size="xs" variant="default" onClick={() => void active.refetch()}>
              Try again
            </Button>
          </Group>
        </Alert>
      )}
      {loading && (
        <SimpleGrid cols={{ base: 1, sm: 2, xl: 3 }}>
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <Skeleton key={i} h={view === "grid" ? 170 : 64} radius="lg" />
          ))}
        </SimpleGrid>
      )}
      {empty && !filtered && (
        <Card>
          <EmptyState
            icon={IconFlag}
            title="No flags in this namespace yet"
            text="A flag is a switch (on/off) or an experiment (A/B/n) you can change without deploying. Create your first one to get going."
            action={newBtn}
          />
        </Card>
      )}
      {empty && filtered && (
        <EmptyState
          icon={IconSearch}
          title="No matches"
          text={status !== "all" ? `No flags are ${status === "unset" ? "unconfigured" : status} in ${env} with these filters.` : "No flags fit these filters."}
          action={
            <Button variant="default" onClick={clear}>
              Clear filters
            </Button>
          }
        />
      )}
      {view === "grid" && rows.length > 0 && (
        <>
          <SimpleGrid cols={{ base: 1, sm: 2, xl: 3 }}>
            {rows.map((f) => (
              <FlagCard key={f.key} f={f} env={env} envs={envs} />
            ))}
          </SimpleGrid>
          <InfiniteSentinel hasMore={!!grid.hasNextPage} loading={grid.isFetchingNextPage} onMore={() => void grid.fetchNextPage()} shown={rows.length} total={total} noun="flags" />
        </>
      )}
      {view === "list" && rows.length > 0 && (
        <>
          <FlagTable rows={rows} env={env} envs={envs} />
          <Pager data={list.data} page={list.page} onPage={list.setPage} perPage={perPage} onPerPage={setPerPage} noun="flags" />
        </>
      )}
      <CreateFlagModal ns={ns} opened={creating} onClose={c.close} />
      <PromoteModal ns={ns} opened={promoting} onClose={p.close} />
    </Stack>
  );
}
