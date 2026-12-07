import { ActionIcon, Button, Group, MultiSelect, Paper, SegmentedControl, Select, Stack, Switch, TagsInput, Text, TextInput } from "@mantine/core";
import { IconArrowDown, IconArrowUp, IconPlus, IconTrash } from "@tabler/icons-react";
import { useCountryGroups, useRegions, useSegments } from "../hooks";
import type { Flag, Rule } from "../types";
import { evenSplit } from "../util";
import { BucketsEditor } from "./Split";
import { defaultStrategy, StrategyEditor } from "./StrategyEditor";

const regionNames = new Intl.DisplayNames(["en"], { type: "region" });
const A_Z = Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i));
/** ISO 3166-1 alpha-2 codes the browser can name; skips unassigned and macro codes (EU, UN, ZZ...). */
export const COUNTRIES = A_Z.flatMap((a) => A_Z.map((b) => a + b))
  .filter((c) => !["EU", "EZ", "UN", "ZZ", "QO", "XA", "XB"].includes(c))
  .map((c) => ({ value: c, label: `${c} · ${regionNames.of(c) ?? c}` }))
  .filter((c) => !c.label.endsWith(` · ${c.value}`));
export const PLANS = ["free", "trial", "starter", "pro", "team", "business", "enterprise"];

export const uniq = (xs: string[]) => [...new Set(xs.map((x) => x.trim()).filter(Boolean))];

/** Countries plus country groups (built-in continents, EU, EEA, and the custom ones). Shared by rules and segments. */
export function CountryPicker({ countries, groups, onChange }: { countries: string[]; groups: string[]; onChange: (countries: string[], groups: string[]) => void }) {
  const known = useCountryGroups().data ?? [];
  const names = new Set(known.map((g) => g.name));
  const unknown = known.length ? groups.filter((g) => !names.has(g)) : [];
  return (
    <Group align="flex-start" gap="xs" grow>
      <MultiSelect label="Countries" placeholder="Any country" searchable clearable style={{ minWidth: 260 }} data={COUNTRIES} value={countries} onChange={(c) => onChange(c, groups)} />
      <MultiSelect
        label="Country groups"
        description="Continents, EU, EEA or your own (System, Country groups). Same as listing all their countries."
        placeholder="None"
        searchable
        clearable
        style={{ minWidth: 260 }}
        data={[...known.map((g) => ({ value: g.name, label: `${g.name} · ${g.description} (${g.countries.length})` })), ...unknown]}
        value={groups}
        error={unknown.length ? `Unknown group: ${unknown.join(", ")}` : undefined}
        onChange={(g) => onChange(countries, g)}
      />
    </Group>
  );
}

function RuleEditor({ flag, value, onChange }: { flag: Flag; value: Rule; onChange: (r: Rule) => void }) {
  const ns = flag.namespace;
  const keys = flag.variants.map((v) => v.key);
  const mode = value.strategy ? "strategy" : value.buckets ? "split" : "variant";
  const regionNames = (useRegions().data ?? []).flatMap((r) => [r.name, ...r.aliases]);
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
      <CountryPicker countries={value.countries ?? []} groups={value.country_groups ?? []} onChange={(countries, country_groups) => onChange({ ...value, countries, country_groups })} />
      <TagsInput
        label="Regions"
        description="Sub-country or provider regions, e.g. US-CA, asia-south-1. A registered region's aliases (Mumbai, BOM...) match too. Type, then Enter."
        placeholder="Any region"
        data={regionNames}
        value={value.regions ?? []}
        onChange={(r) => onChange({ ...value, regions: uniq(r) })}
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
            { value: "strategy", label: "Strategy" },
          ]}
          value={mode}
          onChange={(m) => {
            const base = { ...value, variant: undefined, buckets: undefined, strategy: undefined };
            onChange(m === "split" ? { ...base, buckets: evenSplit(keys) } : m === "strategy" ? { ...base, strategy: defaultStrategy("percentage", flag) } : { ...base, variant: keys[0] });
          }}
        />
      </Group>
      {mode === "split" && (
        <>
          <Text size="xs" c="dimmed">
            Needs subject_id. Uses the flag's salt, so a subject keeps its bucket.
          </Text>
          <BucketsEditor variants={keys} value={value.buckets!} onChange={(buckets) => onChange({ ...value, buckets })} />
        </>
      )}
      {mode === "strategy" && (
        <>
          <Text size="xs" c="dimmed">
            Runs for the subjects this rule matches, instead of the environment's own strategy. Subject ids, attempts and times work the same way.
          </Text>
          <StrategyEditor flag={flag} value={value.strategy!} onChange={(strategy) => onChange({ ...value, strategy })} />
        </>
      )}
      {mode === "variant" && <Select w={180} allowDeselect={false} data={keys} value={value.variant ?? keys[0]} onChange={(v) => v && onChange({ ...value, variant: v })} />}
    </Stack>
  );
}

/** Ordered targeting rules: first match wins, after overrides and before the strategy. */
export function TargetingEditor({ flag, value, onChange }: { flag: Flag; value: Rule[]; onChange: (r: Rule[]) => void }) {
  const keys = flag.variants.map((v) => v.key);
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
          <RuleEditor flag={flag} value={r} onChange={(n) => onChange(value.map((x, j) => (j === i ? n : x)))} />
        </Paper>
      ))}
      <Button variant="default" size="xs" w="fit-content" leftSection={<IconPlus size={14} />} onClick={() => onChange([...value, { countries: [], country_groups: [], regions: [], plans: [], variant: keys[0] }])}>
        Add rule
      </Button>
    </Stack>
  );
}
