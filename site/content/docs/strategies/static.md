---
title: Static strategy
description: Always return one variant, no inputs needed.
---

The static strategy returns the same variant to everyone. It needs neither `subject_id` nor `attempt`, and the reason in the response is `static`.

```json
{ "strategy": { "type": "static", "variant": "true" } }
```

`variant` must be one of the flag's variant keys, otherwise saving the config fails with `400 static: unknown variant 'x'`.

## When to use it

- A feature that is fully launched in an environment: pin `true` in `prod`.
- A multivariate flag where one environment should always get one value, for example `dev` always showing variant `B`.
- A starting point before you switch to a [percentage](/docs/strategies/percentage/) or [phased](/docs/strategies/phased/) split.

Static is not the same as the [kill switch](/docs/flags/#enabled-and-the-kill-switch): `enabled: false` wins over any strategy, and [overrides](/docs/flags/#overrides) still win over a static strategy for the ids they name.

To flip a static value at a given time, use [scheduled](/docs/strategies/scheduled/). See all options on the [strategies overview](/docs/strategies/).
