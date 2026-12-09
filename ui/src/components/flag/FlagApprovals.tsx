import { Badge, Card, Modal, Table, Text } from "@mantine/core";
import { IconChecklist } from "@tabler/icons-react";
import { useState } from "react";
import { useApprovals } from "../../hooks";
import { ApprovalDetail } from "../../pages/Approvals";
import type { ApprovalRequest, Flag } from "../../types";
import { ApprovalRoute, EmptyState, ago } from "../ui";

const color = { pending: "yellow", approved: "teal", rejected: "red", cancelled: "gray" } as const;

/** Promotion requests that include this flag and move into or out of this environment. */
export function FlagApprovals({ flag, env }: { flag: Flag; env: string }) {
  const q = useApprovals("all", 20_000);
  const [open, setOpen] = useState<ApprovalRequest | null>(null);
  const rows = (q.data ?? []).filter((a) => a.namespace === flag.namespace && (a.to === env || a.from === env) && a.changes.some((c) => c.flag === flag.key));
  if (q.isError) return <Text c="red">{q.error.message}</Text>;
  if (q.data && rows.length === 0) {
    return <EmptyState icon={IconChecklist} title="No requests" text={`Nothing has been requested for ${flag.key} to or from ${env}. Promotions and rollbacks of environments that need approval appear here.`} />;
  }
  return (
    <>
      <Card p={0} style={{ overflowX: "auto" }}>
        <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md" miw={720}>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Request</Table.Th>
              <Table.Th>Reason</Table.Th>
              <Table.Th>Requested by</Table.Th>
              <Table.Th>Approvals</Table.Th>
              <Table.Th>When</Table.Th>
              <Table.Th>Status</Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {rows.map((a) => (
              <Table.Tr key={a.id} style={{ cursor: "pointer" }} onClick={() => setOpen(a)}>
                <Table.Td>
                  <ApprovalRoute a={a} />
                </Table.Td>
                <Table.Td maw={260}>
                  <Text size="sm" truncate>
                    {a.reason || "–"}
                  </Text>
                </Table.Td>
                <Table.Td>{a.requested_by}</Table.Td>
                <Table.Td>
                  {a.approved} of {a.required}
                </Table.Td>
                <Table.Td title={new Date(a.created_at).toLocaleString()} style={{ whiteSpace: "nowrap" }}>{ago(a.created_at)}</Table.Td>
                <Table.Td>
                  <Badge variant="light" color={color[a.status]} style={{ flexShrink: 0 }}>
                    {a.status}
                  </Badge>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Card>
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.from === open?.to ? "Rollback request" : "Promotion request"} size="lg">
        {open && <ApprovalDetail a={open} onClose={() => setOpen(null)} />}
      </Modal>
    </>
  );
}
