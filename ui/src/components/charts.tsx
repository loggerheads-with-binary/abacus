import { Badge, Card, Group, Stack, Text, Tooltip } from "@mantine/core";
import { IconArrowDownRight, IconArrowUpRight, IconMinus } from "@tabler/icons-react";
import type { ReactNode } from "react";
import type { Count, VariantSplit } from "../types";
import { variantColor } from "./Split";

/** Plain SVG charts: no chart library, nothing to load. Colours are Mantine palette names. */
const fill = (c: string, shade = 5) => `var(--mantine-color-${c}-${shade})`;
export const num = (n: number) => n.toLocaleString();
export const pct = (part: number, whole: number, digits = 0) => (whole > 0 ? `${((100 * part) / whole).toFixed(digits)}%` : "0%");
const SERIES = ["blue", "teal", "grape", "orange", "cyan", "pink", "lime", "violet", "yellow", "red"];
export const seriesColor = (i: number) => SERIES[i % SERIES.length];

/** A number with its change against the period before. `goodWhen` says which direction is an improvement. */
export function Stat({ label, value, previous, goodWhen = "up", hint, suffix }: { label: string; value: number; previous?: number | null; goodWhen?: "up" | "down" | "none"; hint?: ReactNode; suffix?: string }) {
  const delta = previous === undefined || previous === null ? null : previous === 0 ? (value === 0 ? 0 : null) : (100 * (value - previous)) / previous;
  const up = delta !== null && delta > 0;
  const color = delta === null || delta === 0 || goodWhen === "none" ? "gray" : (up ? goodWhen === "up" : goodWhen === "down") ? "teal" : "red";
  const Arrow = delta === null || delta === 0 ? IconMinus : up ? IconArrowUpRight : IconArrowDownRight;
  return (
    <Card padding="md">
      <Text size="xs" c="dimmed" tt="uppercase" fw={700} style={{ letterSpacing: "0.06em" }}>
        {label}
      </Text>
      <Group gap="xs" align="baseline" wrap="nowrap">
        <Text fz={28} fw={700} lh={1.2}>
          {num(value)}
          {suffix}
        </Text>
        {previous !== undefined && previous !== null && (
          <Tooltip label={`Before: ${num(previous)}`}>
            <Badge variant="light" color={color} leftSection={<Arrow size={12} />} tt="none">
              {delta === null ? "new" : `${Math.abs(delta).toFixed(delta !== 0 && Math.abs(delta) < 10 ? 1 : 0)}%`}
            </Badge>
          </Tooltip>
        )}
      </Group>
      {hint && (
        <Text size="xs" c="dimmed">
          {hint}
        </Text>
      )}
    </Card>
  );
}

/** Every bucket from `since` to `until`, so a quiet hour shows as a gap and not as a missing bar. */
export function buckets(since: Date, until: Date, bucket: "hour" | "day"): string[] {
  const out: string[] = [];
  const step = bucket === "hour" ? 3600e3 : 86400e3;
  const start = bucket === "hour" ? Math.floor(since.getTime() / step) * step : Date.UTC(since.getUTCFullYear(), since.getUTCMonth(), since.getUTCDate());
  for (let t = start; t <= until.getTime() && out.length < 2000; t += step) {
    const iso = new Date(t).toISOString();
    out.push(bucket === "hour" ? `${iso.slice(0, 13)}:00:00Z` : iso.slice(0, 10));
  }
  return out;
}
const label = (t: string, bucket: "hour" | "day") => (bucket === "hour" ? `${t.slice(5, 10)} ${t.slice(11, 16)}` : t.slice(5));

