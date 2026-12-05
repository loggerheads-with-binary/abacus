import { Alert, Button, Card, FileInput, Group, JsonInput, NumberInput, Stack, Switch, Table, Tabs, Text, Textarea, TextInput, TagsInput, Title, Badge, ActionIcon, Modal } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { IconDownload, IconEdit, IconMail, IconPlus, IconTrash, IconUpload } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, useEffect } from "react";
import { del, get, post, put } from "../api";
import { useAuth } from "../auth";
import { PageHeader } from "../components/ui";
import { useSchemas } from "../hooks";
import type { JsonSchemaDoc } from "../types";
import { notifyError, notifyOk } from "../util";

const KINDS = [
  { kind: "users", label: "Users", hint: "Accounts, roles, permissions and password hashes. Super admin only." },
  { kind: "api_keys", label: "API keys", hint: "Key records (hashes, never the tokens). Super admin only." },
  { kind: "flags", label: "Flags", hint: "Flags and their per-environment configs." },
  { kind: "schemas", label: "JSON Schemas", hint: "The named schemas." },
  { kind: "other", label: "Other", hint: "Namespaces, environments and approvers, approvals and the audit log." },
] as const;

function Email() {
  const { user } = useAuth();
  const [to, setTo] = useState(user?.email ?? "");
  const m = useMutation({
    mutationFn: () => post<{ sent_to: string }>("/v1/system/test-email", { to }),
    onSuccess: (r) => notifyOk(`Test email sent to ${r.sent_to}.`),
    onError: (e) => notifyError(e, "Test email failed"),
  });
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Diagnostic test email</Title>
        <Text size="sm" c="dimmed">Sends a test message through the configured transport and shows the transport's own error if it fails.</Text>
        <Group align="flex-end">
          <TextInput label="Send to" w={320} value={to} onChange={(e) => setTo(e.currentTarget.value)} />
          <Button leftSection={<IconMail size={16} />} loading={m.isPending} disabled={!to} onClick={() => m.mutate()}>Send test email</Button>
        </Group>
      </Stack>
    </Card>
  );
}

type EmailEvent = { key: string; label: string; who: string; default_on: boolean; cc_allowed: boolean; enabled: boolean; cc: string[] };
type EmailSettings = { events: EmailEvent[]; global_cc: string[]; email_enabled: boolean };
const EMAIL_KEY = ["email-settings"];

function useEmailSave(onFail: () => void) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ path, body }: { path: string; body: unknown }) => put(`/v1/system/email${path}`, body),
    onSuccess: () => void qc.invalidateQueries({ queryKey: EMAIL_KEY }),
    onError: (e) => {
      onFail();
      notifyError(e, "Could not save");
    },
  });
}

/** Address list that saves when the admin leaves the field. Local edits are dropped if the save fails. */
function CcList({ label, value, disabled, placeholder, onSave }: { label: string; value: string[]; disabled?: boolean; placeholder: string; onSave: (cc: string[]) => void }) {
  const [cc, setCc] = useState(value);
  useEffect(() => setCc(value), [value]);
  const changed = JSON.stringify(cc) !== JSON.stringify(value);
  return (
    <TagsInput
      aria-label={label}
      size="xs"
      w="100%"
      value={cc}
      disabled={disabled}
      placeholder={disabled ? "Not used for this email" : placeholder}
      onChange={setCc}
      onBlur={() => changed && onSave(cc)}
    />
  );
}

function Notifications() {
  const q = useQuery({ queryKey: EMAIL_KEY, queryFn: () => get<EmailSettings>("/v1/system/email") });
  const reset = () => void q.refetch();
  const save = useEmailSave(reset);
  const data = q.data;
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Email notifications</Title>
        <Text size="sm" c="dimmed">
          Turn each email on or off and add CC addresses. A CC address on an event gets a copy of every email of that event. The global list is added to every event except the password emails.
        </Text>
        {data && !data.email_enabled && <Alert color="yellow">Email is off on this server (ABACUS_EMAIL_ENABLED). Settings are saved, but nothing is sent.</Alert>}
        <Alert color="red" variant="light">
          Password emails are never copied. Password reset, new user invitation and password changed go only to the account holder, even when a CC list is set.
        </Alert>
        <div>
          <Text fw={600} size="sm">Global CC list</Text>
          <Text size="xs" c="dimmed" mb={4}>Added to every email except password emails. Up to 20 addresses.</Text>
          <CcList label="Global CC list" value={data?.global_cc ?? []} placeholder="Add address" onSave={(cc) => save.mutate({ path: "/cc", body: { cc } })} />
        </div>
        <Table>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Email</Table.Th>
              <Table.Th>On</Table.Th>
              <Table.Th>CC for this email</Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {(data?.events ?? []).map((e) => (
              <Table.Tr key={e.key}>
                <Table.Td>
                  <Text fw={600} size="sm">{e.label}</Text>
                  <Text size="xs" c="dimmed">To: {e.who}</Text>
                  {!e.cc_allowed && <Badge color="red" variant="light" size="xs" mt={4}>Password email: never CC'd</Badge>}
                  {e.default_on && <Badge variant="outline" size="xs" mt={4} ml={4}>On by default</Badge>}
                </Table.Td>
                <Table.Td>
                  <Switch aria-label={`${e.label} on`} checked={e.enabled} disabled={save.isPending} onChange={(ev) => save.mutate({ path: `/events/${e.key}`, body: { enabled: ev.currentTarget.checked } })} />
                </Table.Td>
                <Table.Td w={320}>
                  <CcList label={`${e.label} CC`} value={e.cc} disabled={!e.cc_allowed} placeholder="Add address" onSave={(cc) => save.mutate({ path: `/events/${e.key}`, body: { cc } })} />
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Stack>
    </Card>
  );
}

function download(name: string, data: unknown) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }));
  a.download = name;
  a.click();
  URL.revokeObjectURL(a.href);
}

