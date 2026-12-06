import { Alert, Badge, Button, Code, Group, NumberInput, Paper, Stack, Text, TextInput } from "@mantine/core";
import { IconPlayerPlay } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { post } from "../api";
import type { EvaluateResult, Flag } from "../types";
import { showValue } from "../util";

/** Calls POST /v1/evaluate exactly as a service would, against the saved config of one environment. */
export function EvaluatePanel({ flag, env, saved, unsaved }: { flag: Flag; env: string; saved: boolean; unsaved: boolean }) {
  const [subject, setSubject] = useState("");
  const [attempt, setAttempt] = useState<number | string>("");
  const [eventId, setEventId] = useState("");
  const [country, setCountry] = useState("");
  const [region, setRegion] = useState("");
  const [plan, setPlan] = useState("");
  const m = useMutation({
    mutationFn: () =>
      post<EvaluateResult>("/v1/evaluate", {
        namespace: flag.namespace,
        environment: env,
        flag: flag.key,
        subject_id: subject || undefined,
        attempt: attempt === "" ? undefined : Number(attempt),
        event_id: eventId || undefined,
        country: country || undefined,
        region: region || undefined,
        plan: plan || undefined,
        tags: ["test"], // marks the access log row as a dashboard test call
      }),
  });
  return (
    <Paper withBorder p="md">
      <Text fw={600} mb={4}>
        Try it
      </Text>
      <Text size="xs" c="dimmed" mb="sm">
        Evaluate this flag in <b>{env}</b> the way your service would. Strategies that need a subject id or attempt tell you when one is missing.
        {unsaved && " This runs the saved version, not your unsaved edits."} Each call is recorded in the access log, tagged test.
      </Text>
      <Stack gap="sm">
        <Group align="flex-end" wrap="wrap">
          <TextInput label="subject_id" placeholder="e.g. user-1042" w={200} value={subject} onChange={(e) => setSubject(e.currentTarget.value)} />
          <NumberInput label="attempt" placeholder="1" w={100} min={1} value={attempt} onChange={setAttempt} />
          <TextInput label="country" placeholder="US" w={80} value={country} onChange={(e) => setCountry(e.currentTarget.value)} />
          <TextInput label="region" placeholder="US-CA" w={100} value={region} onChange={(e) => setRegion(e.currentTarget.value)} />
          <TextInput label="plan" placeholder="pro" w={120} value={plan} onChange={(e) => setPlan(e.currentTarget.value)} />
          <TextInput label="event_id" placeholder="e.g. checkout-8841" w={180} value={eventId} onChange={(e) => setEventId(e.currentTarget.value)} />
          <Button leftSection={<IconPlayerPlay size={16} />} disabled={!saved} loading={m.isPending} onClick={() => m.mutate()}>
            Evaluate
          </Button>
        </Group>
        {m.error && (
          <Alert color="red" title="Not evaluated">
            {m.error.message}
          </Alert>
        )}
        {m.data && (
          <Group gap="sm">
            <Badge size="lg">{m.data.variant}</Badge>
            <Code>{showValue(m.data.value)}</Code>
            <Text size="sm" c="dimmed">
              reason: {m.data.reason}
              {m.data.rule != null && ` (rule ${m.data.rule + 1})`} · config version {m.data.version}
            </Text>
          </Group>
        )}
      </Stack>
    </Paper>
  );
}
