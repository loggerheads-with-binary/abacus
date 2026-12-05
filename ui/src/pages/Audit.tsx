import { Badge, Button, Card, Code, Modal, Select, SimpleGrid, Stack, Table, Text } from "@mantine/core";
import { IconHistory } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { get } from "../api";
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
  const q = useQuery({
    queryKey: ["audit", scope],
    queryFn: () => get<AuditEntry[]>(`/v1/audit?limit=200${scope === "*" ? "" : `&namespace=${scope}`}`),
  });
  return (
    <Stack>
      <PageHeader title="Audit log" description="Every change, who made it, and what it was before and after." actions={<Select
          w={220}
          allowDeselect={false}
          data={[...(isAdmin ? [{ value: "*", label: "All namespaces and system events" }] : []), ...namespaces.map((n) => ({ value: n, label: n }))]}
          value={scope}
          onChange={(v) => v && setScope(v)}
        />} />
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
          {(q.data ?? []).map((a) => (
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
      {q.data?.length === 0 && <EmptyState icon={IconHistory} title="No activity yet" text="Changes will be recorded here." />}
      </Card>
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.action} size="xl">
        {open && (
          <SimpleGrid cols={2}>
            <div>
              <Text size="xs" c="dimmed" mb={4}>
                Before
              </Text>
              <Code block>{open.old != null ? JSON.stringify(open.old, null, 2) : "(none)"}</Code>
            </div>
            <div>
              <Text size="xs" c="dimmed" mb={4}>
                After
              </Text>
              <Code block>{open.new != null ? JSON.stringify(open.new, null, 2) : "(none)"}</Code>
            </div>
          </SimpleGrid>
        )}
      </Modal>
    </Stack>
  );
}
