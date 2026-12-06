import { ActionIcon, Alert, Badge, Button, Code, Group, Paper, Select, Stack, Switch, Text, Textarea, TextInput } from "@mantine/core";
import { Tabs } from "./kit/Tabs";
import { IconAdjustments, IconDeviceFloppy, IconInfoCircle, IconLock, IconPlus, IconTarget, IconTrash, IconUserCheck } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { put } from "../api";
import type { EnvConfig, Flag } from "../types";
import { notifyError, notifyOk } from "../util";
import { EvaluatePanel } from "./EvaluatePanel";
import { defaultStrategy, StrategyEditor } from "./StrategyEditor";
import { TargetingEditor } from "./TargetingEditor";

export function defaultConfig(flag: Flag): EnvConfig {
  return {
    enabled: true,
    off_variant: flag.kind === "boolean" ? null : flag.variants[0].key,
    salt: null,
    strategy: defaultStrategy("static", { ...flag, variants: flag.kind === "boolean" ? [{ key: "true", value: true }, { key: "false", value: false }] : flag.variants }),
    overrides: {},
  };
}

function OverridesEditor({ keys, value, onChange }: { keys: string[]; value: Record<string, string>; onChange: (v: Record<string, string>) => void }) {
  const [rows, setRows] = useState(() => Object.entries(value).map(([id, variant]) => ({ id, variant })));
  const push = (next: typeof rows) => {
    setRows(next);
    onChange(Object.fromEntries(next.filter((r) => r.id.trim()).map((r) => [r.id.trim(), r.variant])));
  };
  return (
    <Stack gap="xs">
      {rows.map((r, i) => (
        <Group key={i} gap="xs" wrap="nowrap">
          <TextInput w={240} placeholder="subject id" value={r.id} onChange={(e) => push(rows.map((x, j) => (j === i ? { ...x, id: e.currentTarget.value } : x)))} />
          <Select w={180} allowDeselect={false} data={keys} value={r.variant} onChange={(v) => v && push(rows.map((x, j) => (j === i ? { ...x, variant: v } : x)))} />
          <ActionIcon variant="subtle" color="red" onClick={() => push(rows.filter((_, j) => j !== i))} aria-label="Remove override">
            <IconTrash size={16} />
          </ActionIcon>
        </Group>
      ))}
      <Button variant="default" size="xs" w="fit-content" leftSection={<IconPlus size={14} />} onClick={() => push([...rows, { id: "", variant: keys[0] }])}>
        Add override
      </Button>
    </Stack>
  );
}

/** Read-only when locked: the fieldset disables every input inside it. Module-level so inputs keep focus between renders. */
function Fields({ locked, children }: { locked?: string; children: ReactNode }) {
  return (
    <fieldset disabled={!!locked} style={{ border: 0, padding: 0, margin: 0, minWidth: 0 }}>
      {children}
    </fieldset>
  );
}

export interface ExtraTab {
  value: string;
  label: string;
  icon: ReactNode;
  panel: ReactNode;
}

interface Props {
  flag: Flag;
  env: string;
  existing?: { version: number; config: EnvConfig };
  /** Why direct edits are blocked (approval required, or no write access). */
  locked?: string;
  /** Read-only sections shown after the editing ones (access log, history, approvals). */
  extraTabs?: ExtraTab[];
}

const EDITING = ["config", "targeting", "overrides", "json"];

/**
 * One flag in one environment, split into sections. The form state lives here, so moving between
 * Configuration, Overrides and JSON never loses an edit; Save applies all of them at once.
 * Remounted (via key) whenever the saved version changes.
 */
