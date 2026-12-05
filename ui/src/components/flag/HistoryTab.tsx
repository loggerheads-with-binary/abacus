import { Badge, Button, Code, Group, Loader, Modal, SimpleGrid, Skeleton, Stack, Text, Timeline } from "@mantine/core";
import { IconHistory } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { get } from "../../api";
import type { AuditEntry, Flag } from "../../types";
import { EmptyState, ago } from "../ui";

const tone = (a: string) => (a.startsWith("flag.delete") ? "red" : a.includes("promote") ? "orange" : a.startsWith("flag.create") ? "teal" : "brand");

/** Who changed this flag, when, and what it was before and after. Config changes show the environment. */
export function HistoryTab({ flag, env }: { flag: Flag; env: string }) {
  const [open, setOpen] = useState<AuditEntry | null>(null);
  const q = useQuery({
    queryKey: ["flag-history", flag.namespace, flag.key, env],
    queryFn: () => get<AuditEntry[]>(`/v1/audit?namespace=${flag.namespace}&flag=${flag.key}&env=${env}&limit=100`),
  });
  if (q.isLoading) return <Stack><Skeleton h={18} /><Skeleton h={18} w="75%" /><Skeleton h={18} w="55%" /></Stack>;
  if (q.isError) return <Text c="red">{q.error.message}</Text>;
  const rows = q.data ?? [];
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
      <Modal opened={!!open} onClose={() => setOpen(null)} title={open?.action} size="xl">
        {open && (
          <SimpleGrid cols={{ base: 1, sm: 2 }}>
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
      {q.isFetching && <Loader size="xs" />}
    </>
  );
}
