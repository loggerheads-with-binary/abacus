import { Badge, Button, Card, Group, Modal, Select, Skeleton, Stack, Table, Text, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconHistory, IconSearch } from "@tabler/icons-react";
import { useState } from "react";
import { JsonDiff } from "../components/JsonDiff";
import { Pager } from "../components/kit/Pager";
import { usePaged } from "../hooks";
import { EmptyState, PageHeader, ago } from "../components/ui";
import { useAuth } from "../auth";
import { useNs } from "../ns";
import type { AuditEntry } from "../types";
import { fmtTime } from "../util";

export default function Audit() {
  const { isAdmin } = useAuth();
  const { ns, namespaces } = useNs();
  const [scope, setScope] = useState<string>(isAdmin ? "*" : ns);
  const [open, setOpen] = useState<AuditEntry | null>(null);
  const [search, setSearch] = useState("");
  const [term] = useDebouncedValue(search.trim(), 300);
  const [sort, setSort] = useState("-id");
  const [perPage, setPerPage] = useState(50);
  // the server filters, sorts and cuts the pages
  const q = usePaged<AuditEntry>("audit", "/v1/audit", { namespace: scope === "*" ? undefined : scope, q: term, sort }, { perPage });
  return (
    <Stack>
      <PageHeader title="Audit log" description="Every change, who made it, and what it was before and after." actions={<Select
          w={220}
          allowDeselect={false}
          data={[...(isAdmin ? [{ value: "*", label: "All namespaces and system events" }] : []), ...namespaces.map((n) => ({ value: n, label: n }))]}
          value={scope}
          onChange={(v) => v && setScope(v)}
        />} />
      <Group justify="space-between" gap="sm">
        <TextInput w={{ base: "100%", sm: 320 }} placeholder="Search by who, action, flag or environment…" aria-label="Search the audit log" leftSection={<IconSearch size={16} />} value={search} onChange={(e) => setSearch(e.currentTarget.value)} />
        <Select w={170} aria-label="Sort by" allowDeselect={false} data={[{ value: "-id", label: "Newest first" }, { value: "id", label: "Oldest first" }]} value={sort} onChange={(v) => v && setSort(v)} />
      </Group>
      {q.isError && <Text c="red">{q.error.message}</Text>}
      <Card p={0} style={{ overflowX: "auto" }}>
      <Table highlightOnHover verticalSpacing="xs" horizontalSpacing="md">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Time</Table.Th>
            <Table.Th>Who</Table.Th>
            <Table.Th>Action</Table.Th>
            <Table.Th>Target</Table.Th>
            <Table.Th />
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {(q.data?.items ?? []).map((a) => (
            <Table.Tr key={a.id}>
              <Table.Td>
                <Text size="xs" title={fmtTime(a.ts)}>{ago(a.ts)}</Text>
              </Table.Td>
              <Table.Td>{a.actor}</Table.Td>
              <Table.Td>
                <Badge variant="light" color="gray" tt="none">
                  {a.action}
                </Badge>
              </Table.Td>
              <Table.Td>{[a.namespace, a.flag, a.env].filter(Boolean).join(" / ")}</Table.Td>
              <Table.Td>
                {(a.old != null || a.new != null) && (
                  <Button size="compact-xs" variant="subtle" onClick={() => setOpen(a)}>
                    Details
                  </Button>
                )}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {q.isLoading && (
        <Stack p="md" gap="sm">
          {[0, 1, 2, 3].map((i) => (
            <Skeleton key={i} h={22} />
          ))}
        </Stack>
      )}
      {q.data?.total === 0 && <EmptyState icon={term ? IconSearch : IconHistory} title={term ? "No matching entries" : "No activity yet"} text={term ? "Try a different search." : "Changes will be recorded here."} />}
      </Card>
      <Pager data={q.data} page={q.page} onPage={q.setPage} perPage={perPage} onPerPage={setPerPage} noun="entries" />
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.action} size="xl">
        {open && <JsonDiff before={open.old} after={open.new} />}
      </Modal>
    </Stack>
  );
}