function Data() {
  const { user } = useAuth();
  const qc = useQueryClient();
  const [files, setFiles] = useState<Record<string, File | null>>({});
  const exp = useMutation({
    mutationFn: async (kind: string) => download(`abacus-${kind}-${new Date().toISOString().slice(0, 10)}.json`, await get(`/v1/system/export/${kind}`)),
    onError: (e) => notifyError(e, "Export failed"),
  });
  const imp = useMutation({
    mutationFn: async (kind: string) => post<{ imported: Record<string, number> }>(`/v1/system/import/${kind}`, JSON.parse((await files[kind]!.text()) || "null")),
    onSuccess: (r, kind) => {
      notifyOk(Object.entries(r.imported).map(([t, n]) => `${t}: ${n}`).join(", "), "Imported");
      setFiles({ ...files, [kind]: null });
      void qc.invalidateQueries();
    },
    onError: (e) => notifyError(e, "Import failed"),
  });
  const superAdmin = user?.role === "super_admin";
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Export / import</Title>
        <Text size="sm" c="dimmed">
          Each kind is a separate JSON file. Import adds new rows and overwrites rows with the same id, all or nothing. Import parents first (Other, then Flags).
          Access-log data and passkeys are not included.
        </Text>
        <Table>
          <Table.Tbody>
            {KINDS.map((k) => {
              const locked = !superAdmin && (k.kind === "users" || k.kind === "api_keys");
              return (
                <Table.Tr key={k.kind}>
                  <Table.Td>
                    <Text fw={600} size="sm">{k.label}</Text>
                    <Text size="xs" c="dimmed">{k.hint}</Text>
                  </Table.Td>
                  <Table.Td>
                    <Button variant="default" size="xs" leftSection={<IconDownload size={14} />} disabled={locked} loading={exp.isPending && exp.variables === k.kind} onClick={() => exp.mutate(k.kind)}>Export</Button>
                  </Table.Td>
                  <Table.Td>
                    <Group gap="xs" wrap="nowrap">
                      <FileInput size="xs" w={200} accept="application/json,.json" placeholder="Choose file" disabled={locked} value={files[k.kind] ?? null} onChange={(f) => setFiles({ ...files, [k.kind]: f })} />
                      <Button size="xs" leftSection={<IconUpload size={14} />} disabled={locked || !files[k.kind]} loading={imp.isPending && imp.variables === k.kind} onClick={() => window.confirm(`Import ${k.label}? Existing rows with the same id are overwritten.`) && imp.mutate(k.kind)}>Import</Button>
                    </Group>
                  </Table.Td>
                </Table.Tr>
              );
            })}
          </Table.Tbody>
        </Table>
      </Stack>
    </Card>
  );
}

function AccessLog() {
  const [days, setDays] = useState<number>(30);
  const m = useMutation({
    mutationFn: () => post<{ deleted: number }>("/v1/system/access-log/truncate", { keep_days: days }),
    onSuccess: (r) => notifyOk(`${r.deleted} access-log rows deleted.`),
    onError: (e) => notifyError(e, "Could not truncate"),
  });
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Truncate access log</Title>
        <Text size="sm" c="dimmed">Deletes access-log rows older than the number of days to keep. 0 empties the log. This cannot be undone.</Text>
        <Group align="flex-end">
          <NumberInput label="Days to keep" w={160} min={0} max={3650} value={days} onChange={(v) => setDays(Number(v) || 0)} />
          <Button color="red" leftSection={<IconTrash size={16} />} loading={m.isPending} onClick={() => window.confirm(days === 0 ? "Delete the entire access log?" : `Delete access-log rows older than ${days} days?`) && m.mutate()}>Truncate</Button>
        </Group>
      </Stack>
    </Card>
  );
}

