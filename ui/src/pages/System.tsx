import { Alert, Button, Card, Checkbox, FileInput, Group, JsonInput, NumberInput, Stack, Switch, Table, Text, Textarea, TextInput, TagsInput, Title, Badge, ActionIcon, Modal, Code } from "@mantine/core";
import { Tabs } from "../components/kit/Tabs";
import { useDisclosure } from "@mantine/hooks";
import { IconDownload, IconEdit, IconMail, IconPlus, IconTrash, IconUpload } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import JSZip from "jszip";
import { useState, useEffect } from "react";
import { del, get, post, put } from "../api";
import { useAuth } from "../auth";
import { PageHeader, SchemaFile } from "../components/ui";
import { useSchemas } from "../hooks";
import { Namespaces, Pipeline, Tags } from "./SystemCatalog";
import { CountryGroups, Regions } from "./SystemGeo";
import { Plans } from "./SystemPlans";
import type { JsonSchemaDoc } from "../types";
import { notifyError, notifyOk } from "../util";

const KINDS = [
  { kind: "users", label: "Users", hint: "Accounts, roles, permissions and password hashes. Super admin only." },
  { kind: "api_keys", label: "API keys", hint: "Key records (hashes, never the tokens). Super admin only." },
  { kind: "flags", label: "Flags", hint: "Flags and their per-environment configs." },
  { kind: "schemas", label: "JSON Schemas", hint: "The named schemas." },
  { kind: "geo", label: "Regions and country groups", hint: "Regions with their aliases, and custom country groups." },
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
          <TextInput label="Send to" placeholder="you@example.com" w={320} value={to} onChange={(e) => setTo(e.currentTarget.value)} />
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

function save(name: string, blob: Blob) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  URL.revokeObjectURL(a.href);
}

/** Parents first: schemas before flags, users before keys. Import order matters because each file is its own transaction. */
const IMPORT_ORDER = ["other", "schemas", "geo", "users", "flags", "api_keys"];

/** Every .json file and every .json inside a .zip, as parsed Abacus export documents. */
async function readExports(files: File[]): Promise<{ name: string; doc: any }[]> {
  const out: { name: string; doc: any }[] = [];
  for (const f of files) {
    if (f.name.toLowerCase().endsWith(".zip")) {
      const zip = await JSZip.loadAsync(f);
      for (const e of Object.values(zip.files).filter((e) => !e.dir && e.name.toLowerCase().endsWith(".json"))) out.push({ name: e.name, doc: JSON.parse(await e.async("string")) });
    } else out.push({ name: f.name, doc: JSON.parse(await f.text()) });
  }
  return out;
}

function Data() {
  const { user } = useAuth();
  const qc = useQueryClient();
  const superAdmin = user?.role === "super_admin";
  const allowed = KINDS.filter((k) => superAdmin || (k.kind !== "users" && k.kind !== "api_keys"));
  const [picked, setPicked] = useState<string[]>([]);
  const [files, setFiles] = useState<File[]>([]);
  const exp = useMutation({
    mutationFn: async (kinds: string[]) => {
      const day = new Date().toISOString().slice(0, 10);
      const docs = await Promise.all(kinds.map(async (k) => [k, JSON.stringify(await get(`/v1/system/export/${k}`), null, 2)] as const));
      if (docs.length === 1) return save(`abacus-${docs[0][0]}-${day}.json`, new Blob([docs[0][1]], { type: "application/json" }));
      const zip = new JSZip();
      docs.forEach(([k, text]) => zip.file(`abacus-${k}-${day}.json`, text));
      save(`abacus-export-${day}.zip`, await zip.generateAsync({ type: "blob" }));
    },
    onError: (e) => notifyError(e, "Export failed"),
  });
  const imp = useMutation({
    mutationFn: async () => {
      const docs = await readExports(files);
      const bad = docs.find((d) => !allowed.some((k) => k.kind === d.doc?.kind));
      if (bad) throw new Error(`${bad.name} is not an Abacus export you can import`);
      docs.sort((x, y) => IMPORT_ORDER.indexOf(x.doc.kind) - IMPORT_ORDER.indexOf(y.doc.kind));
      const done: string[] = [];
      for (const d of docs) {
        try {
          const r = await post<{ imported: Record<string, number> }>(`/v1/system/import/${d.doc.kind}`, d.doc);
          done.push(...Object.entries(r.imported).map(([t, n]) => `${t}: ${n}`));
        } catch (e) {
          // earlier files are already committed; say so
          throw new Error(`${d.name}: ${e instanceof Error ? e.message : e}${done.length ? ` (already imported: ${done.join(", ")})` : ""}`);
        }
      }
      return done;
    },
    onSuccess: (done) => {
      notifyOk(done.join(", "), "Imported");
      setFiles([]);
      void qc.invalidateQueries();
    },
    onError: (e) => notifyError(e, "Import failed"),
  });
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Export / import</Title>
        <Text size="sm" c="dimmed">
          Tick one or more kinds to export. One kind downloads as a JSON file, several download as a zip of JSON files. Import takes JSON files or zips, several at once, parents first.
          Rows with the same id are overwritten; each file is all or nothing. Access-log data and passkeys are not included.
        </Text>
        <Checkbox.Group value={picked} onChange={setPicked}>
          <Stack gap="xs">
            {KINDS.map((k) => (
              <Checkbox key={k.kind} value={k.kind} disabled={!allowed.includes(k)} label={k.label} description={k.hint} />
            ))}
          </Stack>
        </Checkbox.Group>
        <Group>
          <Button variant="default" size="xs" leftSection={<IconDownload size={14} />} disabled={!picked.length} loading={exp.isPending} onClick={() => exp.mutate(KINDS.map((k) => k.kind).filter((k) => picked.includes(k)))}>
            Export selected
          </Button>
        </Group>
        <Group gap="xs" wrap="nowrap">
          <FileInput multiple clearable size="xs" w={320} accept="application/json,.json,application/zip,.zip" placeholder="Choose JSON or zip files" value={files} onChange={setFiles} />
          <Button size="xs" leftSection={<IconUpload size={14} />} disabled={!files.length} loading={imp.isPending} onClick={() => window.confirm(`Import ${files.length} file${files.length === 1 ? "" : "s"}? Existing rows with the same id are overwritten.`) && imp.mutate()}>
            Import
          </Button>
        </Group>
      </Stack>
    </Card>
  );
}

