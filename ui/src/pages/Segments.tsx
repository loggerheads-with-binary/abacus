import { ActionIcon, Badge, Button, Card, Checkbox, FileButton, Group, Modal, MultiSelect, Stack, Switch, TagsInput, Text, Textarea, TextInput, Tooltip } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { IconDownload, IconPencil, IconPlus, IconTrash, IconUpload, IconUsersGroup } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, get, post, put } from "../api";
import { useAuth } from "../auth";
import { COUNTRIES, EU, PLANS, upper } from "../components/TargetingEditor";
import { EmptyState, PageHeader } from "../components/ui";
import { useSegments } from "../hooks";
import { useNs } from "../ns";
import type { Segment } from "../types";
import { covers, notifyError, notifyOk } from "../util";

const NAME = /^[a-z0-9_.-]{1,64}$/;

function Editor({ ns, segment, onClose }: { ns: string; segment: Segment | null; onClose: () => void }) {
  const qc = useQueryClient();
  const others = (useSegments(ns).data ?? []).map((s) => s.name).filter((n) => n !== segment?.name);
  const [nested, setNested] = useState(segment?.segments ?? []);
  const [negate, setNegate] = useState(segment?.negate ?? false);
  const [name, setName] = useState(segment?.name ?? "");
  const [description, setDescription] = useState(segment?.description ?? "");
  const [countries, setCountries] = useState(segment?.countries ?? []);
  const [regions, setRegions] = useState(segment?.regions ?? []);
  const [plans, setPlans] = useState(segment?.plans ?? []);
  const empty = !countries.length && !regions.length && !plans.length && !nested.length;
  const m = useMutation({
    mutationFn: () => {
      const body = { description, countries, regions, plans, segments: nested, negate };
      return segment ? put(`/v1/namespaces/${ns}/segments/${segment.name}`, body) : post(`/v1/namespaces/${ns}/segments`, { name, ...body });
    },
    onSuccess: () => {
      notifyOk(segment ? `Saved ${segment.name}` : `Created ${name}`);
      void qc.invalidateQueries({ queryKey: ["segments", ns] });
      onClose();
    },
    onError: (e) => notifyError(e, "Could not save"),
  });
  return (
    <Modal opened onClose={onClose} title={segment ? `Edit ${segment.name}` : `New segment in ${ns}`} size="lg">
      <Stack gap="sm">
        <TextInput label="Name" description="Rules refer to it by this name, so it cannot change later." placeholder="eu-paying" disabled={!!segment} value={name} onChange={(e) => setName(e.currentTarget.value)} error={name && !NAME.test(name) ? "a-z 0-9 - _ . up to 64 characters" : undefined} />
        <Textarea label="Description" autosize minRows={2} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <Text size="xs" c="dimmed">
          A subject is in the segment when it matches every list you fill in (any value within a list). Leave a list empty for "any".
        </Text>
        <Group align="flex-end" gap="xs">
          <MultiSelect label="Countries" placeholder="Any country" searchable clearable style={{ flex: 1 }} data={COUNTRIES} value={countries} onChange={setCountries} />
          <Button variant="default" size="xs" mb={4} onClick={() => setCountries([...new Set([...countries, ...EU])])}>
            + EU 27
          </Button>
        </Group>
        <TagsInput label="Regions" description="Sub-country or provider regions, e.g. US-CA, IN-KA, asia-south1. Type, then Enter." placeholder="Any region" value={regions} onChange={(r) => setRegions(upper(r))} />
        <TagsInput label="Plans" description="Exact plan names your service sends." placeholder="Any plan" data={PLANS} value={plans} onChange={setPlans} />
        <MultiSelect
          label="Nested segments"
          description="The subject must also be in at least one of these. A segment cannot include itself or form a loop."
          placeholder="None"
          searchable
          clearable
          data={others}
          value={nested}
          onChange={setNested}
        />
        <Switch label="Negate: in this segment when the subject does not match the above" checked={negate} onChange={(e) => setNegate(e.currentTarget.checked)} />
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>
            Cancel
          </Button>
          <Button loading={m.isPending} disabled={empty || (!segment && !NAME.test(name))} onClick={() => m.mutate()}>
            {segment ? "Save" : "Create segment"}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

function Values({ label, values }: { label: string; values: string[] }) {
  if (!values.length) return null;
  const shown = values.slice(0, 8);
  return (
    <Group gap={4} wrap="wrap">
      <Text size="xs" c="dimmed" w={64}>
        {label}
      </Text>
      {shown.map((v) => (
        <Badge key={v} size="sm" variant="light" tt="none">
          {v}
        </Badge>
      ))}
      {values.length > shown.length && (
        <Tooltip label={values.slice(shown.length).join(", ")} multiline maw={320}>
          <Badge size="sm" variant="outline" tt="none">
            +{values.length - shown.length}
          </Badge>
        </Tooltip>
      )}
    </Group>
  );
}

export default function Segments() {
  const { ns } = useNs();
  const { user } = useAuth();
  const qc = useQueryClient();
  const q = useSegments(ns);
  const [editing, setEditing] = useState<Segment | null>(null);
  const [creating, c] = useDisclosure(false);
  const [imported, setImported] = useState<{ name: string; doc: { segments: unknown[] } } | null>(null);
  const p = user!.permissions;
  // matches the API: a segment applies to every environment, so it needs write access to all of them and no approval gate
  const canEdit = p.write && covers(p.namespaces, ns) && covers(p.edit_namespaces, ns) && p.edit_environments.includes("*") && p.approval_envs.length === 0;
  const remove = useMutation({
    mutationFn: (name: string) => del(`/v1/namespaces/${ns}/segments/${name}`),
    onSuccess: (_, name) => {
      notifyOk(`Deleted ${name}`);
      void qc.invalidateQueries({ queryKey: ["segments", ns] });
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });
  const list = q.data ?? [];
  return (
    <Stack gap="lg">
      <PageHeader
        title="Segments"
        description={
          <>
            Reusable groups of countries, regions and plans in <b>{ns}</b>. Pick them in a flag's targeting rules. Changing a segment changes every flag that uses it, in every environment, right away.
          </>
        }
        actions={
          <>
            <Button variant="default" leftSection={<IconDownload size={16} />} disabled={list.length === 0} onClick={() => exportSegments(ns).catch((e) => notifyError(e, "Could not export"))}>
              Export
            </Button>
            <FileButton
              accept="application/json,.json"
              onChange={(f) =>
                f &&
                f
                  .text()
                  .then((t) => {
                    const doc = JSON.parse(t);
                    if (!Array.isArray(doc?.segments)) throw new Error('No "segments" list in this file');
                    setImported({ name: f.name, doc });
                  })
                  .catch((e) => notifyError(e, "Not a segments file"))
              }
            >
              {(props) => (
                <Button variant="default" leftSection={<IconUpload size={16} />} disabled={!canEdit} {...props}>
                  Import
                </Button>
              )}
            </FileButton>
          <Tooltip label="Needs write access to every environment of this namespace, and no approval requirement" disabled={canEdit}>
            <Button leftSection={<IconPlus size={16} />} disabled={!canEdit} onClick={c.open}>
              New segment
            </Button>
          </Tooltip>
          </>
        }
      />
      {!q.isLoading && list.length === 0 && <EmptyState icon={IconUsersGroup} title="No segments yet" text="Create one for a group you target often, such as paying customers in the EU." />}
      {list.map((s) => (
        <Card key={s.name} padding="md" withBorder>
          <Group justify="space-between" align="flex-start" wrap="nowrap">
            <Stack gap={6}>
              <Group gap="xs">
                <Text fw={600}>{s.name}</Text>
                {s.negate && (
                  <Badge variant="light" color="orange">
                    NOT
                  </Badge>
                )}
                {s.used_by_segments.length > 0 && (
                  <Badge variant="light" color="grape">
                    in {s.used_by_segments.join(", ")}
                  </Badge>
                )}
                <Tooltip label={s.used_by.map((u) => `${u.flag} (${u.env})`).join(", ")} disabled={!s.used_by.length} multiline maw={360}>
                  <Badge variant="light" color={s.used_by.length ? "blue" : "gray"}>
                    {s.used_by.length ? `used by ${s.used_by.length} config${s.used_by.length === 1 ? "" : "s"}` : "unused"}
                  </Badge>
                </Tooltip>
              </Group>
              {s.description && (
                <Text size="sm" c="dimmed">
                  {s.description}
                </Text>
              )}
              <Values label="Countries" values={s.countries} />
              <Values label="Regions" values={s.regions} />
              <Values label="Plans" values={s.plans} />
              <Values label="Includes" values={s.segments} />
              {s.negate && (
                <Text size="xs" c="dimmed">
                  Negated: the subject is in it when it does <b>not</b> match the above.
                </Text>
              )}
            </Stack>
            {canEdit && (
              <Group gap={4} wrap="nowrap">
                <ActionIcon variant="subtle" aria-label={`Edit ${s.name}`} onClick={() => setEditing(s)}>
                  <IconPencil size={16} />
                </ActionIcon>
                <Tooltip label="Remove it from every flag and segment that uses it first" disabled={!s.used_by.length && !s.used_by_segments.length}>
                  <ActionIcon
                    variant="subtle"
                    color="red"
                    aria-label={`Delete ${s.name}`}
                    disabled={s.used_by.length > 0 || s.used_by_segments.length > 0}
                    loading={remove.isPending && remove.variables === s.name}
                    onClick={() => window.confirm(`Delete segment ${s.name}?`) && remove.mutate(s.name)}
                  >
                    <IconTrash size={16} />
                  </ActionIcon>
                </Tooltip>
              </Group>
            )}
          </Group>
        </Card>
      ))}
      {imported && <ImportModal ns={ns} doc={imported.doc} fileName={imported.name} onClose={() => setImported(null)} />}
      {creating && <Editor ns={ns} segment={null} onClose={c.close} />}
      {editing && <Editor ns={ns} segment={editing} onClose={() => setEditing(null)} />}
    </Stack>
  );
}

interface ImportResult {
  dry_run: boolean;
  created: string[];
  updated: string[];
  skipped: string[];
}

/** Reads an exported file, previews what an import would do (nothing is written), then imports on confirm. */
function ImportModal({ ns, doc, fileName, onClose }: { ns: string; doc: { segments: unknown[] }; fileName: string; onClose: () => void }) {
  const qc = useQueryClient();
  const [overwrite, setOverwrite] = useState(false);
  const run = (dry_run: boolean) => post<ImportResult>(`/v1/namespaces/${ns}/segments/import`, { segments: doc.segments, overwrite, dry_run });
  const preview = useQuery({ queryKey: ["segments-import-preview", ns, fileName, overwrite], queryFn: () => run(true), retry: false });
  const m = useMutation({
    mutationFn: () => run(false),
    onSuccess: (r) => {
      notifyOk(`Imported: ${r.created.length} created, ${r.updated.length} updated, ${r.skipped.length} skipped`);
      void qc.invalidateQueries({ queryKey: ["segments", ns] });
      onClose();
    },
    onError: (e) => notifyError(e, "Could not import"),
  });
  const r = preview.data;
  return (
    <Modal opened onClose={onClose} title={`Import into ${ns}`} size="md">
      <Stack gap="sm">
        <Text size="sm">
          <b>{fileName}</b> holds {doc.segments.length} segment{doc.segments.length === 1 ? "" : "s"}.
        </Text>
        <Checkbox label="Overwrite segments that already exist" description="Otherwise they are skipped." checked={overwrite} onChange={(e) => setOverwrite(e.currentTarget.checked)} />
        {preview.error && (
          <Text size="sm" c="red">
            {preview.error.message}
          </Text>
        )}
        {r && (
          <Text size="sm">
            Would create <b>{r.created.length}</b>, update <b>{r.updated.length}</b>, skip <b>{r.skipped.length}</b>.
            {r.updated.length > 0 && " Updates take effect in every environment right away."}
          </Text>
        )}
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>
            Cancel
          </Button>
          <Button loading={m.isPending} disabled={!r || r.created.length + r.updated.length === 0} onClick={() => m.mutate()}>
            Import
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

/** Downloads the namespace's segments as a file `import` accepts. */
async function exportSegments(ns: string) {
  const doc = await get<unknown>(`/v1/namespaces/${ns}/segments/export`, "no-store");
  const url = URL.createObjectURL(new Blob([JSON.stringify(doc, null, 2)], { type: "application/json" }));
  const a = Object.assign(document.createElement("a"), { href: url, download: `segments-${ns}.json` });
  a.click();
  URL.revokeObjectURL(url);
}
