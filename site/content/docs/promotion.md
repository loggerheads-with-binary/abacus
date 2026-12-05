---
title: Environments and promotion
description: Copy flag configs from one environment to another, preview the diff with dry run, and how it interacts with approvals.
---

Promotion copies the configuration of flags from one environment to another in a single operation, so what you tested in `dev` is exactly what runs in `prod`. It is `POST /v1/namespaces/{ns}/promote`.

```bash
# preview
curl -s -X POST $API/v1/namespaces/default/promote -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' -d '{"from":"dev","to":"prod","dry_run":true}'

# apply, for two flags only
curl -s -X POST $API/v1/namespaces/default/promote -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' -d '{"from":"dev","to":"prod","flags":["banner","new-checkout"]}'
```

## Request

| Field | Meaning |
|---|---|
| `from`, `to` | Source and target environments. They must exist and differ. |
| `flags` | Optional list of flag keys. Omit it to promote every flag that has a config in `from`. Naming a flag with no config in `from` fails with `404`. |
| `dry_run` | If `true`, nothing is written and no approval request is created. |

You need read access to the namespace and `from`, and `write` on the namespace and `to`.

## What is copied

The whole [environment config](/docs/concepts/#environment-configs) is copied as it is: `enabled`, `off_variant`, `salt`, `strategy` and `overrides`. In particular:

- the [salt](/docs/flags/#salt) is copied, so a subject keeps its bucket across environments;
- timestamps in [phased](/docs/strategies/phased/) and [scheduled](/docs/strategies/scheduled/) strategies are absolute, so they are copied as they are, and may be in the past in the target;
- overrides come along, including any QA ids you only meant for `dev`. Review the diff.

A flag whose target config is already identical is reported as unchanged and not rewritten (no version bump, no audit entry).

## Response

```json
{
  "dry_run": true,
  "pending_approval": null,
  "results": [
    { "flag": "banner", "changed": true, "before": null, "after": { "enabled": true, "strategy": { "...": "..." } } }
  ]
}
```

`before` is the current target config (`null` if the flag had none) and `after` is what the target becomes, so a dry run is the diff. All changes are applied in one transaction: if one fails, none are written.

Applied promotions overwrite the target without an `if_version` check, as promotion's purpose is to make the target match the source. Each one bumps the target's [version](/docs/flags/#versions-and-if_version) and is recorded in the [audit log](/docs/audit-log/) as `config.promote:<from>`.

## When approval is required

If the caller has [`to` in their approval list](/docs/approvals/), nothing is applied. The changed flags are held as one request and the response carries its id in `pending_approval`. Someone else then [approves it](/docs/approvals/#deciding). A dry run for such a caller still shows the diff and creates no request. If nothing would change, no request is created either.

Promotion is the only way a gated user can change a gated environment; [direct edits are refused](/docs/flags/#setting-a-config).
