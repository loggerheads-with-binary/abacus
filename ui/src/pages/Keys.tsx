import { Alert, Badge, Button, Card, Code, CopyButton, Group, Modal, NumberInput, Select, Stack, Switch, Table, TagsInput, Text, TextInput } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { IconCheck, IconCopy, IconKey, IconPlus } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, get, patch, post } from "../api";
import { EmptyState, PageHeader } from "../components/ui";
import { useAuth } from "../auth";
import { useEnvironments, useNamespaces } from "../hooks";
import type { ApiKey, KeyKind } from "../types";
import { describeScope, fmtTime, notifyError, notifyOk } from "../util";

function CreateKeyModal({ opened, onClose }: { opened: boolean; onClose: () => void }) {
  const { user } = useAuth();
  const qc = useQueryClient();
  const ns = useNamespaces();
  const envs = useEnvironments();
  const [name, setName] = useState("");
  const [namespaces, setNamespaces] = useState<string[]>([]);
  const [environments, setEnvironments] = useState<string[]>([]);
  const [write, setWrite] = useState(false);
  const [kind, setKind] = useState<Exclude<KeyKind, "access">>("service");
  const [days, setDays] = useState<number | string>(180);
  const [defNs, setDefNs] = useState<string | null>(null);
  const [defEnv, setDefEnv] = useState<string | null>(null);
  const [tags, setTags] = useState<string[]>(["frontend"]);
  const [ips, setIps] = useState<string[]>([]);
  const [token, setToken] = useState<string | null>(null);
  const p = user!.permissions;
  const scoped = kind === "service" || kind === "generator";
  const needsExpiry = kind === "user";
  const maxDays = kind === "user" ? 89 : undefined; // "3 months" is 89 days at the shortest
  const days_ = typeof days === "number" ? days : null;
  const m = useMutation({
    mutationFn: () =>
      post<{ token: string }>("/v1/keys", {
        name,
        kind,
        write: scoped && write,
        namespaces: scoped ? namespaces : undefined,
        environments: scoped && environments.length ? environments : undefined,
        expires_at: days_ ? new Date(Date.now() + days_ * 86400e3).toISOString() : undefined,
        default_namespace: defNs ?? undefined,
        default_environment: defEnv ?? undefined,
        tags: kind === "client" ? tags : undefined,
        allowed_ips: ips,
      }),
    onSuccess: (r) => {
      setToken(r.token);
      void qc.invalidateQueries({ queryKey: ["keys"] });
    },
    onError: (e) => notifyError(e, "Could not create key"),
  });
  const close = () => {
    setToken(null);
    setName("");
    setNamespaces([]);
    setEnvironments([]);
    setWrite(false);
    setKind("service");
    setDays(180);
    setDefNs(null);
    setDefEnv(null);
    setTags(["frontend"]);
    setIps([]);
    onClose();
  };
  return (
    <Modal opened={opened} onClose={close} title="New API key" size="lg">
      {token ? (
        <Stack>
          <Alert color="yellow" title="Copy it now">
            This is the only time the key is shown. Only its hash is stored.
          </Alert>
          <Group wrap="nowrap">
            <Code block style={{ flex: 1, wordBreak: "break-all" }}>
              {token}
            </Code>
            <CopyButton value={token}>
              {({ copied, copy }) => (
                <Button variant="light" onClick={copy} leftSection={copied ? <IconCheck size={16} /> : <IconCopy size={16} />}>
                  {copied ? "Copied" : "Copy"}
                </Button>
              )}
            </CopyButton>
          </Group>
          <Text size="xs" c="dimmed">
            Send it as <Code>Authorization: Bearer …</Code>.
            {kind === "generator" && <> Exchange it for a short-lived access key with <Code>POST /v1/access-tokens</Code>; it cannot call anything else.</>}
          </Text>
          <Group justify="flex-end">
            <Button onClick={close}>Done</Button>
          </Group>
        </Stack>
      ) : (
        <Stack>
          <Select
            label="Type"
            allowDeselect={false}
            value={kind}
            onChange={(v) => {
              const k = (v ?? "service") as typeof kind;
              setKind(k);
              setDays(k === "user" ? 30 : k === "service" ? 180 : "");
            }}
            data={[
              { value: "service", label: "Service: for a backend service" },
              { value: "user", label: "User: acts as you, expires within 3 months" },
              { value: "client", label: "Client-side: browsers and apps, reads tagged flags only" },
              { value: "generator", label: "Generator: mints 1-hour access keys" },
            ]}
          />
          <TextInput label="Name" description="For your reference, e.g. checkout-service" value={name} onChange={(e) => setName(e.currentTarget.value)} data-autofocus />
          {scoped && <TagsInput label="Namespaces" description="Press Enter after each." data={ns.data ?? []} value={namespaces} onChange={setNamespaces} />}
          {scoped && (
            <TagsInput
              label="Environments"
              description={`Empty = all of yours (${describeScope(p.environments)}).`}
              data={envs.data ?? []}
              value={environments}
              onChange={setEnvironments}
            />
          )}
          <Group grow>
            <Select label="Default namespace" description={kind === "client" ? undefined : "Optional"} clearable={kind !== "client"} data={ns.data ?? []} value={defNs} onChange={setDefNs} />
            <Select label="Default environment" description={kind === "client" ? undefined : "Optional"} clearable={kind !== "client"} data={envs.data ?? []} value={defEnv} onChange={setDefEnv} />
          </Group>
          <Text size="xs" c="dimmed" mt={-8}>Used when an evaluate call names no namespace or environment.</Text>
          {kind === "client" && <TagsInput label="Flag tags" description="Only flags with one of these tags can be read, one at a time. No listing." value={tags} onChange={setTags} />}
          <NumberInput
            label="Expires in (days)"
            description={kind === "service" ? "Up to 180 days is recommended." : needsExpiry ? "Required, 89 at most." : "Empty = never expires."}
            min={1}
            max={maxDays}
            allowDecimal={false}
            value={days}
            onChange={setDays}
          />
          {kind === "service" && (days_ === null || days_ > 180) && (
            <Alert color="yellow">Long-lived keys are riskier. Prefer 180 days or less and rotate.</Alert>
          )}
          <TagsInput label="Allowed IPs" description="Addresses or CIDRs, e.g. 203.0.113.7 or 10.0.0.0/8. Empty = any address." placeholder="Press Enter after each" value={ips} onChange={setIps} />
          {scoped && <Switch label="Can write" description="Otherwise the key can only evaluate and read." checked={write} disabled={!p.write} onChange={(e) => setWrite(e.currentTarget.checked)} />}
          <Text size="xs" c="dimmed">
            A key never has more access than you do
            {p.approval_envs.length > 0 && ` and carries your approval requirement for ${p.approval_envs.join(", ")}`}.
          </Text>
          <Group justify="flex-end">
            <Button variant="subtle" onClick={close}>
              Cancel
            </Button>
            <Button loading={m.isPending} disabled={!name.trim() || (scoped && namespaces.length === 0) || (needsExpiry && !days_) || (kind === "client" && (!defNs || !defEnv || tags.length === 0))} onClick={() => m.mutate()}>
              Create key
            </Button>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}

function EditKeyModal({ k, onClose }: { k: ApiKey | null; onClose: () => void }) {
  const qc = useQueryClient();
  const [days, setDays] = useState<number | string>("");
  const [ips, setIps] = useState<string[]>([]);
  const [seen, setSeen] = useState<string | null>(null);
  // reset the form whenever a different key is opened
  if (k && seen !== k.id) {
    setSeen(k.id);
    setDays("");
    setIps(k.allowed_ips);
  }
  const maxDays = k?.kind === "user" ? 89 : undefined;
  const ipsChanged = !!k && JSON.stringify(ips) !== JSON.stringify(k.allowed_ips);
  const days_ = typeof days === "number" ? days : null;
  const m = useMutation({
    mutationFn: () =>
      patch(`/v1/keys/${k!.id}`, {
        expires_at: days_ ? new Date(Date.now() + days_ * 86400e3).toISOString() : undefined,
        allowed_ips: ipsChanged ? ips : undefined,
      }),
    onSuccess: () => {
      notifyOk("Key updated");
      void qc.invalidateQueries({ queryKey: ["keys"] });
      setSeen(null);
      onClose();
    },
    onError: (e) => notifyError(e, "Could not update key"),
  });
  const close = () => {
    setSeen(null);
    onClose();
  };
  return (
    <Modal opened={!!k} onClose={close} title={k ? `Edit ${k.name}` : ""}>
      {k && (
        <Stack>
          <Text size="sm" c="dimmed">
            {k.kind} key, {k.expires_at ? `${k.expired ? "expired" : "expires"} ${fmtTime(k.expires_at)}` : "never expires"}.
          </Text>
          <NumberInput
            label="New expiry, in days from now"
            description={k.kind === "user" ? "89 days at most. Empty = keep the current expiry." : "Empty = keep the current expiry."}
            min={1}
            max={maxDays}
            allowDecimal={false}
            value={days}
            onChange={setDays}
          />
          <TagsInput label="Allowed IPs" description="Addresses or CIDRs. Empty = any address." placeholder="Press Enter after each" value={ips} onChange={setIps} />
          <Group justify="flex-end">
            <Button variant="subtle" onClick={close}>
              Cancel
            </Button>
            <Button loading={m.isPending} disabled={!days_ && !ipsChanged} onClick={() => m.mutate()}>
              Submit
            </Button>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}
export default function Keys() {
  const qc = useQueryClient();
  const [creating, c] = useDisclosure();
  const [editing, setEditing] = useState<ApiKey | null>(null);
  const q = useQuery({ queryKey: ["keys"], queryFn: () => get<ApiKey[]>("/v1/keys") });
  const revoke = useMutation({
    mutationFn: (id: string) => post(`/v1/keys/${id}/revoke`, {}),
    onSuccess: () => {
      notifyOk("Key revoked");
      void qc.invalidateQueries({ queryKey: ["keys"] });
    },
    onError: (e) => notifyError(e),
  });
  const remove = useMutation({
    mutationFn: (id: string) => del(`/v1/keys/${id}`),
    onSuccess: () => {
      notifyOk("Key deleted");
      void qc.invalidateQueries({ queryKey: ["keys"] });
    },
    onError: (e) => notifyError(e),
  });
  return (
    <Stack>
      <PageHeader
        title="API keys"
        description="Credentials for users, services, client-side apps and token generators. Keys are shown once, can expire, be restricted to IP ranges, and never exceed your own access."
        actions={
          <Button leftSection={<IconPlus size={16} />} onClick={c.open}>
            New key
          </Button>
        }
      />
      <Card p={0} style={{ overflowX: "auto" }}>
      <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Name</Table.Th>
            <Table.Th>Type</Table.Th>
            <Table.Th>Access</Table.Th>
            <Table.Th>Namespaces</Table.Th>
            <Table.Th>Environments</Table.Th>
            <Table.Th>Expires</Table.Th>
            <Table.Th>Created</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {(q.data ?? []).map((k) => (
            <Table.Tr key={k.id} opacity={k.revoked || k.expired ? 0.5 : 1} style={k.revoked ? undefined : { cursor: "pointer" }} onClick={() => !k.revoked && setEditing(k)}>
              <Table.Td fw={600}>{k.name}</Table.Td>
              <Table.Td>
                <Badge variant="outline" color="gray">{k.kind}</Badge>
                {k.kind === "client" && <Text size="xs" c="dimmed">tags: {k.tags.join(", ")}</Text>}
                {k.allowed_ips.length > 0 && <Text size="xs" c="dimmed" title={k.allowed_ips.join(", ")}>{k.allowed_ips.length} allowed IP{k.allowed_ips.length > 1 ? "s" : ""}</Text>}
              </Table.Td>
              <Table.Td>
                <Badge variant="light" color={k.role === "read" ? "gray" : "blue"}>
                  {k.role === "read" ? "read only" : k.role}
                </Badge>
                {k.approval_envs.length > 0 && (
                  <Text size="xs" c="yellow.8">
                    approval: {describeScope(k.approval_envs)}
                  </Text>
                )}
              </Table.Td>
              <Table.Td>
                {k.kind === "user" ? <Text size="xs" c="dimmed">as {k.created_by}</Text> : describeScope(k.namespaces)}
                {k.default_namespace && <Text size="xs" c="dimmed">default: {k.default_namespace}</Text>}
              </Table.Td>
              <Table.Td>
                {k.kind === "user" ? <Text size="xs" c="dimmed">as {k.created_by}</Text> : describeScope(k.environments)}
                {k.default_environment && <Text size="xs" c="dimmed">default: {k.default_environment}</Text>}
              </Table.Td>
              <Table.Td>
                {k.expires_at ? (
                  <Text size="xs" c={k.expired ? "red" : "dimmed"}>{k.expired ? "expired " : ""}{fmtTime(k.expires_at)}</Text>
                ) : (
                  <Text size="xs" c="dimmed">never</Text>
                )}
              </Table.Td>
              <Table.Td>
                <Text size="xs" c="dimmed">
                  {fmtTime(k.created_at)}
                  {k.created_by && ` by ${k.created_by}`}
                </Text>
              </Table.Td>
              <Table.Td>
                <Group gap={4} wrap="nowrap" onClick={(e) => e.stopPropagation()}>
                  {k.revoked ? (
                    <Badge color="red" variant="light">
                      revoked
                    </Badge>
                  ) : (
                    <Button size="compact-xs" variant="subtle" color="red" loading={revoke.isPending && revoke.variables === k.id} onClick={() => window.confirm(`Revoke ${k.name}? Services using it stop working.`) && revoke.mutate(k.id)}>
                      Revoke
                    </Button>
                  )}
                  <Button size="compact-xs" variant="subtle" color="gray" loading={remove.isPending && remove.variables === k.id} onClick={() => window.confirm(`Delete ${k.name} permanently? This cannot be undone.`) && remove.mutate(k.id)}>
                    Delete
                  </Button>
                </Group>
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {q.data?.length === 0 && (
        <EmptyState icon={IconKey} title="No API keys yet" text="Create a key for each service that needs to evaluate flags, so you can revoke them independently." action={<Button leftSection={<IconPlus size={16} />} onClick={c.open}>New key</Button>} />
      )}
      </Card>
      <CreateKeyModal opened={creating} onClose={c.close} />
      <EditKeyModal k={editing} onClose={() => setEditing(null)} />
    </Stack>
  );
}
