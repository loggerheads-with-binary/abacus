---
title: Core concepts
description: Namespaces, environments, flags, variants, environment configs and the identifiers you send on evaluation.
---

abacus has a small model: a flag lives in a namespace, has variants, and carries one independent config per environment. This page defines each piece and points to the page that goes deeper.

## Namespaces

A namespace groups flags, for example one per product or team. Flag keys are unique within a namespace, not globally. The namespace `default` is created by `init.sql`; [admins](/docs/users-and-roles/) create more. [Users](/docs/users-and-roles/) and [API keys](/docs/api-keys/) are scoped to a list of namespaces (or `*` for all). Evaluation falls back to `default` when you omit `namespace`.

Names (namespaces, environments, flag keys and usernames) are 1 to 64 characters from `a-z`, `0-9`, `-`, `_` and `.`.

## Environments

An environment is a deployment stage such as `dev`, `uat` or `prod`. The set is global, created by an admin, and none exist after installation. A flag's behaviour is configured separately in each one, and permissions can be limited per environment. Configs move between environments by [promotion](/docs/promotion/).

## Flags and variants

A [flag](/docs/flags/) has a key, a kind and a list of variants. Each variant has a `key` (what strategies refer to) and a JSON `value` (what callers receive).

- `boolean` flags always have the variants `true` (value `true`) and `false` (value `false`).
- `multivariate` flags have two or more variants you define, with arbitrary JSON values.

A flag's variants cannot be edited after creation in this version, see [limitations](/docs/limitations/).

## Environment configs

An environment config is what a flag does in one environment. It is the unit that is edited, versioned and [promoted](/docs/promotion/):

| Field | Meaning |
|---|---|
| `enabled` | Kill switch. `false` serves `off_variant` whatever the strategy says. Defaults to `true`. |
| `off_variant` | Served when disabled or before a [phased](/docs/strategies/phased/) rollout starts. Defaults to `false` on boolean flags; required on multivariate flags. |
| `salt` | Input to the [hash](/docs/bucketing/). Defaults to `<namespace>/<flag>`. |
| `strategy` | One of the [five strategies](/docs/strategies/). |
| `overrides` | `subject_id` to variant, checked before the strategy. |
| `rules` | [Targeting rules](/docs/targeting/) by country, region and plan, checked after overrides and before the strategy. |

Every successful write bumps an integer **version**, starting at 1. Writers can pass `if_version` for optimistic concurrency, and evaluation responses include the version that produced them. Details are in [flags](/docs/flags/#versions-and-if_version).

## Identifiers

Three optional fields on [evaluation](/docs/evaluation/) shape the result:

- **`subject_id`**: who you are evaluating, such as a user, device or org id. It is the hash input for stickiness and rotation. Most strategies require it; [static](/docs/strategies/static/), [scheduled](/docs/strategies/scheduled/) and `stickiness: random` do not.
- **`attempt`**: a 1-based counter, required only by [rotation](/docs/strategies/rotation/).
- **`event_id`**: an opaque correlation id. It is echoed in the response and written to the server log, and nothing else uses it.

## Who calls what

Services use [API keys](/docs/api-keys/) (`abk_…`); people use the dashboard with a session (`abs_…`) obtained by [logging in](/docs/authentication/). Both resolve to the same permission model, described in [users and roles](/docs/users-and-roles/).

See the [glossary](/docs/glossary/) for one-line definitions of every term.
