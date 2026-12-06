import { ActionIcon, Alert, Button, Group, MultiSelect, NumberInput, Paper, Select, Stack, Text, TextInput } from "@mantine/core";
import { IconInfoCircle, IconPlus, IconTrash } from "@tabler/icons-react";
import type { Flag, Strategy, Weekday } from "../types";
import { evenSplit, fromLocalInput, toLocalInput } from "../util";
import { BucketsEditor } from "./Split";

type Type = Strategy["type"];

const TYPES: { value: Type; label: string; help: string }[] = [
  { value: "static", label: "Static: one value for everyone", help: "No inputs needed." },
  { value: "percentage", label: "Percentage: fixed split", help: "Needs subject_id (unless stickiness is random). The same subject always gets the same variant." },
  { value: "phased", label: "Phased: split that changes over time", help: "Needs subject_id (unless stickiness is random). Members already in a growing variant stay in it." },
  { value: "rotation", label: "Rotation: walk through variants per attempt", help: "Needs subject_id and attempt (starting at 1). Each subject gets its own stable order." },
  { value: "window", label: "Window: daily time window", help: "No inputs needed. Serve one value between two times of day (e.g. 08:00-20:00) and another outside it." },
  { value: "scheduled", label: "Scheduled: switch value at set times", help: "No inputs needed. Flip a flag off at midnight and back on in the morning." },
];

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const localZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";

export function defaultStrategy(type: Type, flag: Flag): Strategy {
  const keys = flag.variants.map((v) => v.key);
  switch (type) {
    case "static":
      return { type, variant: keys[0] };
    case "percentage":
      return { type, stickiness: "id", buckets: evenSplit(keys) };
    case "phased":
      return { type, stickiness: "id", ramp: "step", steps: [{ at: new Date(Date.now() + 3600_000).toISOString(), buckets: evenSplit(keys) }] };
    case "rotation":
      return { type, after: "random", variants: keys.map((variant) => ({ variant, weight: 1 })) };
    case "window":
      return { type, variant: keys[0], default: keys[keys.length - 1], from: "08:00", to: "20:00", timezone: localZone(), days: [] };
    case "scheduled":
      return { type, default: keys[0], changes: [] };
  }
}

function VariantSelect({ keys, value, onChange, w = 180 }: { keys: string[]; value: string; onChange: (v: string) => void; w?: number }) {
  return <Select w={w} allowDeselect={false} data={keys} value={value} onChange={(v) => v && onChange(v)} />;
}

function TimeInput({ value, onChange }: { value: string; onChange: (iso: string) => void }) {
  return <TextInput type="datetime-local" w={220} value={toLocalInput(value)} onChange={(e) => e.currentTarget.value && onChange(fromLocalInput(e.currentTarget.value))} />;
}

const ascending = (xs: { at: string }[]) => xs.every((x, i) => i === 0 || new Date(xs[i - 1].at) < new Date(x.at));

