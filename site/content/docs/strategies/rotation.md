---
title: Rotation strategy
description: Walk each subject through the variants across attempts, in a stable per-subject order, then fall back to random, cycle, first or last.
---

The rotation strategy answers "what should this user see on their first try, second try, third try?". Each subject gets a stable, pseudo-random ordering of the variants; attempt 1 returns the first, attempt 2 the second, and so on. Different subjects get different orders, so across a population every variant is shown first about equally often.

```json
{
  "off_variant": "A",
  "strategy": {
    "type": "rotation",
    "variants": [
      { "variant": "A" },
      { "variant": "B", "weight": 1 },
      { "variant": "C", "weight": 1 }
    ],
    "after": "random"
  }
}
```

The reason is `rotation` while the attempt is within the list, and `rotation_exhausted` beyond it.

## Inputs

Both are required: [`subject_id`](/docs/glossary/#subject-id) seeds the order and [`attempt`](/docs/glossary/#attempt) selects the position. `attempt` is 1-based; `0` fails with `400 attempt starts at 1`. abacus does not count attempts for you, so your service must send the number.

## Fields

| Field | Rules |
|---|---|
| `variants` | Not empty, each a known variant, no duplicates. `weight` is optional (default 1) and must be greater than 0. These are relative weights, with no need to sum to 100. |
| `after` | What attempts beyond the list length return. See below. |

On a multivariate flag you still need `off_variant` in the config, even though rotation itself never uses it unless the flag is disabled.

## How the order is chosen

For each variant, abacus hashes `salt:subject_id:variant` to a number `u` in (0, 1) and computes the key `u^(1/weight)`. The variants are sorted by key, largest first. This is a weighted shuffle: with equal weights every order is equally likely, and a heavier variant tends to appear earlier. The order depends only on the salt, the subject and the weights, so the same subject always sees the same sequence on every instance, with nothing stored. See [bucketing](/docs/bucketing/#rotation-order).

If you have three variants, attempts 1 to 3 give each subject all three exactly once, in the order that subject's hash produced.

## After the list

`after` decides attempts past the last variant (attempt 4 for three variants), always with reason `rotation_exhausted`:

| `after` | Result |
|---|---|
| `random` (default) | A random variant, drawn fresh on each call and weighted by the `weight` values. Not repeatable. |
| `cycle` | Starts over: attempt 4 equals attempt 1, attempt 5 equals attempt 2, and so on. |
| `first` | The subject's first variant. |
| `last` | The subject's last variant. |

## Salt and reshuffling

Changing the [salt](/docs/flags/#salt) or the weights changes every subject's order. Do that only when you want a fresh start. Compare the other [strategies](/docs/strategies/), or see the [A/B/C recipe](/docs/recipes/#a-b-c-by-attempt).
