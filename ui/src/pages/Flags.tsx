import { ActionIcon, Badge, Button, Card, Group, Modal, MultiSelect, SegmentedControl, Select, SimpleGrid, Skeleton, Stack, TagsInput, Text, Textarea, TextInput, ThemeIcon, UnstyledButton } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { IconFlag, IconGitMerge, IconPlus, IconSearch, IconToggleRight, IconTrash, IconFlask } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { post } from "../api";
import { useAuth } from "../auth";
import { PromoteModal } from "../components/PromoteModal";
import { EmptyState, PageHeader, SchemaFile, TagBadge } from "../components/ui";
import { variantColor } from "../components/Split";
import { useFlags, useSchemas, useTags } from "../hooks";
import { useNs } from "../ns";
import { covers, notifyError, parseValue, showValue } from "../util";

function CreateFlagModal({ ns, opened, onClose }: { ns: string; opened: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const nav = useNavigate();
  const [key, setKey] = useState("");
  const [kind, setKind] = useState<"boolean" | "multivariate">("boolean");
  const [description, setDescription] = useState("");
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
        <Textarea label="Description" autosize minRows={2} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <TagsInput label="Tags" description="Pick or type your own, then Enter." data={(knownTags.data ?? []).map((t) => t.name)} value={tags} onChange={setTags} maxTags={10} />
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

export default function Flags() {
  const { ns } = useNs();
  const { user } = useAuth();
  const flags = useFlags(ns);
  const [creating, c] = useDisclosure();
  const [promoting, p] = useDisclosure();
  const [q, setQ] = useState("");
  const [kind, setKind] = useState("all");
  const [tagFilter, setTagFilter] = useState<string[]>([]);
  const [tagMode, setTagMode] = useState<"any" | "all">("any");
  const allTags = useTags().data ?? [];
  const used = new Set((flags.data ?? []).flatMap((f) => f.tags));
  const canWrite = !!user?.permissions.write && covers(user.permissions.namespaces, ns);
  const all = flags.data ?? [];
  const shown = all.filter((f) => (kind === "all" || f.kind === kind) && (tagFilter.length === 0 || (tagMode === "all" ? tagFilter.every((t) => f.tags.includes(t)) : tagFilter.some((t) => f.tags.includes(t)))) && (f.key + " " + f.description + " " + f.tags.join(" ")).toLowerCase().includes(q.trim().toLowerCase()));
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
      {all.length > 0 && (
        <Group justify="space-between">
          <Group gap="sm">
            <TextInput w={{ base: "100%", sm: 280 }} placeholder="Search flags…" leftSection={<IconSearch size={16} />} value={q} onChange={(e) => setQ(e.currentTarget.value)} />
            <MultiSelect
              w={{ base: "100%", sm: 280 }}
              placeholder={tagFilter.length ? undefined : "Filter by tag"}
              data={allTags.filter((t) => used.has(t.name) || tagFilter.includes(t.name)).map((t) => t.name)}
              value={tagFilter}
              onChange={setTagFilter}
              clearable
              renderOption={({ option }) => <TagBadge name={option.value} />}
            />
            {tagFilter.length > 1 && (
              <SegmentedControl size="xs" value={tagMode} onChange={(v) => setTagMode(v as typeof tagMode)} data={[{ value: "any", label: "Any" }, { value: "all", label: "All" }]} aria-label="Match any or all selected tags" />
            )}
          </Group>
          <SegmentedControl
            value={kind}
            onChange={setKind}
            data={[
              { value: "all", label: `All ${all.length}` },
              { value: "boolean", label: "Boolean" },
              { value: "multivariate", label: "A/B/n" },
            ]}
          />
        </Group>
      )}
      {flags.isLoading && (
        <SimpleGrid cols={{ base: 1, sm: 2, xl: 3 }}>
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} h={120} radius="lg" />
          ))}
        </SimpleGrid>
      )}
      {flags.data && all.length === 0 && (
        <Card>
          <EmptyState
            icon={IconFlag}
            title="No flags in this namespace yet"
            text="A flag is a switch (on/off) or an experiment (A/B/n) you can change without deploying. Create your first one to get going."
            action={newBtn}
          />
        </Card>
      )}
      {all.length > 0 && shown.length === 0 && <EmptyState icon={IconSearch} title="No matches" text="Try another search, or clear the filter." />}
      <SimpleGrid cols={{ base: 1, sm: 2, xl: 3 }}>
        {shown.map((f) => {
          const keys = f.variants.map((x) => x.key);
          return (
            <UnstyledButton key={f.key} component={Link} to={`/flags/${f.namespace}/${f.key}`}>
              <Card padding="lg" className="ab-lift" h="100%">
                <Group justify="space-between" wrap="nowrap" align="flex-start">
                  <Group gap="sm" wrap="nowrap" style={{ minWidth: 0 }}>
                    <ThemeIcon variant="light" radius="md" size={34} color={f.kind === "boolean" ? "brand" : "grape"}>
                      {f.kind === "boolean" ? <IconToggleRight size={19} stroke={1.7} /> : <IconFlask size={19} stroke={1.7} />}
                    </ThemeIcon>
                    <div style={{ minWidth: 0 }}>
                      <Text fw={700} truncate>
                        {f.key}
                      </Text>
                      <Text size="xs" c="dimmed">
                        {f.kind === "boolean" ? "Boolean flag" : `A/B/${f.variants.length} experiment`}
                      </Text>
                    </div>
                  </Group>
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
                <Group gap={6} mt="sm">
                  {f.variants.map((v) => (
                    <Badge key={v.key} variant="dot" size="sm" tt="none" color={variantColor(keys, v.key)} title={showValue(v.value)}>
                      {v.key}
                    </Badge>
                  ))}
                </Group>
              </Card>
            </UnstyledButton>
          );
        })}
      </SimpleGrid>
      {flags.isError && <Text c="red">{flags.error.message}</Text>}
      <CreateFlagModal ns={ns} opened={creating} onClose={c.close} />
      <PromoteModal ns={ns} opened={promoting} onClose={p.close} />
    </Stack>
  );
}