export function StrategyEditor({ flag, value, onChange }: { flag: Flag; value: Strategy; onChange: (s: Strategy) => void }) {
  const keys = flag.variants.map((v) => v.key);
  const help = TYPES.find((t) => t.value === value.type)?.help;
  return (
    <Stack gap="sm">
      <Select
        label="Strategy"
        allowDeselect={false}
        data={TYPES.map((t) => ({ value: t.value, label: t.label }))}
        value={value.type}
        onChange={(t) => t && t !== value.type && onChange(defaultStrategy(t as Type, flag))}
      />
      <Text size="xs" c="dimmed">
        {help}
      </Text>

      {value.type === "static" && <VariantSelect keys={keys} value={value.variant} onChange={(variant) => onChange({ ...value, variant })} />}

      {value.type === "percentage" && (
        <>
          <Select
            label="Stickiness"
            w={320}
            allowDeselect={false}
            data={[
              { value: "id", label: "By subject id (same id, same variant)" },
              { value: "random", label: "Random on every call" },
            ]}
            value={value.stickiness}
            onChange={(v) => v && onChange({ ...value, stickiness: v as "id" | "random" })}
          />
          <BucketsEditor variants={keys} value={value.buckets} onChange={(buckets) => onChange({ ...value, buckets })} />
        </>
      )}

      {value.type === "phased" && (
        <>
          <Group>
            <Select
              label="Stickiness"
              w={300}
              allowDeselect={false}
              data={[
                { value: "id", label: "By subject id" },
                { value: "random", label: "Random on every call" },
              ]}
              value={value.stickiness}
              onChange={(v) => v && onChange({ ...value, stickiness: v as "id" | "random" })}
            />
            <Select
              label="Ramp between phases"
              w={300}
              allowDeselect={false}
              data={[
                { value: "step", label: "Step: jump at each phase start" },
                { value: "linear", label: "Linear: blend gradually" },
              ]}
              value={value.ramp}
              onChange={(v) => v && onChange({ ...value, ramp: v as "step" | "linear" })}
            />
          </Group>
          <Text size="xs" c="dimmed">
            Before the first phase starts the off variant is served. Times are in your local time zone and stored as UTC. To keep members from dropping out as a
            rollout grows, list the growing variant first.
          </Text>
          {!ascending(value.steps) && (
            <Alert color="yellow" icon={<IconInfoCircle size={16} />}>
              Phase start times must be strictly ascending.
            </Alert>
          )}
          {value.steps.map((s, i) => (
            <Paper key={i} withBorder p="sm">
              <Stack gap="xs">
                <Group justify="space-between">
                  <Group gap="xs">
                    <Text size="sm" fw={500}>
                      Phase {i + 1} starts
                    </Text>
                    <TimeInput value={s.at} onChange={(at) => onChange({ ...value, steps: value.steps.map((x, j) => (j === i ? { ...x, at } : x)) })} />
                  </Group>
                  <ActionIcon variant="subtle" color="red" disabled={value.steps.length <= 1} onClick={() => onChange({ ...value, steps: value.steps.filter((_, j) => j !== i) })} aria-label="Remove phase">
                    <IconTrash size={16} />
                  </ActionIcon>
                </Group>
                <BucketsEditor variants={keys} value={s.buckets} onChange={(buckets) => onChange({ ...value, steps: value.steps.map((x, j) => (j === i ? { ...x, buckets } : x)) })} />
              </Stack>
            </Paper>
          ))}
          <Button
            variant="default"
            size="xs"
            w="fit-content"
            leftSection={<IconPlus size={14} />}
            onClick={() => {
              const last = value.steps[value.steps.length - 1];
              onChange({ ...value, steps: [...value.steps, { at: new Date(new Date(last.at).getTime() + 86400_000).toISOString(), buckets: last.buckets.map((b) => ({ ...b })) }] });
            }}
          >
            Add phase
          </Button>
        </>
      )}

      {value.type === "rotation" && (
        <>
          <Text size="xs" c="dimmed">
            Weights shape how likely a variant is to come early in a subject's order (higher = earlier). Equal weights give every order equal odds.
          </Text>
          {value.variants.map((w, i) => (
            <Group key={i} gap="xs" wrap="nowrap">
              <Select
                w={180}
                allowDeselect={false}
                data={keys.filter((k) => k === w.variant || !value.variants.some((x) => x.variant === k))}
                value={w.variant}
                onChange={(v) => v && onChange({ ...value, variants: value.variants.map((x, j) => (j === i ? { ...x, variant: v } : x)) })}
              />
              <NumberInput w={120} min={0.01} decimalScale={2} value={w.weight} onChange={(n) => onChange({ ...value, variants: value.variants.map((x, j) => (j === i ? { ...x, weight: Number(n) || 1 } : x)) })} />
              <ActionIcon variant="subtle" color="red" disabled={value.variants.length <= 1} onClick={() => onChange({ ...value, variants: value.variants.filter((_, j) => j !== i) })} aria-label="Remove">
                <IconTrash size={16} />
              </ActionIcon>
            </Group>
          ))}
          <Button
            variant="default"
            size="xs"
            w="fit-content"
            leftSection={<IconPlus size={14} />}
            disabled={value.variants.length >= keys.length}
            onClick={() => {
              const free = keys.find((k) => !value.variants.some((x) => x.variant === k));
              if (free) onChange({ ...value, variants: [...value.variants, { variant: free, weight: 1 }] });
            }}
          >
            Add variant
          </Button>
          <Select
            label="After the last attempt"
            w={340}
            allowDeselect={false}
            data={[
              { value: "random", label: "Random variant" },
              { value: "cycle", label: "Start the order again" },
              { value: "first", label: "Stay on the first" },
              { value: "last", label: "Stay on the last" },
            ]}
            value={value.after}
            onChange={(v) => v && onChange({ ...value, after: v as typeof value.after })}
          />
        </>
      )}

      {value.type === "window" && (
        <>
          <Group gap="xs" wrap="wrap">
            <Text size="sm">From</Text>
            <TextInput type="time" w={130} value={value.from} onChange={(e) => onChange({ ...value, from: e.currentTarget.value })} />
            <Text size="sm">to</Text>
            <TextInput type="time" w={130} value={value.to} onChange={(e) => onChange({ ...value, to: e.currentTarget.value })} />
            <Text size="sm">serve</Text>
            <VariantSelect keys={keys} value={value.variant} onChange={(variant) => onChange({ ...value, variant })} />
            <Text size="sm">otherwise serve</Text>
            <VariantSelect keys={keys} value={value.default} onChange={(d) => onChange({ ...value, default: d })} />
          </Group>
          <Group gap="xs" wrap="wrap" align="flex-end">
            <TextInput label="Timezone" description="IANA name" placeholder="Asia/Kolkata" w={220} value={value.timezone} onChange={(e) => onChange({ ...value, timezone: e.currentTarget.value })} />
            <MultiSelect label="Only on" placeholder="Every day" w={260} data={[...WEEKDAYS]} value={value.days} onChange={(days) => onChange({ ...value, days: days as Weekday[] })} />
          </Group>
          {value.from === value.to && (
            <Alert color="yellow" icon={<IconInfoCircle size={16} />}>
              From and to must differ.
            </Alert>
          )}
        </>
      )}

      {value.type === "scheduled" && (
        <>
          <Group gap="xs">
            <Text size="sm">Until the first change, serve</Text>
            <VariantSelect keys={keys} value={value.default} onChange={(d) => onChange({ ...value, default: d })} />
          </Group>
          {!ascending(value.changes) && (
            <Alert color="yellow" icon={<IconInfoCircle size={16} />}>
              Change times must be strictly ascending.
            </Alert>
          )}
          {value.changes.map((c, i) => (
            <Group key={i} gap="xs" wrap="nowrap">
              <Text size="sm">From</Text>
              <TimeInput value={c.at} onChange={(at) => onChange({ ...value, changes: value.changes.map((x, j) => (j === i ? { ...x, at } : x)) })} />
              <Text size="sm">serve</Text>
              <VariantSelect keys={keys} value={c.variant} onChange={(variant) => onChange({ ...value, changes: value.changes.map((x, j) => (j === i ? { ...x, variant } : x)) })} />
              <ActionIcon variant="subtle" color="red" onClick={() => onChange({ ...value, changes: value.changes.filter((_, j) => j !== i) })} aria-label="Remove change">
                <IconTrash size={16} />
              </ActionIcon>
            </Group>
          ))}
          <Button
            variant="default"
            size="xs"
            w="fit-content"
            leftSection={<IconPlus size={14} />}
            onClick={() => {
              const last = value.changes[value.changes.length - 1];
              const at = new Date((last ? new Date(last.at).getTime() : Date.now()) + 3600_000).toISOString();
              onChange({ ...value, changes: [...value.changes, { at, variant: keys.find((k) => k !== (last?.variant ?? value.default)) ?? keys[0] }] });
            }}
          >
            Add change
          </Button>
        </>
      )}
    </Stack>
  );
}
