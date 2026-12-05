import { ActionIcon, Button, Group, NumberInput, Select, Stack, Text, Tooltip } from "@mantine/core";
import { IconPlus, IconTrash } from "@tabler/icons-react";
import type { Bucket } from "../types";
import { evenSplit, round2 } from "../util";

const palette = ["blue", "teal", "grape", "orange", "cyan", "pink", "lime", "violet", "yellow", "red"];
export const variantColor = (variants: string[], v: string) => palette[Math.max(0, variants.indexOf(v)) % palette.length];

/** Stacked bar showing how traffic is divided between variants. */
export function SplitBar({ items, variants }: { items: { variant: string; weight: number }[]; variants: string[] }) {
  const total = items.reduce((a, b) => a + Math.max(0, b.weight || 0), 0) || 1;
  return (
    <Group gap={0} wrap="nowrap" style={{ height: 14, borderRadius: 7, overflow: "hidden", background: "var(--mantine-color-default-border)" }}>
      {items.map((b, i) => (
        <Tooltip key={i} label={`${b.variant}: ${round2(b.weight || 0)}%`}>
          <div style={{ width: `${(Math.max(0, b.weight || 0) / total) * 100}%`, height: "100%", background: `var(--mantine-color-${variantColor(variants, b.variant)}-6)` }} />
        </Tooltip>
      ))}
    </Group>
  );
}

/** Editable list of variant -> percentage that must total 100. */
export function BucketsEditor({ variants, value, onChange }: { variants: string[]; value: Bucket[]; onChange: (b: Bucket[]) => void }) {
  const sum = round2(value.reduce((a, b) => a + (Number(b.weight) || 0), 0));
  const used = new Set(value.map((b) => b.variant));
  const set = (i: number, patch: Partial<Bucket>) => onChange(value.map((b, j) => (j === i ? { ...b, ...patch } : b)));
  const free = variants.find((v) => !used.has(v));
  return (
    <Stack gap="xs">
      <SplitBar items={value} variants={variants} />
      {value.map((b, i) => (
        <Group key={i} gap="xs" wrap="nowrap">
          <Select
            w={180}
            allowDeselect={false}
            data={variants.filter((v) => v === b.variant || !used.has(v))}
            value={b.variant}
            onChange={(v) => v && set(i, { variant: v })}
          />
          <NumberInput w={120} min={0} max={100} decimalScale={2} suffix="%" value={b.weight} onChange={(v) => set(i, { weight: Number(v) || 0 })} />
          <ActionIcon variant="subtle" color="red" disabled={value.length <= 1} onClick={() => onChange(value.filter((_, j) => j !== i))} aria-label="Remove">
            <IconTrash size={16} />
          </ActionIcon>
        </Group>
      ))}
      <Group justify="space-between">
        <Text size="sm" c={Math.abs(sum - 100) < 0.01 ? "teal" : "red"}>
          Total {sum}% {Math.abs(sum - 100) < 0.01 ? "" : "(must be 100)"}
        </Text>
        <Group gap="xs">
          <Button size="compact-xs" variant="default" onClick={() => onChange(evenSplit(value.map((b) => b.variant)))}>
            Even split
          </Button>
          <Button size="compact-xs" variant="default" leftSection={<IconPlus size={14} />} disabled={!free} onClick={() => free && onChange([...value, { variant: free, weight: 0 }])}>
            Add variant
          </Button>
        </Group>
      </Group>
    </Stack>
  );
}