/** Stacked columns over time. `data[t][key]` is the count; keys stack in the order given. */
export function StackedColumns({ times, keys, data, bucket, colorOf, height = 170 }: { times: string[]; keys: string[]; data: Map<string, Map<string, number>>; bucket: "hour" | "day"; colorOf: (k: string) => string; height?: number }) {
  const W = 800;
  const H = height;
  const pad = { l: 36, r: 4, t: 6, b: 18 };
  const totals = times.map((t) => keys.reduce((a, k) => a + (data.get(t)?.get(k) ?? 0), 0));
  const max = Math.max(1, ...totals);
  const bw = (W - pad.l - pad.r) / Math.max(1, times.length);
  const y = (v: number) => pad.t + (H - pad.t - pad.b) * (1 - v / max);
  const every = Math.max(1, Math.ceil(times.length / 8));
  return (
    <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label="Counts over time" style={{ display: "block", overflow: "visible" }}>
      {[0, 0.5, 1].map((f) => (
        <g key={f}>
          <line x1={pad.l} x2={W - pad.r} y1={y(max * f)} y2={y(max * f)} stroke="var(--mantine-color-default-border)" strokeDasharray={f === 0 ? undefined : "3 3"} />
          <text x={pad.l - 4} y={y(max * f) + 3} textAnchor="end" fontSize={10} fill="var(--mantine-color-dimmed)">
            {max * f >= 1000 ? `${Math.round((max * f) / 100) / 10}k` : Math.round(max * f)}
          </text>
        </g>
      ))}
      {times.map((t, i) => {
        let acc = 0;
        const x = pad.l + i * bw;
        return (
          <g key={t}>
            <title>{`${t}\n${totals[i].toLocaleString()} total${keys.length > 1 ? "\n" + keys.map((k) => `${k}: ${(data.get(t)?.get(k) ?? 0).toLocaleString()}`).join("\n") : ""}`}</title>
            <rect x={x} y={pad.t} width={bw} height={H - pad.t - pad.b} fill="transparent" />
            {keys.map((k) => {
              const v = data.get(t)?.get(k) ?? 0;
              if (!v) return null;
              const top = y(acc + v);
              const h = y(acc) - top;
              acc += v;
              return <rect key={k} x={x + Math.min(1, bw * 0.1)} y={top} width={Math.max(1, bw - Math.min(2, bw * 0.2))} height={Math.max(0.5, h)} fill={fill(colorOf(k), 6)} />;
            })}
            {i % every === 0 && (
              <text x={x + bw / 2} y={H - 4} textAnchor="middle" fontSize={10} fill="var(--mantine-color-dimmed)">
                {label(t, bucket)}
              </text>
            )}
          </g>
        );
      })}
    </svg>
  );
}

/** Rows to a time -> key -> count lookup for `StackedColumns`. */
export function toMatrix(rows: { t: string; count: number; key?: string }[]) {
  const m = new Map<string, Map<string, number>>();
  for (const r of rows) {
    const k = r.key ?? "count";
    const row = m.get(r.t) ?? new Map<string, number>();
    row.set(k, (row.get(k) ?? 0) + r.count);
    m.set(r.t, row);
  }
  return m;
}

