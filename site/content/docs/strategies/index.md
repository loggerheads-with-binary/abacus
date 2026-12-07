---
title: Strategies
description: The five ways abacus decides which variant a subject gets, and what each one needs from the caller.
---

A strategy is the rule inside an [environment config](/docs/concepts/#environment-configs) that turns an [evaluation request](/docs/evaluation/) into a variant. It is chosen by `strategy.type`.

| `type` | What it does | Needs `subject_id` | Needs `attempt` | Depends on time |
|---|---|---|---|---|
| [`static`](/docs/strategies/static/) | Always one variant | no | no | no |
| [`percentage`](/docs/strategies/percentage/) | Fixed percentage buckets | yes, unless `stickiness: "random"` | no | no |
| [`phased`](/docs/strategies/phased/) | Percentage buckets that change at set times | yes, unless `stickiness: "random"` | no | yes |
| [`rotation`](/docs/strategies/rotation/) | Attempt N returns the N-th variant of a per-subject order | yes | yes | no |
| [`scheduled`](/docs/strategies/scheduled/) | One variant, switched at timestamps | no | no | yes |
| [`window`](/docs/strategies/window/) | One variant inside a daily time window in a time zone, another outside it | no | no | yes |

When a required input is missing, evaluation fails with `400` and the message `'subject_id' is required by this flag's strategy` (or `'attempt'`). See [errors](/docs/errors/).

## Order of checks

Before any strategy runs, the [config](/docs/flags/#config-fields) is checked in this order, and the first match wins:

1. `enabled: false` returns `off_variant` (reason `disabled`).
2. An entry in `overrides` for the request's `subject_id` returns that variant (reason `override`).
3. The first matching [targeting rule](/docs/targeting/) (country, country group, region, plan, segment) serves its variant, its percentage split or runs its own strategy (reason `rule`, `rule_percentage` or `rule_strategy`).
4. The strategy runs.

## Choosing one

- Same user must always see the same thing, split by percentage: [percentage](/docs/strategies/percentage/).
- Ramp from 5% to 100% over days, without people flipping back and forth: [phased](/docs/strategies/phased/).
- Show something different on each retry of the same user: [rotation](/docs/strategies/rotation/).
- Switch a plain on/off flag at midnight: [scheduled](/docs/strategies/scheduled/).
- On during business hours, every day, in a given time zone: [window](/docs/strategies/window/).
- Pin an environment to one value: [static](/docs/strategies/static/).

Every strategy above also works inside a [targeting rule](/docs/targeting/#strategies-in-rules), for just the regions, countries or plans the rule matches.

Percentage-style strategies are **sticky by default**: the variant is a pure function of the id, the [salt](/docs/glossary/#salt) and the weights, with nothing stored. See [how bucketing works](/docs/bucketing/). For worked examples, see [recipes](/docs/recipes/).

## Not supported

There are no mutually exclusive experiment groups and no persisted assignments. See [limitations](/docs/limitations/).
