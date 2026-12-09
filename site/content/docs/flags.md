---
title: Flags
description: Creating flags, the environment config fields, the kill switch, overrides, salt and optimistic concurrency.
---

A flag is created once per namespace and configured once per environment. This page covers both steps and the fields of the [environment config](/docs/concepts/#environment-configs).

## Creating a flag

```bash
curl -X POST $API/v1/namespaces/default/flags -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' -d '{
  "key": "banner",
  "kind": "multivariate",
  "description": "homepage banner colour",
  "variants": [
    {"key":"A","value":"red"}, {"key":"B","value":"green"}, {"key":"C","value":"blue"}
  ]
}'
```

| Rule | Detail |
|---|---|
| `key` | 1-64 characters of `a-z 0-9 - _ .` |
| `kind` | `boolean` or `multivariate` |
| `variants` | Ignored for boolean flags (always `true` and `false`). Multivariate needs at least two, with unique non-empty keys. Values are any JSON. |
| Permission | A key or user with `write` on the namespace. Approval requirements do not apply to creating a flag. |

Creating a flag that already exists returns `409 already exists`.

## Setting a config

`PUT /v1/namespaces/{ns}/flags/{key}/envs/{env}` with `{"config": {...}, "if_version": n}`. The server validates the config against the flag before saving:

- every variant named anywhere in the config must exist on the flag;
- bucket weights are not negative and sum to 100 (within 0.01);
- `off_variant` is required on multivariate flags;
- time lists are strictly ascending.

Violations return `400` with a message such as `percentage: weights sum to 110, expected 100`. The environment must exist (`404 environment not found`) and you need `write` on both the namespace and the environment. If the environment is in your [approval list](/docs/approvals/), the write is refused with `403` and you must use [promotion](/docs/promotion/) instead.

## Config fields

### enabled and the kill switch

`enabled: false` returns `off_variant` immediately, with reason `disabled`, before overrides or the strategy are looked at. Use it to switch a feature off in one environment without losing its configuration.

### off_variant

The "nothing is happening" variant. It is served by the kill switch and by [phased](/docs/strategies/phased/) strategies before their first step. On boolean flags it defaults to `false`.

### overrides

A map from `subject_id` to variant, for QA accounts and VIPs:

```json
"overrides": { "qa-user-1": "true", "ceo": "false" }
```

Overrides are checked after the kill switch and before the strategy, and win over it (reason `override`). An override only applies when the request carries a `subject_id`.

### salt

The hash input that separates one flag's buckets from another's. The default is `<namespace>/<flag>`, which already differs per flag. Set your own to deliberately reshuffle everyone, as described in [bucketing](/docs/bucketing/#salt). Promotion copies the salt too, so a user lands in the same bucket in `dev` and `prod`.

### strategy

See [strategies](/docs/strategies/).

## Versions and if_version

Each config has a [version](/docs/versions/): a number per flag that names its exact content, the same in every environment. A new config gets the flag's next number; a config the flag has had before keeps its old one, so the version can go back down on a rollback. `if_version` controls concurrency:

| `if_version` | Behaviour |
|---|---|
| omitted | overwrite whatever is there |
| `0` | create only: `409` if a config exists |
| `n` | update only if the current version is `n`: otherwise `409 version mismatch: current version is N` |

The check and the write are one compare-and-swap, so two concurrent writers cannot both succeed. A lost race returns `409 config changed concurrently, retry`.

## Reading and deleting

- `GET /v1/namespaces/{ns}/flags` lists flags; `GET .../flags/{key}` returns the flag plus the config of each environment you may read; `GET .../envs/{env}` returns one config with its version.
- `DELETE .../flags/{key}` removes the flag and its configs in every environment. Because that touches all environments, it needs `write` with environment scope `*`, and it is refused for anyone with [approval requirements](/docs/approvals/) since it would bypass them.

Every change is written to the [audit log](/docs/audit-log/).