/** Share of a whole: a ring with the biggest slice named in the middle and a legend with counts and percentages. */
export function Donut({ items, size = 150, colorOf, empty = "No data" }: { items: Count[]; size?: number; colorOf?: (key: string, i: number) => string; empty?: string }) {
  const rows = items.filter((i) => i.count > 0);
  const total = rows.reduce((a, b) => a + b.count, 0);
  const r = 52;
  const C = 2 * Math.PI * r;
  const colour = (k: string, i: number) => colorOf?.(k, i) ?? seriesColor(i);
  if (!total) {
    return (
      <Text size="sm" c="dimmed">
        {empty}
      </Text>
    );
  }
  let offset = 0;
  return (
    <Group gap="lg" wrap="nowrap" align="center">
      <svg viewBox="0 0 140 140" width={size} height={size} role="img" aria-label="Share of total" style={{ flex: "none" }}>
        <g transform="rotate(-90 70 70)">
          {rows.map((x, i) => {
            const len = (x.count / total) * C;
            const el = (
              <circle key={x.key ?? "none"} cx={70} cy={70} r={r} fill="none" stroke={fill(colour(x.key ?? "(none)", i), 6)} strokeWidth={22} strokeDasharray={`${Math.max(0, len - (rows.length > 1 ? 1 : 0))} ${C}`} strokeDashoffset={-offset}>
                <title>{`${x.key ?? "(none)"}: ${num(x.count)} (${pct(x.count, total, 1)})`}</title>
              </circle>
            );
            offset += len;
            return el;
          })}
        </g>
        <text x={70} y={68} textAnchor="middle" fontSize={20} fontWeight={700} fill="currentColor">
          {pct(rows[0].count, total)}
        </text>
        <text x={70} y={84} textAnchor="middle" fontSize={9} fill="var(--mantine-color-dimmed)">
          {(rows[0].key ?? "(none)").slice(0, 16)}
        </text>
      </svg>
      <Stack gap={4} style={{ minWidth: 0 }}>
        {rows.slice(0, 8).map((x, i) => (
          <Group key={x.key ?? "none"} gap={6} wrap="nowrap">
            <span style={{ width: 10, height: 10, borderRadius: 2, flex: "none", background: fill(colour(x.key ?? "(none)", i), 6) }} />
            <Text size="xs" truncate style={{ maxWidth: 140 }}>
              {x.key ?? "(none)"}
            </Text>
            <Text size="xs" c="dimmed" ff="monospace">
              {num(x.count)} · {pct(x.count, total, 1)}
            </Text>
          </Group>
        ))}
        {rows.length > 8 && (
          <Text size="xs" c="dimmed">
            and {rows.length - 8} more
          </Text>
        )}
      </Stack>
    </Group>
  );
}

/** Ranked horizontal bars with count and share of the total. */
export function Ranking({ title, rows, color = "blue", total, nullLabel = "(none)", onPick }: { title?: string; rows: Count[]; color?: string; total?: number; nullLabel?: string; onPick?: (key: string) => void }) {
  const max = Math.max(1, ...rows.map((r) => r.count));
  const sum = total ?? rows.reduce((a, r) => a + r.count, 0);
  return (
    <Stack gap={6}>
      {title && (
        <Text fw={600} size="sm">
          {title}
        </Text>
      )}
      {rows.length === 0 && (
        <Text size="sm" c="dimmed">
          No data
        </Text>
      )}
      {rows.map((r) => (
        <div key={r.key ?? "none"}>
          <Group justify="space-between" gap="xs" wrap="nowrap">
            <Text size="xs" truncate title={r.key ?? nullLabel} style={{ cursor: onPick && r.key ? "pointer" : undefined }} onClick={() => onPick && r.key && onPick(r.key)}>
              {r.key ?? nullLabel}
            </Text>
            <Text size="xs" ff="monospace" c="dimmed" style={{ whiteSpace: "nowrap" }}>
              {num(r.count)} · {pct(r.count, sum, sum && r.count / sum < 0.1 ? 1 : 0)}
            </Text>
          </Group>
          <div style={{ height: 5, borderRadius: 3, background: "var(--mantine-color-default-border)" }}>
            <div style={{ height: 5, borderRadius: 3, background: fill(color, 6), width: `${(100 * r.count) / max}%` }} />
          </div>
        </div>
      ))}
    </Stack>
  );
}

