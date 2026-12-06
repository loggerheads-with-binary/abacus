import { ActionIcon, Button, Group, MultiSelect, Paper, SegmentedControl, Select, Stack, Switch, TagsInput, Text, TextInput } from "@mantine/core";
import { IconArrowDown, IconArrowUp, IconPlus, IconTrash } from "@tabler/icons-react";
import { useSegments } from "../hooks";
import type { Rule } from "../types";
import { evenSplit } from "../util";
import { BucketsEditor } from "./Split";

const regionNames = new Intl.DisplayNames(["en"], { type: "region" });
const A_Z = Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i));
/** ISO 3166-1 alpha-2 codes the browser can name; skips unassigned and macro codes (EU, UN, ZZ...). */
export const COUNTRIES = A_Z.flatMap((a) => A_Z.map((b) => a + b))
  .filter((c) => !["EU", "EZ", "UN", "ZZ", "QO", "XA", "XB"].includes(c))
  .map((c) => ({ value: c, label: `${c} · ${regionNames.of(c) ?? c}` }))
  .filter((c) => !c.label.endsWith(` · ${c.value}`));
export const EU = ["AT", "BE", "BG", "HR", "CY", "CZ", "DK", "EE", "FI", "FR", "DE", "GR", "HU", "IE", "IT", "LV", "LT", "LU", "MT", "NL", "PL", "PT", "RO", "SK", "SI", "ES", "SE"];
export const PLANS = ["free", "trial", "starter", "pro", "team", "business", "enterprise"];

export const upper = (xs: string[]) => [...new Set(xs.map((x) => x.trim().toUpperCase()).filter(Boolean))];

function RuleEditor({ ns, keys, value, onChange }: { ns: string; keys: string[]; value: Rule; onChange: (r: Rule) => void }) {
  const split = !!value.buckets;
  const segments = useSegments(ns).data ?? [];
  const known = new Set(segments.map((s) => s.name));
  const missing = (value.segments ?? []).filter((n) => !known.has(n));
  return (
    <Stack gap="sm">
      <TextInput label="Description" placeholder="e.g. Pro customers in the EU" value={value.description ?? ""} onChange={(e) => onChange({ ...value, description: e.currentTarget.value })} />
      <MultiSelect
        label="Segments"
        description={missing.length ? undefined : "Saved groups from the Segments page. Matches when the subject is in any of them."}
        error={missing.length ? `Unknown segment: ${missing.join(", ")}` : undefined}
        placeholder="Any subject"
        searchable
        clearable
        data={[...segments.map((s) => s.name), ...missing]}
        value={value.segments ?? []}
        onChange={(v) => onChange({ ...value, segments: v })}
      />
      <Group align="flex-end" gap="xs">
        <MultiSelect
          label="Countries"
          placeholder="Any country"
          searchable
          clearable
          style={{ flex: 1, minWidth: 260 }}
          data={COUNTRIES}
          value={value.countries ?? []}
          onChange={(countries) => onChange({ ...value, countries })}
        />
        <Button variant="default" size="xs" mb={4} onClick={() => onChange({ ...value, countries: [...new Set([...(value.countries ?? []), ...EU])] })}>
          + EU 27
        </Button>
      </Group>
      <TagsInput
        label="Regions"
        description="Sub-country or provider regions, e.g. US-CA, IN-KA, asia-south1. Type, then Enter."
        placeholder="Any region"
        value={value.regions ?? []}
        onChange={(r) => onChange({ ...value, regions: upper(r) })}
      />
      <TagsInput
        label="Plans"
        description="Exact plan names your service sends."
        placeholder="Any plan"
        data={PLANS}
        value={value.plans ?? []}
        onChange={(plans) => onChange({ ...value, plans })}
      />
      <Switch
        label="Negate: serve when the subject does not match"
        checked={!!value.negate}
        onChange={(e) => onChange({ ...value, negate: e.currentTarget.checked })}
      />
      <Group gap="sm">
        <Text size="sm">Serve</Text>
        <SegmentedControl
          size="xs"
          data={[
            { value: "variant", label: "Variant" },
            { value: "split", label: "Percentage split" },
          ]}
          value={split ? "split" : "variant"}
          onChange={(m) => onChange(m === "split" ? { ...value, variant: undefined, buckets: evenSplit(keys) } : { ...value, buckets: undefined, variant: keys[0] })}
        />
      </Group>
      {split ? (
        <>
          <Text size="xs" c="dimmed">
            Needs subject_id. Uses the flag's salt, so a subject keeps its bucket.
          </Text>
          <BucketsEditor variants={keys} value={value.buckets!} onChange={(buckets) => onChange({ ...value, buckets })} />
        </>
      ) : (
        <Select w={180} allowDeselect={false} data={keys} value={value.variant ?? keys[0]} onChange={(v) => v && onChange({ ...value, variant: v })} />
      )}
    </Stack>
  );
}

/** Ordered targeting rules: first match wins, after overrides and before the strategy. */
export function TargetingEditor({ ns, keys, value, onChange }: { ns: string; keys: string[]; value: Rule[]; onChange: (r: Rule[]) => void }) {
  const move = (i: number, d: number) => {
    const next = [...value];
    [next[i], next[i + d]] = [next[i + d], next[i]];
    onChange(next);
  };
  return (
    <Stack gap="sm">
      {value.map((r, i) => (
        <Paper key={i} withBorder p="sm">
          <Group justify="space-between" mb="xs">
            <Text fw={500} size="sm">
              Rule {i + 1}
            </Text>
            <Group gap={4}>
              <ActionIcon variant="subtle" disabled={i === 0} onClick={() => move(i, -1)} aria-label="Move rule up">
                <IconArrowUp size={16} />
              </ActionIcon>
              <ActionIcon variant="subtle" disabled={i === value.length - 1} onClick={() => move(i, 1)} aria-label="Move rule down">
                <IconArrowDown size={16} />
              </ActionIcon>
              <ActionIcon variant="subtle" color="red" onClick={() => onChange(value.filter((_, j) => j !== i))} aria-label="Remove rule">
                <IconTrash size={16} />
              </ActionIcon>
            </Group>
          </Group>
          <RuleEditor ns={ns} keys={keys} value={r} onChange={(n) => onChange(value.map((x, j) => (j === i ? n : x)))} />
        </Paper>
      ))}
      <Button variant="default" size="xs" w="fit-content" leftSection={<IconPlus size={14} />} onClick={() => onChange([...value, { countries: [], regions: [], plans: [], variant: keys[0] }])}>
        Add rule
      </Button>
    </Stack>
  );
}
