import { Alert, Badge, Button, Card, Code, CopyButton, Group, Modal, Stack, Switch, Table, TagsInput, Text, TextInput } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { IconCheck, IconCopy, IconKey, IconPlus } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, get, post } from "../api";
import { EmptyState, PageHeader } from "../components/ui";
import { useAuth } from "../auth";
import { useEnvironments, useNamespaces } from "../hooks";
import type { ApiKey } from "../types";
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
  const [token, setToken] = useState<string | null>(null);
  const p = user!.permissions;
  const m = useMutation({
    mutationFn: () => post<{ token: string }>("/v1/keys", { name, write, namespaces, environments: environments.length ? environments : undefined }),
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
          </Text>
          <Group justify="flex-end">
            <Button onClick={close}>Done</Button>
          </Group>
        </Stack>
      ) : (
        <Stack>
          <TextInput label="Name" description="For your reference, e.g. checkout-service" value={name} onChange={(e) => setName(e.currentTarget.value)} data-autofocus />
          <TagsInput label="Namespaces" description="Press Enter after each." data={ns.data ?? []} value={namespaces} onChange={setNamespaces} />
          <TagsInput
            label="Environments"
            description={`Empty = all of yours (${describeScope(p.environments)}).`}
            data={envs.data ?? []}
            value={environments}
            onChange={setEnvironments}
          />
          <Switch label="Can write" description="Otherwise the key can only evaluate and read." checked={write} disabled={!p.write} onChange={(e) => setWrite(e.currentTarget.checked)} />
          <Text size="xs" c="dimmed">
            A key never has more access than you do
            {p.approval_envs.length > 0 && ` and carries your approval requirement for ${p.approval_envs.join(", ")}`}.
          </Text>
          <Group justify="flex-end">
            <Button variant="subtle" onClick={close}>
              Cancel
            </Button>
            <Button loading={m.isPending} disabled={!name.trim() || namespaces.length === 0} onClick={() => m.mutate()}>
              Create key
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
  const q = useQuery({ queryKey: ["keys"], queryFn: () => get<ApiKey[]>("/v1/keys") });
  const revoke = useMutation({
    mutationFn: (id: string) => del(`/v1/keys/${id}`),
    onSuccess: () => {
      notifyOk("Key revoked");
      void qc.invalidateQueries({ queryKey: ["keys"] });
    },
    onError: (e) => notifyError(e),
  });
  return (
    <Stack>
      <PageHeader
        title="API keys"
        description="Credentials for services that evaluate flags. Keys are shown once, scoped to namespaces and environments, and never exceed your own access."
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
            <Table.Th>Access</Table.Th>
            <Table.Th>Namespaces</Table.Th>
            <Table.Th>Environments</Table.Th>
            <Table.Th>Created</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {(q.data ?? []).map((k) => (
            <Table.Tr key={k.id} opacity={k.revoked ? 0.5 : 1}>
              <Table.Td fw={600}>{k.name}</Table.Td>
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
              <Table.Td>{describeScope(k.namespaces)}</Table.Td>
              <Table.Td>{describeScope(k.environments)}</Table.Td>
              <Table.Td>
                <Text size="xs" c="dimmed">
                  {fmtTime(k.created_at)}
                  {k.created_by && ` by ${k.created_by}`}
                </Text>
              </Table.Td>
              <Table.Td>
                {k.revoked ? (
                  <Badge color="red" variant="light">
                    revoked
                  </Badge>
                ) : (
                  <Button size="compact-xs" variant="subtle" color="red" loading={revoke.isPending && revoke.variables === k.id} onClick={() => window.confirm(`Revoke ${k.name}? Services using it stop working.`) && revoke.mutate(k.id)}>
                    Revoke
                  </Button>
                )}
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
    </Stack>
  );
}
