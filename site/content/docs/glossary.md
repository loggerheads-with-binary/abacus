---
title: Glossary
description: Short definitions of the terms used across the abacus documentation.
---

One-line definitions, each linking to the page that explains it properly.

## Approval

A held [promotion](/docs/promotion/) into an environment that the requester may not change directly. Someone else decides it. See [approvals](/docs/approvals/).

## API key

A token (`abk_…`) minted by a user for a service, never more powerful than its creator. See [API keys](/docs/api-keys/).

## Attempt

A 1-based counter you send on evaluation; only the [rotation strategy](/docs/strategies/rotation/) uses it.

## Bucket

A share of subjects, expressed as a percentage, that receives one variant in a [percentage](/docs/strategies/percentage/) or [phased](/docs/strategies/phased/) strategy.

## Cumulative range

The slice of 0 to 100 a bucket owns when buckets are laid end to end. See [bucketing](/docs/bucketing/#cumulative-ranges).

## Environment

A deployment stage (`dev`, `prod`) with its own config for every flag. See [concepts](/docs/concepts/#environments).

## Environment config

The enabled flag, off variant, salt, strategy and overrides of one flag in one environment, with a version. See [concepts](/docs/concepts/#environment-configs).

## Event id

An optional opaque id echoed in the evaluation response and written to the log. See [evaluation](/docs/evaluation/).

## Flag

A named decision point with variants, living in a namespace. A boolean flag has the variants `true` and `false`. See [flags](/docs/flags/).

## Kill switch

`enabled: false` on a config: the off variant is served regardless of the strategy. See [flags](/docs/flags/#enabled-and-the-kill-switch).

## Namespace

A grouping of flags, with `default` built in. See [concepts](/docs/concepts/#namespaces).

## Off variant

The variant served when a config is disabled or a phased rollout has not started. See [flags](/docs/flags/#off_variant).

## Override

A per-`subject_id` variant that takes priority over the strategy. See [flags](/docs/flags/#overrides).

## Passkey

A WebAuthn credential that lets a user log in without a password. See [authentication](/docs/authentication/#passkeys).

## Phase

One step of a [phased strategy](/docs/strategies/phased/): a time and the buckets that apply from then.

## Principal

Whoever makes a request: a logged-in user or an API key. See [users and roles](/docs/users-and-roles/).

## Promotion

Copying configs from one environment to another. See [promotion](/docs/promotion/).

## Reason

The field in an evaluation response saying why a variant was chosen. See [evaluation](/docs/evaluation/#reasons).

## Salt

Text mixed into the hash that decides a subject's bucket. Changing it reshuffles everyone. See [bucketing](/docs/bucketing/#salt).

## Session

A login token (`abs_…`) for a user, valid for a limited time. See [authentication](/docs/authentication/#sessions).

## Stickiness

Whether the same subject id always gets the same variant (`id`) or a fresh draw each call (`random`). See [bucketing](/docs/bucketing/#stickiness).

## Subject id

The id you evaluate for (a user, device or organisation), used as the hash input. See [concepts](/docs/concepts/#identifiers).

## Super admin

The seeded, undeletable initial user, with the same permissions as an admin. See [users and roles](/docs/users-and-roles/#super-admin).

## Variant

One of the values a flag can return, with a key and a JSON value. See [concepts](/docs/concepts/#flags-and-variants).

## Version

The number that names a config's exact content, shared by every environment of the flag (see [versions](/docs/versions/)), used for `if_version` concurrency. New content gets the flag's next number; a config seen before keeps its number. See [flags](/docs/flags/#versions-and-if_version).
