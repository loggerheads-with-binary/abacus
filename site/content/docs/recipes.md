---
title: Recipes
description: Copy-paste setups for common needs - gradual rollouts, A/B/C by attempt, timed windows, QA overrides, approved promotions and passkey-only accounts.
---

Each recipe shows the config body for `PUT /v1/namespaces/{ns}/flags/{key}/envs/{env}` (see [flags](/docs/flags/#setting-a-config)) unless it says otherwise. The shell snippets assume `API`, `TOKEN` and an `H` header array as in the [quickstart](/docs/quickstart/).

## A consistent 50/50 A/B test

Each user always sees the same side. Use a multivariate flag with variants `A` and `B`, `off_variant` `A`:

```json
{ "off_variant": "A",
  "strategy": { "type": "percentage",
    "buckets": [ {"variant":"A","weight":50}, {"variant":"B","weight":50} ] } }
```

Evaluate with the user's id as `subject_id`. See [percentage](/docs/strategies/percentage/) and [bucketing](/docs/bucketing/).

## Gradual rollout

25% today, 50% tomorrow, everyone the day after, on a boolean flag. People who are in stay in, as explained in [phased](/docs/strategies/phased/#why-growing-a-rollout-does-not-flip-users):

```json
{ "strategy": { "type": "phased", "ramp": "step", "steps": [
  { "at": "2026-12-03T00:00:00Z", "buckets": [ {"variant":"true","weight":25}, {"variant":"false","weight":75} ] },
  { "at": "2026-12-04T00:00:00Z", "buckets": [ {"variant":"true","weight":50}, {"variant":"false","weight":50} ] },
  { "at": "2026-12-05T00:00:00Z", "buckets": [ {"variant":"true","weight":100}, {"variant":"false","weight":0} ] }
] } }
```

Before 3 December nobody is in (`false`, reason `before_first_phase`). Use `"ramp": "linear"` for a smooth climb instead of jumps. To stop a rollout immediately, set `"enabled": false`: the [kill switch](/docs/flags/#enabled-and-the-kill-switch) wins over the strategy.

## A, B, C by attempt

Show a different banner each time the same user retries. Variants `A`, `B`, `C` on a multivariate flag:

```json
{ "off_variant": "A",
  "strategy": { "type": "rotation", "after": "random", "variants": [
    {"variant":"A"}, {"variant":"B"}, {"variant":"C"} ] } }
```

```bash
curl -s -X POST $API/v1/evaluate "${H[@]}" \
  -d '{"environment":"prod","flag":"banner","subject_id":"user-42","attempt":2}'
```

Attempts 1, 2 and 3 return all three variants in a per-user order; attempt 4 and beyond return a random one. Your service must send the attempt number. Details: [rotation](/docs/strategies/rotation/).

## Scheduled off and on

Turn a feature off at midnight and back on at 08:00 tomorrow, for everyone, without people-level bucketing:

```json
{ "strategy": { "type": "scheduled", "default": "true", "changes": [
  { "at": "2026-12-04T00:00:00Z", "variant": "false" },
  { "at": "2026-12-04T08:00:00Z", "variant": "true" }
] } }
```

Times are UTC (`Z`), or carry an explicit offset such as `+05:30`. See [scheduled](/docs/strategies/scheduled/).

## Business hours window

On from 09:00 to 17:30 London time on weekdays, off otherwise, with no dates to maintain:

```json
{ "strategy": { "type": "window", "variant": "true", "default": "false",
  "from": "09:00", "to": "17:30", "timezone": "Europe/London",
  "days": ["Mon", "Tue", "Wed", "Thu", "Fri"] } }
```

See [window](/docs/strategies/window/).

## Let QA see the new variant in production

Add overrides on top of any strategy:

```json
{ "overrides": { "qa-user-1": "true", "qa-user-2": "true" },
  "strategy": { "type": "static", "variant": "false" } }
```

The override wins over the strategy but not over the kill switch. Overrides need a `subject_id` on the request. See [flags](/docs/flags/#overrides).

## Promote dev to prod with approval

Alice has `approval_envs: ["prod"]`; Bob can write to `prod` without approval.

```bash
# Alice previews, then promotes: this creates a request instead of changing prod
curl -s -X POST $API/v1/namespaces/default/promote -H "Authorization: Bearer $ALICE" \
  -H 'content-type: application/json' -d '{"from":"dev","to":"prod","dry_run":true}'
curl -s -X POST $API/v1/namespaces/default/promote -H "Authorization: Bearer $ALICE" \
  -H 'content-type: application/json' -d '{"from":"dev","to":"prod"}'
# -> { "pending_approval": "<id>", ... }

# Bob reviews the changes in the request and approves
curl -s "$API/v1/approvals/<id>" -H "Authorization: Bearer $BOB"
curl -s -X POST "$API/v1/approvals/<id>/approve" -H "Authorization: Bearer $BOB" \
  -H 'content-type: application/json' -d '{"note":"checked in dev"}'
```

If someone changed `prod` between request and approval, approving returns `409` and Alice must promote again. See [promotion](/docs/promotion/) and [approvals](/docs/approvals/).

## A read-only key for one service

```bash
curl -s -X POST $API/v1/keys "${H[@]}" \
  -d '{"name":"checkout-prod","namespaces":["default"],"environments":["prod"]}'
```

Store the returned `token`, shown once, in the service's secrets. See [API keys](/docs/api-keys/).

## A passkey-only account

1. An admin [creates the user](/docs/users-and-roles/#adding-users) with a temporary password.
2. The user logs in and sets a new password ([forced change](/docs/authentication/#forced-password-change)).
3. In the dashboard they register a passkey ([ceremony](/docs/authentication/#registering-a-passkey)).
4. They remove the password: `DELETE /v1/me/password`. Login is now by passkey only.

Keep a second passkey on another device: there is [no recovery](/docs/limitations/#users-and-authentication) if all are lost.

## Run a safe kill switch drill

Set `"enabled": false` on a flag in `dev`, evaluate it (reason `disabled`, the `off_variant` is served), then set it back. Every step appears in the [audit log](/docs/audit-log/) as `config.update`.