function SchemaModal({ schema, opened, onClose }: { schema: JsonSchemaDoc | null; opened: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const [name, setName] = useState(schema?.name ?? "");
  const [description, setDescription] = useState(schema?.description ?? "");
  const [text, setText] = useState(schema ? JSON.stringify(schema.schema, null, 2) : '{\n  "type": "object",\n  "properties": {},\n  "required": []\n}');
  const m = useMutation({
    mutationFn: () => {
      const body = { name, description, schema: JSON.parse(text) };
      return schema ? put(`/v1/schemas/${schema.id}`, body) : post("/v1/schemas", body);
    },
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["schemas"] });
      onClose();
    },
    onError: (e) => notifyError(e, "Could not save schema"),
  });
  return (
    <Modal opened={opened} onClose={onClose} title={schema ? "Edit JSON Schema" : "New JSON Schema"} size="lg">
      <Stack>
        <TextInput label="Name" value={name} onChange={(e) => setName(e.currentTarget.value)} data-autofocus />
        <Textarea label="Description" autosize minRows={2} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <JsonInput label="Schema" formatOnBlur autosize minRows={8} maxRows={20} validationError="Invalid JSON" value={text} onChange={setText} styles={{ input: { fontFamily: "monospace" } }} />
        <Group justify="flex-end">
          <Button variant="subtle" onClick={onClose}>Cancel</Button>
          <Button loading={m.isPending} disabled={!name.trim()} onClick={() => m.mutate()}>Save</Button>
        </Group>
      </Stack>
    </Modal>
  );
}

function Schemas() {
  const qc = useQueryClient();
  const q = useSchemas();
  const [open, o] = useDisclosure();
  const [editing, setEditing] = useState<JsonSchemaDoc | null>(null);
  const remove = useMutation({
    mutationFn: (id: string) => del(`/v1/schemas/${id}`),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ["schemas"] }),
    onError: (e) => notifyError(e, "Could not delete"),
  });
  return (
    <Card padding="md">
      <Stack>
        <Group justify="space-between">
          <div>
            <Title order={4}>Named JSON Schemas</Title>
            <Text size="sm" c="dimmed">A/B flags bound to a schema only accept variant values that match it. Listed most used first.</Text>
          </div>
          <Button leftSection={<IconPlus size={16} />} onClick={() => { setEditing(null); o.open(); }}>New schema</Button>
        </Group>
        <Table>
          <Table.Tbody>
            {(q.data ?? []).map((s) => (
              <Table.Tr key={s.id}>
                <Table.Td>
                  <Text fw={600} size="sm">{s.name}</Text>
                  <Text size="xs" c="dimmed">{s.description}</Text>
                </Table.Td>
                <Table.Td><Badge variant="light">{s.uses} flag{s.uses === 1 ? "" : "s"}</Badge></Table.Td>
                <Table.Td>
                  <Group gap={4} justify="flex-end">
                    <ActionIcon variant="subtle" aria-label="Edit" onClick={() => { setEditing(s); o.open(); }}><IconEdit size={16} /></ActionIcon>
                    <ActionIcon variant="subtle" color="red" aria-label="Delete" disabled={s.uses > 0} onClick={() => window.confirm(`Delete schema "${s.name}"?`) && remove.mutate(s.id)}><IconTrash size={16} /></ActionIcon>
                  </Group>
                </Table.Td>
              </Table.Tr>
            ))}
            {q.data?.length === 0 && <Table.Tr><Table.Td><Text size="sm" c="dimmed">No schemas yet.</Text></Table.Td></Table.Tr>}
          </Table.Tbody>
        </Table>
      </Stack>
      {/* key remounts the form with the chosen schema's values */}
      {open && <SchemaModal key={editing?.id ?? "new"} schema={editing} opened={open} onClose={o.close} />}
    </Card>
  );
}

export default function System() {
  const { isAdmin } = useAuth();
  if (!isAdmin) return <Text>Admins only.</Text>;
  return (
    <Stack>
      <PageHeader title="System" description="Diagnostics, data export and import, access-log housekeeping and JSON Schemas." />
      <Tabs defaultValue="schemas" keepMounted={false}>
        <Tabs.List>
          <Tabs.Tab value="schemas">JSON Schemas</Tabs.Tab>
          <Tabs.Tab value="data">Export / import</Tabs.Tab>
          <Tabs.Tab value="notifications">Email notifications</Tabs.Tab>
          <Tabs.Tab value="maintenance">Maintenance</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="schemas" pt="md"><Schemas /></Tabs.Panel>
        <Tabs.Panel value="data" pt="md"><Data /></Tabs.Panel>
        <Tabs.Panel value="notifications" pt="md"><Notifications /></Tabs.Panel>
        <Tabs.Panel value="maintenance" pt="md">
          <Stack>
            <Email />
            <AccessLog />
          </Stack>
        </Tabs.Panel>
      </Tabs>
    </Stack>
  );
}
