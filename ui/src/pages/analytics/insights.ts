import type { Stats } from "../../types";

export interface Insight {
  tone: "good" | "info" | "warn";
  text: string;
}
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const p = (part: number, whole: number) => (whole ? (100 * part) / whole : 0);
const fmt = (x: number) => (x >= 10 ? Math.round(x).toString() : x.toFixed(1));
const sum = (rows: { count: number }[]) => rows.reduce((a, r) => a + r.count, 0);

/** Plain-language findings from one analytics response. `period` reads after "in the": "last 24 hours". */
export function insights(s: Stats, period: string): Insight[] {
  const out: Insight[] = [];
  const k = s.kpis;
  if (!k.calls) return out;

  if (s.previous && s.previous.calls > 0) {
    const d = p(k.calls - s.previous.calls, s.previous.calls);
    if (Math.abs(d) >= 5) out.push({ tone: "info", text: `Calls are ${d > 0 ? "up" : "down"} ${fmt(Math.abs(d))}% on the period before (${s.previous.calls.toLocaleString()} to ${k.calls.toLocaleString()}).` });
    else out.push({ tone: "info", text: `Call volume is steady: within 5% of the period before.` });
  } else if (s.previous && s.previous.calls === 0) {
    out.push({ tone: "info", text: `Nothing was evaluated in the period before, so these are all new calls.` });
  }

  if (k.failed > 0) {
    const rate = p(k.failed, k.calls);
    const kinds = s.by_outcome.filter((o) => o.key !== "ok").map((o) => `${o.count.toLocaleString()} ${(o.key ?? "").replace("_", " ")}`);
    out.push({ tone: rate >= 1 ? "warn" : "info", text: `${fmt(rate)}% of calls failed (${kinds.join(", ")}). Open Unknown flags for who asked for what.` });
  } else {
    out.push({ tone: "good", text: `Every call in the ${period} was served: no unknown flags, no wrong kinds.` });
  }

  const top = s.by_flag[0];
  if (top && s.by_flag.length > 1 && p(top.count, s.total) >= 50) out.push({ tone: "info", text: `${top.key} takes ${fmt(p(top.count, s.total))}% of all served evaluations.` });

  // flags whose variant mix has collapsed to one outcome
  const perFlag = new Map<string, Map<string, number>>();
  for (const r of s.flag_variants) perFlag.set(r.key, (perFlag.get(r.key) ?? new Map()).set(r.variant, r.count));
  const stuck: string[] = [];
  for (const [flag, m] of perFlag) {
    const t = [...m.values()].reduce((a, b) => a + b, 0);
    if (t >= 20 && Math.max(...m.values()) / t >= 0.99) stuck.push(flag);
  }
  if (stuck.length) out.push({ tone: "info", text: `${stuck.length === 1 ? "This flag serves" : "These flags serve"} one variant to nearly everyone: ${stuck.slice(0, 5).join(", ")}${stuck.length > 5 ? ` and ${stuck.length - 5} more` : ""}. Finished rollouts can be cleaned up.` });

  const reason = (names: string[]) => sum(s.by_reason.filter((r) => r.key !== null && names.some((n) => r.key!.startsWith(n))));
  const rules = reason(["rule"]);
  if (rules) out.push({ tone: "info", text: `${fmt(p(rules, s.total))}% of evaluations were decided by a targeting rule; the rest by the flag's own strategy.` });
  const overrides = reason(["override"]);
  if (overrides) out.push({ tone: "info", text: `${fmt(p(overrides, s.total))}% were served from per-subject overrides.` });
  const off = reason(["disabled"]);
  if (off) out.push({ tone: off / s.total >= 0.5 ? "warn" : "info", text: `${fmt(p(off, s.total))}% were served the off variant because the flag is disabled in that environment.` });

  const noCountry = s.by_country.find((c) => c.key === null)?.count ?? 0;
  if (s.total && noCountry === s.total) out.push({ tone: "info", text: `No call sent a country, so country and country group rules cannot match.` });
  else if (noCountry && p(noCountry, s.total) >= 20) out.push({ tone: "warn", text: `${fmt(p(noCountry, s.total))}% of calls sent no country. Country targeting skips them.` });
  const noPlan = s.by_plan.find((c) => c.key === null)?.count ?? 0;
  if (s.by_plan.length > 1 && noPlan && p(noPlan, s.total) >= 20) out.push({ tone: "info", text: `${fmt(p(noPlan, s.total))}% of calls sent no plan, so plan rules skip them.` });

  const cont = s.by_continent[0];
  if (cont && s.by_continent.length > 1 && cont.key !== "unknown") out.push({ tone: "info", text: `Most located traffic comes from ${cont.key} (${fmt(p(cont.count, sum(s.by_continent.filter((c) => c.key !== "unknown"))))}% of calls with a country), across ${k.countries} countr${k.countries === 1 ? "y" : "ies"}.` });

  const peak = [...s.heatmap].sort((a, b) => b.count - a.count)[0];
  if (peak && s.heatmap.length > 3) out.push({ tone: "info", text: `Busiest slot: ${DAYS[peak.day]} ${String(peak.hour).padStart(2, "0")}:00 UTC (${peak.count.toLocaleString()} calls).` });

  if (k.subjects > 0 && k.served > k.subjects) out.push({ tone: "info", text: `${k.subjects.toLocaleString()} distinct subjects, about ${fmt(k.served / k.subjects)} evaluations each.` });

  const key = s.by_key[0];
  if (key?.key && s.by_key.length > 1 && p(key.count, s.total) >= 80) out.push({ tone: "info", text: `The API key ${key.key} makes ${fmt(p(key.count, s.total))}% of calls.` });
  return out;
}
