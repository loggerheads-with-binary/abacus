import { Badge, Button, Card, Group, Stack, Text, TextInput, Title, Tooltip } from "@mantine/core";
import { IconTrash } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { del, post } from "../api";
import { usePlans } from "../hooks";
import { notifyError, notifyOk } from "../util";

const PLAN_NAME = /^[A-Za-z0-9_.-]{1,64}$/;

/** The plan names rules and segments offer. A plan that any config or segment targets cannot be deleted. */
export function Plans() {
  const qc = useQueryClient();
  const plans = usePlans().data ?? [];
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const done = () => void qc.invalidateQueries({ queryKey: ["plans"] });
  const add = useMutation({
    mutationFn: () => post("/v1/plans", { name, description }),
    onSuccess: () => {
      notifyOk(`Added ${name}`);
      setName("");
      setDescription("");
      done();
    },
    onError: (e) => notifyError(e, "Could not add"),
  });
  const remove = useMutation({
    mutationFn: (n: string) => del(`/v1/plans/${n}`),
    onSuccess: (_, n) => {
      notifyOk(`Deleted ${n}`);
      done();
    },
    onError: (e) => notifyError(e, "Could not delete"),
  });
  return (
    <Stack gap="xs">
      <div>
        <Title order={4}>Plans</Title>
        <Text size="sm" c="dimmed">
          The plan names your service sends, offered when you target by plan. Rules still match the exact plan string a caller sends. Delete a plan once it is stale, as long as no flag or segment targets it.
        </Text>
      </div>
      {plans.map((p) => (
        <Card key={p.name} padding="md">
          <Group justify="space-between" wrap="nowrap">
            <Group gap="md">
              <Badge size="lg" variant="light" tt="none" miw={120}>
                {p.name}
              </Badge>
              <Text size="sm">{p.description}</Text>
              {p.used_by.length > 0 && (
                <Text size="xs" c="dimmed">
                  Targeted by {p.used_by.join(", ")}
                </Text>
              )}
            </Group>
            <Tooltip label={`Targeted by ${p.used_by.join(", ")}; remove it there first`} disabled={!p.used_by.length}>
              <Button variant="subtle" color="red" leftSection={<IconTrash size={14} />} disabled={p.used_by.length > 0} loading={remove.isPending && remove.variables === p.name} onClick={() => window.confirm(`Delete plan ${p.name}?`) && remove.mutate(p.name)}>
                Delete
              </Button>
            </Tooltip>
          </Group>
        </Card>
      ))}
      <Card padding="md" style={{ borderStyle: "dashed" }}>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (PLAN_NAME.test(name)) add.mutate();
          }}
        >
          <Group align="flex-end" wrap="wrap">
            <TextInput label="New plan" placeholder="pro" w={200} value={name} onChange={(e) => setName(e.currentTarget.value)} error={name && !PLAN_NAME.test(name) ? "letters, digits - _ ." : undefined} />
            <TextInput label="Description" style={{ flex: 1, minWidth: 220 }} maxLength={200} value={description} onChange={(e) => setDescription(e.currentTarget.value)} />
            <Button type="submit" loading={add.isPending} disabled={!PLAN_NAME.test(name)}>
              Add plan
            </Button>
          </Group>
        </form>
      </Card>
    </Stack>
  );
}
