---
title: Targeting
description: Serve variants by country, sub-country or provider region and subscription plan with ordered targeting rules.
---
Targeting rules serve a variant to subjects by **country**, **region** and **plan**. They live in the environment config as `rules` and are promoted with it.

## Order of checks

1. `enabled: false` serves `off_variant` (reason `disabled`).
2. A matching [override](/docs/flags/#overrides) (reason `override`).
3. The first matching rule, top to bottom (reason `rule`, `rule_percentage` or `rule_strategy`).
4. The [strategy](/docs/strategies/).

## Rules

```json
"rules": [
  { "description": "California beta", "regions": ["US-CA"], "variant": "true" },
  { "description": "Paid plans in the EU", "countries": ["DE", "FR", "NL"], "plans": ["pro", "enterprise"],
    "buckets": [{ "variant": "true", "weight": 25 }, { "variant": "false", "weight": 75 }] },
  { "description": "Not launched outside the US", "countries": ["US"], "negate": true, "variant": "false" },
  { "description": "Nordics ramp up over time", "country_groups": ["NORDICS"],
    "strategy": { "type": "phased", "steps": [{ "at": "2026-07-01T00:00:00Z", "buckets": [{ "variant": "true", "weight": 10 }, { "variant": "false", "weight": 90 }] }] } }
]
```

| Field | Meaning |
|---|---|
| `countries` | ISO 3166-1 alpha-2 codes, uppercase (`US`, `IN`). |
| `country_groups` | Names of [country groups](#country-groups): the built-in continents, `EU`, `EEA` and `AMERICAS`, or your own. Counts as listing all their countries. |
| `regions` | Opaque sub-country or provider region identifiers (`US-CA`, `IN-KA`, `asia-south1`). Case does not matter. A [registered region](#regions-and-aliases) and its aliases match the same callers. |
| `plans` | Plan names, exact match. Letters, digits, `-`, `_`, `.`; up to 64 characters. |
| `segments` | Names of [segments](#segments) in the flag's namespace. The subject must be in any one of them. |
| `negate` | `true` serves the rule when the subject does **not** match. |
| `variant` | Variant to serve. |
| `buckets` | Percentage split instead of `variant`; weights sum to 100. Needs `subject_id`, and uses the flag's salt, so a subject keeps its bucket. |
| `strategy` | Any [strategy](/docs/strategies/) instead of `variant`: `static`, `percentage`, `phased`, `rotation`, `scheduled` or `window`, with the same fields and the same checks as in the environment config. See [strategies in rules](#strategies-in-rules). |
| `description` | Free text for people. |

A rule matches when every list it fills contains the subject's value: lists are ANDed, values within a list are ORed. An empty list means "any". Each rule needs at least one country, country group, region, plan or segment, and exactly one of `variant`, `buckets` or `strategy`. Countries and country groups are one list: the subject's country must be in either. A config holds at most 100 rules.

A subject that does not send an attribute never matches a rule that tests it (and so always matches the same rule with `negate: true`).

### Strategies in rules
A rule can run any strategy for the subjects it matches, so region and plan targeting is not limited to a fixed variant or a percentage split. A phased rollout for one plan, a daily window for one region, a rotation for new users in one country: put the strategy in the rule.
- The strategy is checked when you save, like the environment's own: unknown variants, weights that do not sum to 100 and bad times are a 400.
- It runs with the flag's salt, so a subject that moves from one rule to the strategy keeps its place in a percentage split.
- It needs the same inputs: `subject_id` for sticky percentages, `attempt` for rotation. A missing one is the same 400 as for the environment's strategy.
- `phased` before its first step serves `off_variant`, as it does outside rules.
- The evaluation reports the reason `rule_strategy` and the index of the rule in `rule`.
- The dashboard's rule editor offers **Serve: Variant, Percentage split or Strategy**, with the same strategy editor as the environment.
## Plans
Admins keep the list of plan names in the dashboard under **System, Plans** (`GET /v1/plans`, `POST /v1/plans`, `DELETE /v1/plans/{name}`). It seeds `free`, `trial`, `starter`, `pro`, `team`, `business` and `enterprise` and is what the plan pickers in rules and segments offer. Matching is unchanged: a rule matches the exact plan string the caller sends, listed or not. Delete a stale plan once no flag config or segment names it; otherwise the delete is a `409` that lists them. The list is global and is exported and imported with the `geo` kind.

## Country groups
A country group is a named list of countries, global like tags, that rules and segments name in `country_groups`. These are built in and cannot be changed:
| Group | Countries |
|---|---|
| `AF`, `AN`, `AS`, `EUROPE`, `NA`, `OC`, `SA` | Africa, Antarctica, Asia, Europe, North America (with Central America and the Caribbean), Oceania, South America. Every country is in exactly one. |
| `AMERICAS` | `NA` and `SA` together. |
| `EU` | The 27 member states of the European Union. |
| `EEA` | `EU` plus Iceland, Liechtenstein and Norway. |
Continent codes are `NA` for North America and `AS` for Asia in group names only; `country: "NA"` is still Namibia and `AS` American Samoa. Transcontinental countries follow the common convention of geolocation databases: Russia and Cyprus in `EUROPE`; Turkey, Georgia, Armenia, Azerbaijan and Kazakhstan in `AS`; Egypt in `AF`.
Create your own with `POST /v1/geo/groups` (`{"name":"NORDICS","countries":["SE","NO","DK","FI","IS"]}`), edit them with `PUT /v1/geo/groups/{name}` and remove them with `DELETE`. Names are 1 to 32 capital letters, digits, `-` or `_`, and cannot reuse a built-in name. Everyone signed in can list groups; creating, editing and deleting is for admins.
- Groups are **global**: changing one changes every rule and segment that uses it, in every environment, within about 15 seconds on any server instance, and it does not go through [approvals](/docs/approvals/). Each change is in the [audit log](/docs/audit-log/) (`country_group.create|update|delete`).
- Saving a config or segment that names an unknown group is a 400. Deleting a group that is in use is a 409 that lists where.
- A rule whose group is missing at evaluation time, for example removed straight from the database, does not match, even when negated.
- The dashboard has them under **System, Country groups**. Starting a custom group from an existing one ("Add all countries of a group") copies its countries.
## Regions and aliases
Callers, clouds and people all name the same place differently: `Mumbai`, `BOM`, `Asia/Mumbai`, `asia-south-1`. Register the place once under a canonical name, with its aliases:
```bash
curl -X POST $API/v1/geo/regions -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"name":"asia-south-1","description":"Mumbai","aliases":["Mumbai","BOM","Asia/Mumbai"]}'
```
- A caller that sends any of the names and a rule that lists any of them meet at the canonical name. A rule for `BOM` serves a caller that sends `asia/mumbai`.
- Case does not matter. Names and aliases are unique across all regions; a clash is a 409 that names the region that has it. Canonical names are 1 to 64 letters, digits, `-`, `_` or `.`; aliases may also contain `/`.
- The access log and analytics record the canonical name, so every spelling counts together. A region you have not registered is recorded in uppercase and matched as plain text, as before.
- Deleting a region, or an alias, changes who a rule matches: a rule that listed an alias no longer meets callers that send another spelling. Rules are not rewritten.
- Regions are global and admin-managed, like country groups, and appear in **System, Regions**. Export and import them with the `geo` kind together with custom country groups.
## Segments
A segment is a named set of countries, country groups, regions and plans, saved once per namespace and reused by any number of rules. Edit the list in one place and every flag that uses it follows.

```bash
curl -X POST $API/v1/namespaces/default/segments -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"name":"eu-paying","countries":["DE","FR","NL"],"plans":["pro","enterprise"]}'
```

```json
"rules": [{ "segments": ["eu-paying"], "variant": "true" }]
```

- A subject is in a segment when it matches **every list the segment fills in** (countries AND plans in the example).
- **Nesting.** A segment can list other segments in `segments`. The subject must then be in **at least one** of them, and match the segment's own lists. A segment may consist of nested segments only. Loops, names that do not exist and chains deeper than 5 are refused when you save, and so is a change that would cause one in a segment that is already used.
- **Negate.** `"negate": true` puts the subject in the segment when it does **not** match, for example `{"name":"outside-us","countries":["US"],"negate":true}`. On a negated segment with nested ones it means "in none of them" (and not matching the lists).
- A rule with several segments matches subjects in **any** of them. Its own `countries`, `regions` and `plans` must match as well. `negate` flips the whole result.
- Saving a config that names an unknown segment is a 400. Deleting a segment that a config or another segment still uses is a 409 that names some of them.
- A segment belongs to a namespace, not an environment. Changing it takes effect in **every environment at once** and does not go through [approvals](/docs/approvals/). For that reason only users who can write to all environments of the namespace, and have no approval requirement, may create, edit or delete segments. Every change is in the [audit log](/docs/audit-log/) with the old and new lists. Anyone with read access can list them.
- If a segment, or one it nests, is missing at evaluation time (for example removed straight from the database), the rule that names it does not match, even when negated. The same goes for a loop that got into the database.
- With the Redis cache on, a segment edit is written through immediately like a flag config.

### Export and import

```bash
curl -s $API/v1/namespaces/default/segments/export -H "Authorization: Bearer $TOKEN" > segments.json
curl -s -X POST $API/v1/namespaces/staging/segments/import -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' -d "$(jq '{segments, overwrite: false, dry_run: true}' segments.json)"
```

The export is a plain document (`format`, `version`, `namespace`, `segments`) that `import` takes as it is, in the same or another namespace. Set `dry_run` to see what would happen. Existing names are skipped unless `overwrite` is true. An import is all or nothing, and nested segments can come in any order. It needs the same access as editing a segment, writes one audit entry per segment, and accepts up to 500 segments. The names `import` and `export` are reserved.

The dashboard's **Segments** page manages them, with Export and Import buttons (import shows a preview first), and the targeting tab's rule editor has a segment picker.

## Sending attributes

```bash
curl -s -X POST $API/v1/evaluate -H "Authorization: Bearer $KEY" -H 'content-type: application/json' \
  -d '{"environment":"prod","flag":"new-checkout","subject_id":"user-42","country":"us","region":"ca","plan":"pro"}'
```

Country and region values are case-insensitive. Regions are opaque identifiers, so they can use ISO-style values such as `US-CA` or provider values such as `asia-south1`, and they may contain `/` (`Asia/Mumbai`). Region does not imply or constrain country.

abacus does not look up the caller's location. Send the country and region your edge or CDN reports (for example Cloudflare's `CF-IPCountry` and `cf-region-code`, or CloudFront's `CloudFront-Viewer-Country` and `CloudFront-Viewer-Country-Region`), and the plan from your billing data.

## Access log and analytics

Each evaluation's normalized `country`, `region` and `plan` are stored in the access log (migration `0015_access_log_targeting.sql`), also for unknown-flag calls. You can filter and sort `GET /v1/access-log` by them, and query them with SQL. `GET /v1/analytics` returns `by_country`, `by_continent`, `by_region` and `by_plan`, and the variant mix per country, region and plan. See [analytics](#analytics-dashboard). Older rows, and calls that sent nothing, hold `NULL`. These values are stored as sent even when `ABACUS_ACCESS_LOG_SUBJECTS` hashes or drops `subject_id`.

The dashboard's **Targeting** tab edits rules, with pickers for countries, country groups and regions. The **Try it** panel accepts country, region and plan.
## Analytics dashboard
The **Analytics** page reads the access log and the audit log. Pick a namespace, environment, flag and period; every number is for that selection. Times are UTC.
| Tab | Shows |
|---|---|
| Overview | Calls, subjects, failures, flags, keys and countries, each against the period before; a list of what stands out in plain words; evaluations and failures over time by variant; variant and outcome shares. |
| Results | How the variants came out for each flag, environment, plan, country and region, as 100% bars, the reason each variant was served with what it means, and the config versions that answered. |
| Audience | Continents (countries rolled up with the built-in groups), plans, countries and regions. |
| Usage | A weekday-by-hour heat map of when calls arrive, and rankings of flags, environments, API keys, clients, source addresses and attempts. |
| Changes | Who changed what, from the audit log: changes over time, by kind, person, flag and environment. |
| API keys, Unknown flags | Per-key usage and the flags callers ask for that do not exist. |