/** One 100% bar per key, split by variant served: how each flag, plan, country... actually came out. */
export function VariantSplits({ rows, variants, empty = "No data" }: { rows: VariantSplit[]; variants: string[]; empty?: string }) {
  const keys = [...new Set(rows.map((r) => r.key))];
  const total = (k: string) => rows.filter((r) => r.key === k).reduce((a, r) => a + r.count, 0);
  keys.sort((a, b) => total(b) - total(a));
  if (!keys.length) {
    return (
      <Text size="sm" c="dimmed">
        {empty}
      </Text>
    );
  }
  return (
    <Stack gap="xs">
      <Group gap="xs">
        {variants.map((v) => (
          <Badge key={v} variant="light" tt="none" color={variantColor(variants, v)}>
            {v}
          </Badge>
        ))}
      </Group>
      {keys.map((k) => {
        const t = total(k);
        return (
          <div key={k}>
            <Group justify="space-between" gap="xs" wrap="nowrap">
              <Text size="xs" fw={600} truncate title={k}>
                {k}
              </Text>
              <Text size="xs" c="dimmed" ff="monospace">
                {num(t)} calls
              </Text>
            </Group>
            <Group gap={0} wrap="nowrap" style={{ height: 16, borderRadius: 4, overflow: "hidden", background: "var(--mantine-color-default-border)" }}>
              {variants.map((v) => {
                const c = rows.find((r) => r.key === k && r.variant === v)?.count ?? 0;
                if (!c) return null;
                return (
                  <Tooltip key={v} label={`${v}: ${num(c)} (${pct(c, t, 1)})`}>
                    <div style={{ width: `${(100 * c) / t}%`, height: "100%", background: fill(variantColor(variants, v), 6), color: "#fff", fontSize: 10, lineHeight: "16px", textAlign: "center", overflow: "hidden" }}>{c / t >= 0.12 ? pct(c, t) : ""}</div>
                  </Tooltip>
                );
              })}
            </Group>
          </div>
        );
      })}
    </Stack>
  );
}

const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
/** Weekday x hour of day (UTC): when the traffic arrives. */
export function Heatmap({ cells }: { cells: { day: number; hour: number; count: number }[] }) {
  const max = Math.max(1, ...cells.map((c) => c.count));
  const at = (d: number, h: number) => cells.find((c) => c.day === d && c.hour === h)?.count ?? 0;
  const L = 30;
  const cw = 24;
  const ch = 18;
  return (
    <svg viewBox={`0 0 ${L + 24 * cw} ${7 * ch + 16}`} width="100%" role="img" aria-label="Calls by weekday and hour, UTC" style={{ display: "block" }}>
      {DAYS.map((d, i) => (
        <text key={d} x={L - 4} y={i * ch + ch / 2 + 3} textAnchor="end" fontSize={10} fill="var(--mantine-color-dimmed)">
          {d}
        </text>
      ))}
      {Array.from({ length: 24 }, (_, h) =>
        h % 3 === 0 ? (
          <text key={h} x={L + h * cw + cw / 2} y={7 * ch + 11} textAnchor="middle" fontSize={10} fill="var(--mantine-color-dimmed)">
            {String(h).padStart(2, "0")}
          </text>
        ) : null,
      )}
      {DAYS.map((d, di) =>
        Array.from({ length: 24 }, (_, h) => {
          const c = at(di, h);
          return (
            <rect key={`${di}-${h}`} x={L + h * cw + 1} y={di * ch + 1} width={cw - 2} height={ch - 2} rx={3} fill={c ? fill("blue", 6) : "var(--mantine-color-default-border)"} opacity={c ? 0.15 + 0.85 * (c / max) : 0.4}>
              <title>{`${d} ${String(h).padStart(2, "0")}:00 UTC: ${num(c)}`}</title>
            </rect>
          );
        }),
      )}
    </svg>
  );
}

export function ChartCard({ title, hint, children, right }: { title: string; hint?: ReactNode; children: ReactNode; right?: ReactNode }) {
  return (
    <Card padding="md">
      <Group justify="space-between" align="flex-start" mb="xs" wrap="nowrap">
        <div>
          <Text fw={600}>{title}</Text>
          {hint && (
            <Text size="xs" c="dimmed">
              {hint}
            </Text>
          )}
        </div>
        {right}
      </Group>
      {children}
    </Card>
  );
}