export function ConfigEditor({ flag, env, existing, locked, extraTabs = [] }: Props) {
  const qc = useQueryClient();
  const initial = existing?.config ?? defaultConfig(flag);
  const [cfg, setCfg] = useState<EnvConfig>(initial);
  const [section, setSection] = useState("config");
  const [raw, setRaw] = useState<string | null>(null);
  const [rawError, setRawError] = useState<string | null>(null);
  const keys = flag.kind === "boolean" ? ["true", "false"] : flag.variants.map((v) => v.key);
  const dirty = JSON.stringify(cfg) !== JSON.stringify(initial) || !existing;
  const overrides = Object.keys(cfg.overrides).length;
  const rules = cfg.rules?.length ?? 0;

  const save = useMutation({
    mutationFn: (config: EnvConfig) => put<{ version: number }>(`/v1/namespaces/${flag.namespace}/flags/${flag.key}/envs/${env}`, { config, if_version: existing?.version ?? 0 }),
    onSuccess: (r) => {
      notifyOk(`Saved ${env} (version ${r.version})`);
      void qc.invalidateQueries({ queryKey: ["flag", flag.namespace, flag.key] });
      void qc.invalidateQueries({ queryKey: ["flags", flag.namespace] });
      void qc.invalidateQueries({ queryKey: ["flag-history", flag.namespace, flag.key] });
    },
    onError: (e) => notifyError(e, "Could not save"),
  });

  // Entering JSON snapshots the form; leaving it parses the text back (and stays put if it does not parse).
  const go = (next: string | null) => {
    if (!next || next === section) return;
    if (section === "json" && raw !== null) {
      try {
        setCfg({ ...defaultConfig(flag), ...(JSON.parse(raw) as EnvConfig) });
        setRaw(null);
      } catch (e) {
        setRawError(`Invalid JSON: ${(e as Error).message}`);
        return;
      }
    }
    if (next === "json") {
      setRaw(JSON.stringify(cfg, null, 2));
      setRawError(null);
    }
    setSection(next);
  };

  const doSave = () => {
    if (raw === null) return save.mutate(cfg);
    try {
      save.mutate(JSON.parse(raw) as EnvConfig); // what is in the JSON editor, not the stale form state
    } catch (e) {
      setRawError(`Invalid JSON: ${(e as Error).message}`);
    }
  };

  return (
    <Stack gap="md">
      {locked && (
        <Alert color="yellow" icon={<IconLock size={16} />}>
          {locked}
        </Alert>
      )}
      {!existing && !locked && (
        <Alert color="blue" icon={<IconInfoCircle size={16} />}>
          This flag has no configuration in <b>{env}</b> yet, so evaluating it there returns 404. Review the defaults and save.
        </Alert>
      )}

      <Tabs variant="default" value={section} onChange={go} keepMounted={false}>
        <Tabs.List className="ab-tablist">
          <Tabs.Tab value="config" leftSection={<IconAdjustments size={16} />}>
            Configuration
          </Tabs.Tab>
          <Tabs.Tab value="targeting" leftSection={<IconTarget size={16} />} rightSection={rules > 0 ? <Badge size="xs" circle>{rules}</Badge> : undefined}>
            Targeting
          </Tabs.Tab>
          <Tabs.Tab value="overrides" leftSection={<IconUserCheck size={16} />} rightSection={overrides > 0 ? <Badge size="xs" circle>{overrides}</Badge> : undefined}>
            Overrides
          </Tabs.Tab>
          <Tabs.Tab value="json">JSON</Tabs.Tab>
          {extraTabs.map((t) => (
            <Tabs.Tab key={t.value} value={t.value} leftSection={t.icon}>
              {t.label}
            </Tabs.Tab>
          ))}
        </Tabs.List>

        <Tabs.Panel value="config" pt="md">
          <Fields locked={locked}>
            <Stack gap="md">
              <Paper withBorder p="md">
                <Stack gap="sm">
                  <Switch
                    label="Enabled"
                    description="Turn off to serve the off variant to everyone (kill switch)."
                    checked={cfg.enabled}
                    onChange={(e) => setCfg({ ...cfg, enabled: e.currentTarget.checked })}
                  />
                  <Group align="flex-start">
                    <Select
                      label="Off variant"
                      description={flag.kind === "boolean" ? "Defaults to false." : "Required."}
                      placeholder="Select a variant"
                      w={220}
                      data={keys}
                      clearable={flag.kind === "boolean"}
                      value={cfg.off_variant ?? (flag.kind === "boolean" ? "false" : null)}
                      onChange={(v) => setCfg({ ...cfg, off_variant: v })}
                    />
                    <TextInput
                      label="Salt"
                      description="Change to reshuffle everyone."
                      placeholder={`${flag.namespace}/${flag.key}`}
                      w={320}
                      value={cfg.salt ?? ""}
                      onChange={(e) => setCfg({ ...cfg, salt: e.currentTarget.value || null })}
                    />
                  </Group>
                </Stack>
              </Paper>
              <Paper withBorder p="md">
                <StrategyEditor flag={flag} value={cfg.strategy} onChange={(strategy) => setCfg({ ...cfg, strategy })} />
              </Paper>
            </Stack>
          </Fields>
          {/* outside the fieldset: trying a flag is allowed even when editing is locked */}
          <div style={{ marginTop: "var(--mantine-spacing-md)" }}>
            <EvaluatePanel flag={flag} env={env} saved={!!existing} unsaved={!!existing && dirty} />
          </div>
        </Tabs.Panel>

        <Tabs.Panel value="targeting" pt="md">
          <Fields locked={locked}>
            <Paper withBorder p="md">
              <Text fw={500} size="sm" mb={4}>
                Targeting rules
              </Text>
              <Text size="xs" c="dimmed" mb="xs">
                Serve a variant by country, region or plan. Rules run in order after overrides and before the strategy; the first match wins. Within a rule every
                filled list must match (any value in a list). Your service sends country, region and plan with each evaluation.
              </Text>
              <TargetingEditor ns={flag.namespace} keys={keys} value={cfg.rules ?? []} onChange={(r) => setCfg({ ...cfg, rules: r.length ? r : undefined })} />
            </Paper>
          </Fields>
        </Tabs.Panel>
        <Tabs.Panel value="overrides" pt="md">
          <Fields locked={locked}>
            <Paper withBorder p="md">
              <Text fw={500} size="sm" mb={4}>
                Overrides
              </Text>
              <Text size="xs" c="dimmed" mb="xs">
                Force specific subject ids to a variant (for QA). Checked before the strategy, but not when the flag is disabled.
              </Text>
              <OverridesEditor keys={keys} value={cfg.overrides} onChange={(overrides) => setCfg({ ...cfg, overrides })} />
            </Paper>
          </Fields>
        </Tabs.Panel>

        <Tabs.Panel value="json" pt="md">
          <Fields locked={locked}>
            <Textarea
              autosize
              minRows={14}
              maxRows={30}
              styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)", fontSize: 13 } }}
              value={raw ?? ""}
              onChange={(e) => {
                setRaw(e.currentTarget.value);
                setRawError(null);
              }}
              error={rawError}
            />
          </Fields>
        </Tabs.Panel>

        {extraTabs.map((t) => (
          <Tabs.Panel key={t.value} value={t.value} pt="md">
            {t.panel}
          </Tabs.Panel>
        ))}
      </Tabs>

      {EDITING.includes(section) && (
        <Group
          justify="space-between"
          py="sm"
          px="md"
          style={{ position: "sticky", bottom: 0, zIndex: 5, background: "var(--mantine-color-body)", border: "1px solid var(--mantine-color-default-border)", borderRadius: "var(--mantine-radius-lg)", boxShadow: "var(--mantine-shadow-sm)" }}
        >
          <Group gap="xs">
            {existing ? <Badge variant="light">version {existing.version}</Badge> : <Badge variant="light" color="gray">not configured</Badge>}
            {dirty && existing && <Text size="xs" c="orange">unsaved changes</Text>}
            <Code>{env}</Code>
          </Group>
          <Button leftSection={<IconDeviceFloppy size={16} />} loading={save.isPending} disabled={!!locked || (!dirty && raw === null)} onClick={doSave}>
            Save {env}
          </Button>
        </Group>
      )}
    </Stack>
  );
}
