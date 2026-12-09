import { Accordion, Badge, Button, Card, Code, Group, Modal, Paper, Progress, SegmentedControl, Stack, Table, Text, Textarea, TextInput, Timeline } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconChecklist, IconSearch } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { post } from "../api";
import { ApprovalRoute, EmptyState, PageHeader, ago } from "../components/ui";
import { useAuth } from "../auth";
import { usePaged } from "../hooks";
import { Pager } from "../components/kit/Pager";
import type { ApprovalRequest } from "../types";
import { covers, fmtTime, notifyError, notifyOk } from "../util";

const color = { pending: "yellow", approved: "teal", rejected: "red", cancelled: "gray" } as const;

export function ApprovalDetail({ a, onClose }: { a: ApprovalRequest; onClose: () => void }) {
  const { user, isAdmin } = useAuth();
  const qc = useQueryClient();
  const [reason, setReason] = useState("");
  const perms = user!.permissions;
  const me = `user:${user!.username}`;
  const mine = a.requested_by === me;
  const already = a.decisions.find((d) => d.by === me);
  // mirrors the server rule (the requester may approve their own request); the server still enforces it
  const eligible = perms.write && covers(perms.namespaces, a.namespace) && covers(perms.environments, a.to) && !covers(perms.approval_envs, a.to);
  const canDecide = a.status === "pending" && eligible && !already;
  const canCancel = a.status === "pending" && (mine || isAdmin) && !already;
  const act = useMutation({
    mutationFn: (verb: "approve" | "reject" | "cancel") => post<{ status: string; approved?: number; required?: number }>(`/v1/approvals/${a.id}/${verb}`, { reason: reason.trim() }),
    onSuccess: (r, verb) => {
      if (verb === "approve" && r.status === "pending") notifyOk(`${r.approved} of ${r.required} approvals`, "Approval recorded");
      else notifyOk(verb === "approve" ? "Approved and applied" : verb === "reject" ? "Rejected" : "Cancelled");
      void qc.invalidateQueries({ queryKey: ["approvals"] });
      void qc.invalidateQueries({ queryKey: ["flag"] });
      void qc.invalidateQueries({ queryKey: ["flags"] });
      onClose();
    },
    onError: (e) => notifyError(e),
  });
  const busy = (v: string) => act.isPending && act.variables === v;
  const noReason = !reason.trim();
  return (
    <Stack>
      <Group gap="xs">
        <Badge color={color[a.status]}>{a.status}</Badge>
        <Text size="sm">
          {a.namespace}: <ApprovalRoute a={a} />
        </Text>
      </Group>
      <Text size="sm" c="dimmed">
        Requested by {a.requested_by} {ago(a.created_at)}
      </Text>
      <Paper withBorder p="sm" radius="md">
        <Text size="xs" c="dimmed" fw={700} tt="uppercase">
          Reason
        </Text>
        <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
          {a.reason || "(none given)"}
        </Text>
      </Paper>

      <div>
        <Group justify="space-between" mb={4}>
          <Text size="sm" fw={600}>
            Approvals
          </Text>
          <Text size="sm" c="dimmed">
            {a.approved} of {a.required}
          </Text>
        </Group>
        <Progress value={Math.min(100, (a.approved / Math.max(1, a.required)) * 100)} color={a.status === "rejected" ? "red" : "teal"} size="sm" radius="xl" />
      </div>
      {a.decisions.length > 0 && (
        <Timeline active={a.decisions.length} bulletSize={16} lineWidth={2}>
          {a.decisions.map((d) => (
            <Timeline.Item key={d.by} color={d.decision === "approve" ? "teal" : d.decision === "reject" ? "red" : "gray"} title={<Text size="sm" fw={600}>{d.by} {d.decision === "approve" ? "approved" : d.decision === "reject" ? "rejected" : "cancelled"}</Text>}>
              <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>{d.reason}</Text>
              <Text size="xs" c="dimmed">{ago(d.at)}</Text>
            </Timeline.Item>
          ))}
        </Timeline>
      )}

      <Text size="sm" c="dimmed">The final approval applies the configs below to {a.to}{a.from === a.to ? " as a rollback" : ""}. It fails if {a.to} changed since this was requested.</Text>
      <Accordion variant="contained" multiple>
        {a.changes.map((c) => (
          <Accordion.Item key={c.flag} value={c.flag}>
            <Accordion.Control>
              {c.flag}{" "}
              <Text span size="xs" c="dimmed">
                (replaces {c.expected_version === 0 ? "nothing: new in " + a.to : `${a.to} v${c.expected_version}`})
              </Text>
            </Accordion.Control>
            <Accordion.Panel>
              <Code block>{JSON.stringify(c.config, null, 2)}</Code>
            </Accordion.Panel>
          </Accordion.Item>
        ))}
      </Accordion>

      {a.status === "pending" && (canDecide || canCancel) && (
        <>
          <Textarea label="Your reason" description="Required for approving, rejecting or cancelling." placeholder="Add context for the requester" required autosize minRows={2} maxLength={1000} value={reason} onChange={(e) => setReason(e.currentTarget.value)} />
          <Group justify="flex-end">
            {canCancel && (
              <Button variant="subtle" color="gray" disabled={noReason} loading={busy("cancel")} onClick={() => act.mutate("cancel")}>
                Cancel request
              </Button>
            )}
            {canDecide && (
              <>
                <Button variant="light" color="red" disabled={noReason} loading={busy("reject")} onClick={() => act.mutate("reject")}>
                  Reject
                </Button>
                <Button color="teal" disabled={noReason} loading={busy("approve")} onClick={() => act.mutate("approve")}>
                  {a.approved + 1 >= a.required ? "Approve and apply" : "Approve"}
                </Button>
              </>
            )}
          </Group>
          {mine && canDecide && (
            <Text size="xs" c="dimmed">
              You requested this, and you may approve it too: it counts as one of the {a.required}.
            </Text>
          )}
        </>
      )}
      {a.status === "pending" && !canDecide && !canCancel && (
        <Text size="sm" c="dimmed">
          {already ? "You have already decided this request." : "You can't decide this request."}
        </Text>
      )}
    </Stack>
  );
}

