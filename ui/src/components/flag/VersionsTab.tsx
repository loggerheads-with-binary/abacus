import { Badge, Button, Card, Divider, Group, Loader, Modal, Stack, Table, Text, Textarea, TextInput } from "@mantine/core";
import { IconArrowBackUp, IconHistory, IconMessage } from "@tabler/icons-react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { get, post, put } from "../../api";
import { useAuth } from "../../auth";
import { JsonDiff } from "../JsonDiff";
import type { EnvConfig, Flag, FlagVersion, VersionComment } from "../../types";
import { notifyError, notifyOk } from "../../util";
import { EmptyState, ago } from "../ui";

interface Props {
  flag: Flag;
  env: string;
}

/** Every saved version of this flag in one environment: name it, comment on it, or roll the environment back to it. */
export function VersionsTab({ flag, env }: Props) {
  const base = `/v1/namespaces/${flag.namespace}/flags/${flag.key}/envs/${env}/versions`;
  const [open, setOpen] = useState<FlagVersion | null>(null);
  const q = useQuery({ queryKey: ["flag-versions", flag.namespace, flag.key, env], queryFn: () => get<{ versions: FlagVersion[]; can_roll_back: boolean; needs_approval: boolean }>(base) });
  if (q.isError) return <Text c="red">{q.error.message}</Text>;
  if (!q.data) return <Loader size="sm" />;
  const { versions, can_roll_back, needs_approval } = q.data;
  if (versions.length === 0) return <EmptyState icon={IconHistory} title="No versions yet" text={`${flag.key} has no saved configuration in ${env}.`} />;
  const current = versions.find((v) => v.current);
  return (
    <>
      <Card p={0} style={{ overflowX: "auto" }}>
        <Table highlightOnHover verticalSpacing="sm" horizontalSpacing="md" miw={640}>
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Version</Table.Th>
              <Table.Th>Name</Table.Th>
              <Table.Th>Also in</Table.Th>
              <Table.Th>Applied here</Table.Th>
              <Table.Th />
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {versions.map((v) => (
              <Table.Tr key={v.version} style={{ cursor: "pointer" }} onClick={() => setOpen(v)}>
                <Table.Td>
                  <Group gap={6} wrap="nowrap">
                    <Text fw={600}>v{v.version}</Text>
                    {v.current && (
                      <Badge size="xs" color="teal" variant="light">
                        current
                      </Badge>
                    )}
                  </Group>
                </Table.Td>
                <Table.Td>{v.name ?? <Text span c="dimmed">—</Text>}</Table.Td>
                <Table.Td>
                  {v.also_in.length ? (
                    <Group gap={4}>
                      {v.also_in.map((e) => (
                        <Badge key={e} size="xs" variant="light" color="gray" tt="none">
                          {e}
                        </Badge>
                      ))}
                    </Group>
                  ) : (
                    <Text span c="dimmed">—</Text>
                  )}
                </Table.Td>
                <Table.Td title={new Date(v.applied_at).toLocaleString()}>
                  {ago(v.applied_at)}
                  {v.applied_by && (
                    <Text span size="xs" c="dimmed">
                      {" "}
                      · {v.applied_by}
                    </Text>
                  )}
                </Table.Td>
                <Table.Td>
                  {v.comments > 0 && (
                    <Group gap={4} c="dimmed" wrap="nowrap">
                      <IconMessage size={14} />
                      <Text size="xs">{v.comments}</Text>
                    </Group>
                  )}
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Card>
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open ? `Version ${open.version}${open.name ? ` · ${open.name}` : ""}` : ""} size="xl">
        {open && <VersionDetail flag={flag} env={env} base={base} v={open} currentVersion={current?.version} canRollBack={can_roll_back} needsApproval={needs_approval} onClose={() => setOpen(null)} />}
      </Modal>
    </>
  );
}

function VersionDetail({ flag, env, base, v, currentVersion, canRollBack, needsApproval, onClose }: { flag: Flag; env: string; base: string; v: FlagVersion; currentVersion?: number; canRollBack: boolean; needsApproval: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  const { user } = useAuth();
  const canName = !!user?.permissions.write;
  const [name, setName] = useState(v.name ?? "");
  const [text, setText] = useState("");
  const [reason, setReason] = useState("");
  const cfg = useQuery({ queryKey: ["flag-version", flag.namespace, flag.key, env, v.version], queryFn: () => get<{ config: EnvConfig }>(`${base}/${v.version}`) });
  const now = useQuery({ queryKey: ["flag-version", flag.namespace, flag.key, env, currentVersion], queryFn: () => get<{ config: EnvConfig }>(`${base}/${currentVersion}`), enabled: currentVersion !== undefined && !v.current });
  const comments = useQuery({ queryKey: ["flag-version-comments", flag.namespace, flag.key, env, v.version], queryFn: () => get<VersionComment[]>(`${base}/${v.version}/comments`) });
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["flag-versions", flag.namespace, flag.key, env] });
    void qc.invalidateQueries({ queryKey: ["flag-version-comments", flag.namespace, flag.key, env, v.version] });
  };
  const rename = useMutation({
    mutationFn: () => put(`${base}/${v.version}/name`, { name }),
    onSuccess: () => {
      notifyOk("Name saved");
      refresh();
    },
    onError: (e) => notifyError(e, "Could not save the name"),
  });
  const add = useMutation({
    mutationFn: () => post(`${base}/${v.version}/comments`, { body: text }),
    onSuccess: () => {
      setText("");
      refresh();
    },
    onError: (e) => notifyError(e, "Could not comment"),
  });
  const rollback = useMutation({
    mutationFn: () => post<{ version?: number; pending_approval?: string; required_approvals?: number }>(`${base}/${v.version}/rollback`, { if_version: currentVersion, reason: reason.trim() || undefined }),
    onSuccess: (r) => {
      if (r.pending_approval) {
        notifyOk(`Needs ${r.required_approvals} approval${(r.required_approvals ?? 1) > 1 ? "s" : ""}. Nothing changes until it is approved.`, "Rollback requested");
        void qc.invalidateQueries({ queryKey: ["approvals"] });
        onClose();
        return;
      }
      notifyOk(`${env} is back on version ${v.version}.`, "Rolled back");
      void qc.invalidateQueries({ queryKey: ["flag", flag.namespace, flag.key] });
      void qc.invalidateQueries({ queryKey: ["flags", flag.namespace] });
      refresh();
      onClose();
    },
    onError: (e) => notifyError(e, "Could not roll back"),
  });
  return (
    <Stack>
      <Text size="xs" c="dimmed">
        First saved by {v.created_by ?? "unknown"} · {new Date(v.created_at).toLocaleString()}
        {v.also_in.length > 0 && ` · also in ${v.also_in.join(", ")}`}. A version number means the same config in every environment.
      </Text>
      {canName && (
        <Group align="flex-end">
          <TextInput label="Name" placeholder="e.g. Black Friday setup" maxLength={64} style={{ flex: 1 }} value={name} onChange={(e) => setName(e.currentTarget.value)} />
          <Button variant="default" disabled={name.trim() === (v.name ?? "")} loading={rename.isPending} onClick={() => rename.mutate()}>
            Save name
          </Button>
        </Group>
      )}
      {cfg.isLoading ? <Loader size="sm" /> : <JsonDiff before={v.current ? null : (now.data?.config ?? null)} after={cfg.data?.config ?? null} leftLabel={v.current ? "" : `Now (v${currentVersion})`} rightLabel={`Version ${v.version}`} />}
      <Divider label="Comments" labelPosition="left" />
      {(comments.data ?? []).map((c) => (
        <div key={c.id}>
          <Text size="xs" c="dimmed">
            {c.author} · {ago(c.created_at)}
          </Text>
          <Text size="sm" style={{ whiteSpace: "pre-wrap" }}>
            {c.body}
          </Text>
        </div>
      ))}
      {comments.data?.length === 0 && (
        <Text size="sm" c="dimmed">
          No comments yet.
        </Text>
      )}
      <Textarea placeholder="Add a comment" autosize minRows={2} maxLength={2000} value={text} onChange={(e) => setText(e.currentTarget.value)} />
      {canRollBack && !v.current && needsApproval && (
        <Textarea label="Reason for the rollback" description={`${env} needs approval. This creates a request; nothing changes until approvers accept it. They see your reason.`} placeholder="Why roll back?" required autosize minRows={2} maxLength={1000} value={reason} onChange={(e) => setReason(e.currentTarget.value)} />
      )}
      <Group justify="space-between">
        <Button size="xs" variant="default" disabled={!text.trim()} loading={add.isPending} onClick={() => add.mutate()}>
          Comment
        </Button>
        {canRollBack && !v.current && (
          <Button color="orange" leftSection={<IconArrowBackUp size={16} />} disabled={needsApproval && !reason.trim()} loading={rollback.isPending} onClick={() => (needsApproval || window.confirm(`Roll ${env} back to version ${v.version}? It takes effect immediately.`)) && rollback.mutate()}>
            {needsApproval ? `Request rollback of ${env} to v${v.version}` : `Roll back ${env} to v${v.version}`}
          </Button>
        )}
      </Group>
    </Stack>
  );
}