/** Deletes rows older than the days to keep. `min` is the fewest days the server accepts for this log. */
function Truncate({ log, path, min, note }: { log: string; path: string; min: number; note: string }) {
  const [days, setDays] = useState<number>(30);
  const m = useMutation({
    mutationFn: () => post<{ deleted: number }>(path, { keep_days: days }),
    onSuccess: (r) => notifyOk(`${r.deleted} ${log} rows deleted.`),
    onError: (e) => notifyError(e, "Could not truncate"),
  });
  return (
    <Card padding="md">
      <Stack>
        <Title order={4}>Truncate {log}</Title>
        <Text size="sm" c="dimmed">{note}</Text>
        <Group align="flex-end">
          <NumberInput label="Days to keep" w={160} min={min} max={3650} value={days} onChange={(v) => setDays(Number(v) || 0)} />
          <Button color="red" leftSection={<IconTrash size={16} />} disabled={days < min} loading={m.isPending} onClick={() => window.confirm(days === 0 ? `Delete the entire ${log}?` : `Delete ${log} rows older than ${days} days?`) && m.mutate()}>Truncate</Button>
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
        <TextInput label="Name" placeholder="checkout-banner" value={name} onChange={(e) => setName(e.currentTarget.value)} data-autofocus />
        <Textarea label="Description" placeholder="What values this schema accepts" autosize minRows={2} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
        <SchemaFile onLoad={(sc, n) => { setText(JSON.stringify(sc, null, 2)); if (!name.trim()) setName(n); }} />
        <JsonInput label="Schema" placeholder={'{ "type": "object" }'} formatOnBlur autosize minRows={8} maxRows={20} validationError="Invalid JSON" value={text} onChange={setText} styles={{ input: { fontFamily: "monospace" } }} />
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

interface NetworkInfo {
  peer: string;
  forwarded_for: string[];
  trusted_hops: number;
  client_ip: string;
}
function ProxyHops() {
  // no-store + a unique query string: a CDN or browser cache must not answer for the server
  const net = useQuery({
    queryKey: ["system-network"],
    queryFn: () => get<NetworkInfo>(`/v1/system/network?_=${Date.now()}`, "no-store"),
    refetchOnWindowFocus: false,
    gcTime: 0,
  });
  const n = net.data;
  const chain = n?.forwarded_for ?? [];
  // which entry is the real client: the last one unless the admin says otherwise
  const [pick, setPick] = useState<number | null>(null);
  const idx = pick ?? chain.length - 1;
  const hops = chain.length ? chain.length - idx : 0;
  const fewer = !!n && n.trusted_hops > chain.length;
  return (
    <Card padding="md">
      <Stack>
        <Group justify="space-between">
          <Title order={4}>Proxy hops (client IP detection)</Title>
          <Button variant="light" size="xs" loading={net.isFetching} onClick={() => { setPick(null); void net.refetch(); }}>Check again</Button>
        </Group>
        <Text size="sm" c="dimmed">
          Abacus needs the caller's real address for access logs and API-key IP restrictions. Behind a reverse proxy or load balancer it reads it from <Code>X-Forwarded-For</Code>, and <Code>ABACUS_TRUSTED_PROXY_HOPS</Code> says how many of your own proxies sit in front. This page's own request is the sample, so open it the way your users reach abacus.
        </Text>
        {net.isError && <Alert color="red">{net.error.message}</Alert>}
        {n && (
          <Table withRowBorders={false} verticalSpacing={4}>
            <Table.Tbody>
              <Table.Tr><Table.Td w={240}>Connection comes from</Table.Td><Table.Td><Code>{n.peer}</Code></Table.Td></Table.Tr>
              <Table.Tr><Table.Td>X-Forwarded-For</Table.Td><Table.Td>{chain.length ? <Code>{chain.join(", ")}</Code> : <Text span c="dimmed">not sent</Text>}</Table.Td></Table.Tr>
              <Table.Tr><Table.Td>Current setting</Table.Td><Table.Td><Code>ABACUS_TRUSTED_PROXY_HOPS={n.trusted_hops}</Code></Table.Td></Table.Tr>
              <Table.Tr><Table.Td>Address abacus records for you</Table.Td><Table.Td><Code>{n.client_ip}</Code></Table.Td></Table.Tr>
            </Table.Tbody>
          </Table>
        )}
        {fewer && (
          <Alert color="yellow">
            The setting is {n!.trusted_hops} but this request carried only {chain.length} X-Forwarded-For entr{chain.length === 1 ? "y" : "ies"}. With too few entries abacus falls back to the connection address, which is your proxy's.
          </Alert>
        )}
        {n && chain.length === 0 && (
          <Alert color="blue" title="Suggested setting">
            <Code>ABACUS_TRUSTED_PROXY_HOPS=0</Code> : no proxy added X-Forwarded-For, so the connection address is the client. If a proxy is in front, make it send the header (nginx: <Code>proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;</Code>).
          </Alert>
        )}
        {n && chain.length > 0 && (
          <Alert color={hops === n.trusted_hops ? "green" : "blue"} title={hops === n.trusted_hops ? "Matches the current setting" : "Suggested setting"}>
            The last entry is almost always the client, as seen by the proxy next to abacus: <Code>ABACUS_TRUSTED_PROXY_HOPS={hops}</Code>
            {hops !== n.trusted_hops && ". Set it in .env and restart the API."}
            {chain.length > 1 && (
              <>
                <Text size="sm" mt="xs">If another of your proxies sits in front of that one, the last entry is that proxy instead. Click the real client's address:</Text>
                <Group gap="xs" mt={4}>
                  {chain.map((ip, i) => (
                    <Button key={`${ip}-${i}`} size="compact-xs" variant={i === idx ? "filled" : "light"} onClick={() => setPick(i)}>{ip}</Button>
                  ))}
                </Group>
              </>
            )}
            <Text size="xs" mt="xs">Never set more than the proxies you run: entries further left are supplied by the client and can be forged.</Text>
          </Alert>
        )}
      </Stack>
    </Card>
  );
}
export default function System() {
  const { isAdmin, user } = useAuth();
  if (!isAdmin) return <Text>Admins only.</Text>;
  return (
    <Stack>
      <PageHeader title="System" description="Namespaces, environments, tags, regions, country groups, plans, diagnostics, data export and import, access-log housekeeping and JSON Schemas." />
      <Tabs defaultValue="namespaces" keepMounted={false}>
        <Tabs.List>
          <Tabs.Tab value="namespaces">Namespaces</Tabs.Tab>
          <Tabs.Tab value="environments">Environments</Tabs.Tab>
          <Tabs.Tab value="tags">Tags</Tabs.Tab>
          <Tabs.Tab value="regions">Regions</Tabs.Tab>
          <Tabs.Tab value="countries">Country groups</Tabs.Tab>
          <Tabs.Tab value="plans">Plans</Tabs.Tab>
          <Tabs.Tab value="schemas">JSON Schemas</Tabs.Tab>
          <Tabs.Tab value="data">Export / import</Tabs.Tab>
          <Tabs.Tab value="notifications">Email notifications</Tabs.Tab>
          <Tabs.Tab value="maintenance">Maintenance</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="namespaces" pt="md"><Namespaces /></Tabs.Panel>
        <Tabs.Panel value="environments" pt="md"><Pipeline /></Tabs.Panel>
        <Tabs.Panel value="tags" pt="md"><Tags /></Tabs.Panel>
        <Tabs.Panel value="regions" pt="md"><Regions /></Tabs.Panel>
        <Tabs.Panel value="countries" pt="md"><CountryGroups /></Tabs.Panel>
        <Tabs.Panel value="plans" pt="md"><Plans /></Tabs.Panel>
        <Tabs.Panel value="schemas" pt="md"><Schemas /></Tabs.Panel>
        <Tabs.Panel value="data" pt="md"><Data /></Tabs.Panel>
        <Tabs.Panel value="notifications" pt="md"><Notifications /></Tabs.Panel>
        <Tabs.Panel value="maintenance" pt="md">
          <Stack>
            <ProxyHops />
            <Email />
            <Truncate log="access log" path="/v1/system/access-log/truncate" min={0} note="Deletes access-log rows older than the number of days to keep. 0 empties the log. This cannot be undone." />
            {user?.role === "super_admin" && <Truncate log="audit log" path="/v1/system/audit-log/truncate" min={7} note="Deletes audit entries older than the number of days to keep. The last 7 days are always kept. This cannot be undone." />}
          </Stack>
        </Tabs.Panel>
      </Tabs>
    </Stack>
  );
}