export default function Approvals() {
  const [status, setStatus] = useState("pending");
  const [search, setSearch] = useState("");
  const [term] = useDebouncedValue(search.trim(), 300);
  const [perPage, setPerPage] = useState(25);
  // the server filters by status and search, and cuts the pages
  const q = usePaged<ApprovalRequest>("approvals", "/v1/approvals", { status: status === "all" ? undefined : status, q: term }, { perPage, refetchMs: 20_000 });
  const [open, setOpen] = useState<ApprovalRequest | null>(null);
  return (
    <Stack>
      <PageHeader title="Approvals" description="Promotions and rollbacks of protected environments wait here for a second person to review and approve." actions={<SegmentedControl value={status} onChange={setStatus} data={["pending", "approved", "rejected", "cancelled", "all"]} />} />
      <TextInput w={{ base: "100%", sm: 320 }} placeholder="Search by namespace, environment or requester…" aria-label="Search approvals" leftSection={<IconSearch size={16} />} value={search} onChange={(e) => setSearch(e.currentTarget.value)} />
      <Card p={0} style={{ overflowX: "auto" }}>
      <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md">
        <Table.Thead>
          <Table.Tr>
            <Table.Th>Request</Table.Th>
            <Table.Th>Flags</Table.Th>
            <Table.Th>Requested by</Table.Th>
            <Table.Th>Approvals</Table.Th>
            <Table.Th>When</Table.Th>
            <Table.Th>Status</Table.Th>
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {(q.data?.items ?? []).map((a) => (
            <Table.Tr key={a.id} style={{ cursor: "pointer" }} onClick={() => setOpen(a)}>
              <Table.Td>
                {a.namespace}: <ApprovalRoute a={a} />
              </Table.Td>
              <Table.Td>{a.changes.map((c) => c.flag).join(", ")}</Table.Td>
              <Table.Td>{a.requested_by}</Table.Td>
              <Table.Td>{a.status === "pending" ? `${a.approved} of ${a.required}` : ""}</Table.Td>
              <Table.Td title={fmtTime(a.created_at)}>{ago(a.created_at)}</Table.Td>
              <Table.Td>
                <Badge color={color[a.status]} variant="light">
                  {a.status}
                </Badge>
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {q.data?.total === 0 && (term ? <EmptyState icon={IconSearch} title="No matching requests" text="Try a different search." /> : <EmptyState icon={IconChecklist} title={status === "pending" ? "You're all caught up" : "Nothing here"} text={status === "pending" ? "No promotions are waiting for approval." : "No requests with this status."} />)}
      </Card>
      <Pager data={q.data} page={q.page} onPage={q.setPage} perPage={perPage} onPerPage={setPerPage} noun="requests" />
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.from === open?.to ? "Rollback request" : "Promotion request"} size="lg">
        {open && <ApprovalDetail a={open} onClose={() => setOpen(null)} />}
      </Modal>
    </Stack>
  );
}
