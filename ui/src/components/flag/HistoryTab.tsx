import { Badge, Button, Group, Loader, Modal, Skeleton, Stack, Text, Timeline } from "@mantine/core";
import { IconHistory } from "@tabler/icons-react";
import { useState } from "react";
import { usePaged } from "../../hooks";
import { JsonDiff } from "../JsonDiff";
import { Pager } from "../kit/Pager";
import type { AuditEntry, Flag } from "../../types";
import { EmptyState, ago } from "../ui";

const tone = (a: string) => (a.startsWith("flag.delete") ? "red" : a.includes("promote") ? "orange" : a.startsWith("flag.create") ? "teal" : "brand");

/** Who changed this flag, when, and what it was before and after. Config changes show the environment. */
export function HistoryTab({ flag, env }: { flag: Flag; env: string }) {
  const [open, setOpen] = useState<AuditEntry | null>(null);
  const [perPage, setPerPage] = useState(20);
  const q = usePaged<AuditEntry>(["flag-history", flag.namespace, flag.key], "/v1/audit", { namespace: flag.namespace, flag: flag.key, env }, { perPage });
  if (q.isLoading) return <Stack><Skeleton h={18} /><Skeleton h={18} w="75%" /><Skeleton h={18} w="55%" /></Stack>;
  if (q.isError) return <Text c="red">{q.error.message}</Text>;
  const rows = q.data?.items ?? [];
  if (rows.length === 0) return <EmptyState icon={IconHistory} title="No changes recorded" text="Edits and promotions of this flag will be listed here." />;
  return (
    <>
      <Timeline active={-1} bulletSize={14} lineWidth={2}>
        {rows.map((a) => (
          <Timeline.Item
            key={a.id}
            color={tone(a.action)}
            title={
              <Group gap="xs">
                <Text size="sm" fw={600}>
                  {a.action.replace(/[:_]/g, " ")}
                </Text>
                {a.env && (
                  <Badge size="xs" variant="light" color="gray" tt="none">
                    {a.env}
                  </Badge>
                )}
              </Group>
            }
          >
            <Group gap="xs">
              <Text size="xs" c="dimmed" title={new Date(a.ts).toLocaleString()}>
                {a.actor} · {ago(a.ts)}
              </Text>
              {(a.old != null || a.new != null) && (
                <Button size="compact-xs" variant="subtle" onClick={() => setOpen(a)}>
                  See the change
                </Button>
              )}
            </Group>
          </Timeline.Item>
        ))}
      </Timeline>
      <Pager data={q.data} page={q.page} onPage={q.setPage} perPage={perPage} onPerPage={setPerPage} noun="changes" />
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.action} size="xl">
        {open && <JsonDiff before={open.old} after={open.new} />}
      </Modal>
      {q.isFetching && <Loader size="xs" />}
    </>
  );
}
