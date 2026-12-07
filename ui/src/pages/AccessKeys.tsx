import { Alert, Badge, Button, Card, Group, SegmentedControl, Skeleton, Stack, Table, Text, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconClockHour4, IconSearch } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { post } from "../api";
import { EmptyState, PageHeader } from "../components/ui";
import { Pager } from "../components/kit/Pager";
import { usePaged } from "../hooks";
import type { AccessKey } from "../types";
import { describeScope, fmtTime, notifyError, notifyOk } from "../util";

type Status = "active" | "expired" | "revoked" | "all";

export default function AccessKeys() {
  const qc = useQueryClient();
  const [status, setStatus] = useState<Status>("active");
  const [search, setSearch] = useState("");
  const [perPage, setPerPage] = useState(25);
  const [term] = useDebouncedValue(search.trim(), 300);
  const q = usePaged<AccessKey>("access-keys", "/v1/access-keys", { status, q: term }, { perPage, refetchMs: 15000 });
  const revoke = useMutation({
    mutationFn: (id: string) => post(`/v1/access-keys/${id}/revoke`, {}),
    onSuccess: () => {
      notifyOk("Access key revoked");
      void qc.invalidateQueries({ queryKey: ["access-keys"] });
    },
    onError: (e) => notifyError(e),
  });
  const shown = q.data?.items ?? [];
  return (
    <Stack>
      <PageHeader
        title="Access keys"
        description="Short-lived keys minted by generator keys. They expire on their own; revoke one here to stop it now. Revoking or deleting a generator on the API keys page ends all of its access keys. Expired keys are kept until the access log is truncated on the System page, which also removes the ones that expired before its cutoff."
      />
      <Group justify="space-between" gap="sm">
        <TextInput w={{ base: "100%", sm: 300 }} placeholder="Search by generator or owner…" aria-label="Search access keys" leftSection={<IconSearch size={16} />} value={search} onChange={(e) => setSearch(e.currentTarget.value)} />
        <SegmentedControl
          aria-label="Key status"
          value={status}
          onChange={(v) => setStatus(v as Status)}
          data={[
            { value: "active", label: "Active" },
            { value: "expired", label: "Expired" },
            { value: "revoked", label: "Revoked" },
            { value: "all", label: "All" },
          ]}
        />
      </Group>
      {q.isError && <Alert color="red" title="Could not load access keys">{q.error.message}</Alert>}
      <Card p={0} style={{ overflowX: "auto" }}>
        <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md">
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Generator</Table.Th>
              <Table.Th>Access</Table.Th>
              <Table.Th>Namespaces</Table.Th>
              <Table.Th>Environments</Table.Th>
              <Table.Th>Minted</Table.Th>
              <Table.Th>Expires</Table.Th>
              <Table.Th>Last used</Table.Th>
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {shown.map((k) => {
              const dead = k.revoked || k.generator_revoked || k.expired;
              return (
                <Table.Tr key={k.id} opacity={dead ? 0.5 : 1}>
                  <Table.Td fw={600}>
                    {k.generator_name}
                    {k.created_by && <Text size="xs" c="dimmed">owner: {k.created_by}</Text>}
                  </Table.Td>
                  <Table.Td>
                    <Badge variant="light" color={k.role === "read" ? "gray" : "blue"}>{k.role === "read" ? "read only" : k.role}</Badge>
                  </Table.Td>
                  <Table.Td>{describeScope(k.namespaces)}</Table.Td>
                  <Table.Td>{describeScope(k.environments)}</Table.Td>
                  <Table.Td><Text size="xs" c="dimmed">{fmtTime(k.created_at)}</Text></Table.Td>
                  <Table.Td><Text size="xs" c={k.expired ? "red" : "dimmed"}>{k.expired ? "expired " : ""}{fmtTime(k.expires_at)}</Text></Table.Td>
                  <Table.Td>
                    {k.last_used ? <Text size="xs" c="dimmed">{fmtTime(k.last_used)}</Text> : <Text size="xs" c="dimmed">never</Text>}
                    {k.calls > 0 && <Text size="xs" c="dimmed" title={k.ips ?? undefined}>{k.calls} call{k.calls > 1 ? "s" : ""}{k.ips ? `, ${k.ips.split(",").length}${k.ips.length >= 200 ? "+" : ""} IP${k.ips.includes(",") ? "s" : ""}` : ""}</Text>}
                  </Table.Td>
                  <Table.Td>
                    {k.revoked || k.generator_revoked ? (
                      <Badge color="red" variant="light">{k.revoked ? "revoked" : "generator revoked"}</Badge>
                    ) : k.expired ? null : (
                      <Button size="compact-xs" variant="subtle" color="red" loading={revoke.isPending && revoke.variables === k.id} onClick={() => window.confirm(`Revoke this access key from ${k.generator_name}? Clients holding it stop working now.`) && revoke.mutate(k.id)}>
                        Revoke
                      </Button>
                    )}
                  </Table.Td>
                </Table.Tr>
              );
            })}
          </Table.Tbody>
        </Table>
        {q.isLoading && (
          <Stack p="md" gap="sm">
            {[0, 1, 2].map((i) => <Skeleton key={i} h={28} />)}
          </Stack>
        )}
        {q.data?.total === 0 && (
          <EmptyState icon={IconClockHour4} title="No access keys" text={status === "active" && !term ? "Keys appear here when a generator key mints one with POST /v1/access-tokens." : "Nothing fits these filters."} />
        )}
      </Card>
      <Pager data={q.data} page={q.page} onPage={q.setPage} perPage={perPage} onPerPage={setPerPage} noun="access keys" />
    </Stack>
  );
}
