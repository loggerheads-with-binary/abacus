import { Badge, Box, Center, FileInput, Group, Stack, Text, Title } from "@mantine/core";
import { IconUpload, type Icon } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useEnvDetails, useTags } from "../hooks";
import { autoTagColor, notifyError, readableText } from "../util";

/** Abacus mark: three rods with brass beads on a forest tile. */
export function Logo({ size = 32 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden className="ab-logo">
      <rect width="32" height="32" rx="9" fill="#2c4a39" />
      <rect x=".5" y=".5" width="31" height="31" rx="8.5" fill="none" stroke="#e9dfc4" strokeOpacity=".18" />
      <g stroke="#e9dfc4" strokeOpacity=".4" strokeWidth="1.2" strokeLinecap="round">
        <line x1="6" y1="10" x2="26" y2="10" />
        <line x1="6" y1="16" x2="26" y2="16" />
        <line x1="6" y1="22" x2="26" y2="22" />
      </g>
      <g fill="#d9b869">
        <circle cx="10" cy="10" r="2.6" />
        <circle cx="16" cy="10" r="2.6" />
        <circle cx="21" cy="16" r="2.6" />
        <circle cx="12" cy="22" r="2.6" />
        <circle cx="22" cy="22" r="2.6" />
      </g>
    </svg>
  );
}
export function Brand({ size = 30, hideName = false }: { size?: number; hideName?: boolean }) {
  return (
    <Group gap={10} wrap="nowrap">
      <Logo size={size} />
      {!hideName && <span className="ab-wordmark">abacus</span>}
    </Group>
  );
}
/** Consistent page title block with optional breadcrumb and actions. */
export function PageHeader({ title, description, actions, crumb }: { title: ReactNode; description?: ReactNode; actions?: ReactNode; crumb?: ReactNode }) {
  return (
    <Group justify="space-between" align="flex-end" wrap="wrap" gap="md">
      <Stack gap={2}>
        {crumb && (
          <Text size="xs" c="dimmed" fw={500} className="ab-eyebrow">
            {crumb}
          </Text>
        )}
        <Title order={2} className="ab-page-title">
          {title}
        </Title>
        {description && (
          <Text size="sm" c="dimmed" maw={640}>
            {description}
          </Text>
        )}
      </Stack>
      {actions && <Group gap="sm">{actions}</Group>}
    </Group>
  );
}

/** Friendly "nothing here" with an optional next step. */
export function EmptyState({ icon: I, title, text, action }: { icon: Icon; title: string; text?: ReactNode; action?: ReactNode }) {
  return (
    <Center py={48}>
      <Stack align="center" gap="xs" maw={400} ta="center">
        <span className="ab-empty-icon">
          <I size={26} stroke={1.4} />
        </span>
        <Text className="ab-serif" fw={500} size="xl" mt={8}>
          {title}
        </Text>
        {text && (
          <Text size="sm" c="dimmed">
            {text}
          </Text>
        )}
        {action && <Box mt="xs">{action}</Box>}
      </Stack>
    </Center>
  );
}

export type FlagState = "on" | "off" | "unset";
/** On / Off / Not set pill. The dot and the label both carry the state, so it never relies on colour alone. */
export function StateBadge({ state, detail, size = "md" }: { state: FlagState; detail?: string; size?: "sm" | "md" }) {
  return (
    <span className="ab-state" data-state={state} data-size={size}>
      <span className="ab-state-dot" aria-hidden />
      {state === "on" ? "On" : state === "off" ? "Off" : "Not set"}
      {detail && <span className="ab-state-detail">· {detail}</span>}
    </span>
  );
}
const envPalette = ["teal", "blue", "yellow", "orange", "grape", "cyan", "pink"];
/** Automatic colour for an environment name; prod is always red so it looks dangerous. */
export function autoEnvColor(name: string) {
  const n = name.toLowerCase();
  if (/^(prod|production|live)$/.test(n)) return "red";
  if (/^(dev|development|local)$/.test(n)) return "teal";
  if (/^(uat|stage|staging|qa|test)$/.test(n)) return "yellow";
  let h = 0;
  for (const c of n) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return envPalette[h % envPalette.length];
}

/** Colour for an environment: the one an admin picked, else the automatic one. Works as a Mantine `color` prop. */
export function useEnvColor() {
  const { data } = useEnvDetails();
  return (name: string) => data?.find((e) => e.name === name)?.color || autoEnvColor(name);
}

/** CSS colour for a Mantine colour name or a hex string. */
export const cssColor = (c: string) => (c.startsWith("#") ? c : `var(--mantine-color-${c}-5)`);

/** A tag chip: its own colour as background, with black or white text, whichever reads better. */
export function TagBadge({ name, size = "sm" }: { name: string; size?: string }) {
  const bg = useTags().data?.find((t) => t.name === name)?.color || autoTagColor(name);
  return (
    <Badge size={size} tt="none" variant="filled" style={{ background: bg, color: readableText(bg) }}>
      {name}
    </Badge>
  );
}

export function EnvDot({ name, size = 8 }: { name: string; size?: number }) {
  const color = useEnvColor()(name);
  return <span style={{ display: "inline-block", width: size, height: size, borderRadius: "50%", background: cssColor(color), flex: "none" }} />;
}

/** "5 minutes ago" style time, falling back to a date for old entries. */
export function ago(iso?: string | null) {
  if (!iso) return "";
  const s = Math.round((Date.now() - new Date(iso).getTime()) / 1000);
  if (s < 45) return "just now";
  if (s >= 7 * 86400) return new Date(iso).toLocaleDateString();
  const [div, name] = s < 3600 ? [60, "minute"] : s < 86400 ? [3600, "hour"] : [86400, "day"];
  const n = Math.max(1, Math.round(s / (div as number)));
  return `${n} ${name}${n > 1 ? "s" : ""} ago`;
}

/** Picks a .json schema file and hands back the parsed schema and the file name without ".json". */
export function SchemaFile({ onLoad, loading }: { onLoad: (schema: unknown, name: string) => void; loading?: boolean }) {
  return (
    <FileInput
      size="xs"
      clearable
      leftSection={<IconUpload size={14} />}
      accept="application/json,.json"
      placeholder="Upload a .json schema file"
      value={null}
      disabled={loading}
      onChange={async (f) => {
        if (!f) return;
        try {
          onLoad(JSON.parse(await f.text()), f.name.replace(/\.json$/i, ""));
        } catch {
          notifyError(new Error("File is not valid JSON"), "Could not read schema");
        }
      }}
    />
  );
}

/** "from → to" for a promotion request, "Rollback of env to vN" for a rollback request (from === to). */
export function ApprovalRoute({ a }: { a: { from: string; to: string; changes: { rollback_to?: number }[] } }) {
  return a.from === a.to ? (
    <>
      Rollback of <b>{a.to}</b> to v{a.changes[0]?.rollback_to}
    </>
  ) : (
    <>
      {a.from} → <b>{a.to}</b>
    </>
  );
}
