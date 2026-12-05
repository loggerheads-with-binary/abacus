---
title: Phased strategy
description: Percentage buckets that change at scheduled times, as steps or a linear ramp, for gradual rollouts.
---

The phased strategy is a [percentage strategy](/docs/strategies/percentage/) whose weights change over time. Use it for rollouts such as "25% today, 50% tomorrow, 100% the day after", or to shift traffic between variants of an experiment.

```json
{
  "strategy": {
    "type": "phased",
    "stickiness": "id",
    "ramp": "step",
    "steps": [
      { "at": "2026-12-03T00:00:00Z",
        "buckets": [ {"variant":"true","weight":25}, {"variant":"false","weight":75} ] },
      { "at": "2026-12-04T00:00:00Z",
        "buckets": [ {"variant":"true","weight":50}, {"variant":"false","weight":50} ] },
      { "at": "2026-12-05T00:00:00Z",
        "buckets": [ {"variant":"true","weight":100}, {"variant":"false","weight":0} ] }
    ]
  }
}
```

The reason is `phased`, or `before_first_phase` when the first step has not started.

## Fields

| Field | Rules |
|---|---|
| `steps` | Not empty. `at` is an RFC 3339 timestamp (use UTC, `Z`), strictly ascending. Each step's `buckets` follow the [percentage rules](/docs/strategies/percentage/#fields) (sum to 100, known variants, no duplicates). |
| `stickiness` | `"id"` (default, needs `subject_id`) or `"random"`. |
| `ramp` | `"step"` (default) or `"linear"`. |

## Which step applies

- **Before the first step**: the [`off_variant`](/docs/flags/#off_variant) is returned, with reason `before_first_phase`. A rollout that has not started serves the "off" value to everyone.
- **From a step's time until the next**: that step's buckets apply.
- **After the last step**: the last step's buckets stay in force indefinitely.

## Step and linear ramps

With `ramp: "step"` the weights jump to the next step's values at its `at` time.

With `ramp: "linear"` the weights are interpolated between the current step and the next one, by how far `now` is between their times, so the rollout grows continuously. At the midpoint between a 25% step and a 50% step, 37.5% of subjects are in. A variant that is missing from one of the two steps counts as weight 0 there. After the last step there is nothing to interpolate towards, so its weights hold.

## Why growing a rollout does not flip users

Buckets own consecutive ranges of 0 to 100 in the order listed (see [cumulative ranges](/docs/bucketing/#cumulative-ranges)). A subject keeps its variant for as long as that variant's range only grows. In the example above, `true` is first, so its range goes from 0-25 to 0-50 to 0-100: everyone already in stays in, and new subjects join. With two variants this holds whichever of them you list first, as long as the growing variant is the one gaining weight.

With three or more variants, a variant in the **middle** of the list shifts when any variant before it changes size, which can move subjects between variants even if its own weight did not change. List the variants you will be growing first or last, and see [bucketing stability](/docs/bucketing/#stability-when-weights-change).

Shrinking works the same way in reverse: subjects leave the variant in the part of its range that is cut off, and nobody else moves.

## Practical notes

- The time check uses the server clock when the request arrives. There is no caching, so a new step takes effect on the next evaluation.
- Because steps are part of the config, [promoting](/docs/promotion/) a phased config copies its absolute timestamps. If `prod` should start later than `dev`, edit the times after promoting, or write the config directly.
- With `stickiness: "random"` each call is an independent draw from the current weights.

See also [scheduled](/docs/strategies/scheduled/) for flipping a whole flag at a time, and [recipes](/docs/recipes/#gradual-rollout).
