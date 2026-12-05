---
title: Percentage strategy
description: Fixed percentage buckets, sticky per subject id by default, or random per call.
---

The percentage strategy assigns each subject to one of several buckets by weight. With the default stickiness the same `subject_id` always lands in the same bucket, so a user sees a consistent experience across requests.

```json
{
  "strategy": {
    "type": "percentage",
    "stickiness": "id",
    "buckets": [
      { "variant": "A", "weight": 50 },
      { "variant": "B", "weight": 30 },
      { "variant": "C", "weight": 20 }
    ]
  }
}
```

The reason in the response is `percentage`.

## Fields

| Field | Rules |
|---|---|
| `buckets` | At least one. Each `variant` must exist on the flag and appear once. `weight` is a percentage, not negative, and the weights sum to 100 (tolerance 0.01). |
| `stickiness` | `"id"` (default) or `"random"`. |

A boolean 50/50 split is just two buckets named `true` and `false`.

## Stickiness

- **`id`** hashes the [salt](/docs/glossary/#salt) and `subject_id` into a point between 0 and 100 and picks the bucket that owns it. It requires `subject_id`; without one the request fails with `400`. The same id gives the same answer on every call, every instance and every restart.
- **`random`** draws a fresh random point on every call. It needs no `subject_id`, and the same id can get a different variant each time. Use it when you want a raw traffic split with no per-user consistency.

The mechanics, including why changing weights moves as few subjects as possible, are in [how bucketing works](/docs/bucketing/).

## Changing the split later

Editing the weights of a live percentage strategy changes who is in which bucket for the subjects at the boundaries. If you want to grow a rollout without anyone falling out of it, read [bucketing stability](/docs/bucketing/#stability-when-weights-change) and use the [phased strategy](/docs/strategies/phased/), which also schedules the growth. To reshuffle everyone on purpose, change the [salt](/docs/flags/#salt).

Compare with the other [strategies](/docs/strategies/).
