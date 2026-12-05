---
title: Scheduled strategy
description: Serve one variant and switch it at timestamps, with no subject id needed.
---

The scheduled strategy serves a single variant that changes at the times you list. It is the tool for timed on/off windows such as "false at midnight, true again tomorrow morning". It needs neither `subject_id` nor `attempt`, so everyone gets the same answer at any moment. The reason is `scheduled`.

```json
{
  "strategy": {
    "type": "scheduled",
    "default": "true",
    "changes": [
      { "at": "2026-12-04T00:00:00Z", "variant": "false" },
      { "at": "2026-12-04T08:00:00Z", "variant": "true" }
    ]
  }
}
```

## Behaviour

- Before the first change, `default` is served.
- From each `at` time onwards, that change's `variant` is served, until the next change.
- After the last change, its variant stays.

The server compares each `at` with its own clock on every request.

## Fields

| Field | Rules |
|---|---|
| `default` | A known variant key. |
| `changes` | May be empty (then it behaves like [static](/docs/strategies/static/)). `at` is an RFC 3339 timestamp, strictly ascending; `variant` must exist on the flag. |

It works on any flag, not only booleans, but it switches everyone at once. To move a percentage of users gradually, use [phased](/docs/strategies/phased/).

## Interactions

- The [kill switch](/docs/flags/#enabled-and-the-kill-switch) and [overrides](/docs/flags/#overrides) are checked first and win over the schedule.
- [Promotion](/docs/promotion/) copies the absolute timestamps.
- Times in the past are valid: the latest change whose time has passed is the one in effect.

For a window that repeats every day, use [window](/docs/strategies/window/). More examples are in [recipes](/docs/recipes/#scheduled-off-and-on). See also the [strategies overview](/docs/strategies/).
