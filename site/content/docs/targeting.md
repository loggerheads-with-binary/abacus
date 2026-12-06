---
title: Targeting
description: Serve variants by country, sub-country or provider region and subscription plan with ordered targeting rules.
---
Targeting rules serve a variant to subjects by **country**, **region** and **plan**. They live in the environment config as `rules` and are promoted with it.

## Order of checks

1. `enabled: false` serves `off_variant` (reason `disabled`).
2. A matching [override](/docs/flags/#overrides) (reason `override`).
3. The first matching rule, top to bottom (reason `rule` or `rule_percentage`).
4. The [strategy](/docs/strategies/).

## Rules

```json
"rules": [
  { "description": "California beta", "regions": ["US-CA"], "variant": "true" },
  { "description": "Paid plans in the EU", "countries": ["DE", "FR", "NL"], "plans": ["pro", "enterprise"],
    "buckets": [{ "variant": "true", "weight": 25 }, { "variant": "false", "weight": 75 }] },
  { "description": "Not launched outside the US", "countries": ["US"], "negate": true, "variant": "false" }
]
```

| Field | Meaning |
|---|---|
| `countries` | ISO 3166-1 alpha-2 codes, uppercase (`US`, `IN`). |
| `regions` | Opaque sub-country or provider region identifiers, uppercase (`US-CA`, `IN-KA`, `ASIA-SOUTH1`). |
| `plans` | Plan names, exact match. Letters, digits, `-`, `_`, `.`; up to 64 characters. |
| `segments` | Names of [segments](#segments) in the flag's namespace. The subject must be in any one of them. |
| `negate` | `true` serves the rule when the subject does **not** match. |
| `variant` | Variant to serve. |
| `buckets` | Percentage split instead of `variant`; weights sum to 100. Needs `subject_id`, and uses the flag's salt, so a subject keeps its bucket. |
| `description` | Free text for people. |

A rule matches when every list it fills contains the subject's value: lists are ANDed, values within a list are ORed. An empty list means "any". Each rule needs at least one country, region, plan or segment, and exactly one of `variant` or `buckets`. A config holds at most 100 rules.

A subject that does not send an attribute never matches a rule that tests it (and so always matches the same rule with `negate: true`).

## Segments

A segment is a named set of countries, regions and plans, saved once per namespace and reused by any number of rules. Edit the list in one place and every flag that uses it follows.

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

Country and region values are case-insensitive. Regions are opaque identifiers, so they can use ISO-style values such as `US-CA` or provider values such as `asia-south1`. Region does not imply or constrain country.

abacus does not look up the caller's location. Send the country and region your edge or CDN reports (for example Cloudflare's `CF-IPCountry` and `cf-region-code`, or CloudFront's `CloudFront-Viewer-Country` and `CloudFront-Viewer-Country-Region`), and the plan from your billing data.

## Access log and analytics

Each evaluation's normalized `country`, `region` and `plan` are stored in the access log (migration `0015_access_log_targeting.sql`), also for unknown-flag calls. You can filter and sort `GET /v1/access-log` by them, and query them with SQL. `GET /v1/analytics` returns `by_country`, `by_region` and `by_plan`. Older rows, and calls that sent nothing, hold `NULL`. These values are stored as sent even when `ABACUS_ACCESS_LOG_SUBJECTS` hashes or drops `subject_id`.

The dashboard's **Targeting** tab edits rules, with a country picker and an "EU 27" shortcut. The **Try it** panel accepts country, region and plan.
