---
title: Approvals
description: How promotions into protected environments are held for another user, who may decide, and why a request can go stale.
---

Approvals add a second pair of eyes to changes in the environments that matter. A user whose `approval_envs` include `prod` cannot edit `prod` directly; their [promotion](/docs/promotion/) into it becomes a pending request that someone else must approve before anything changes.

Rollbacks of an approval-gated environment use the same flow: see [rollback approvals](/docs/versions/#environments-that-need-approval).

## Who needs approval

`approval_envs` is a list on a [user](/docs/users-and-roles/#permission-fields), for example `["prod"]` (`["*"]` means every environment). It is inherited in two ways:

- **API keys** minted by that user carry the same list, so a CI key cannot bypass the review its creator is subject to.
- **Users created by that user** must carry every approval environment of their creator (or `*`), so delegation cannot shed the requirement.

For a user with `prod` in the list:

| Action | Result |
|---|---|
| `PUT` a config in `prod` | `403 'prod' requires approval: change it through promote instead` |
| Delete a flag | `403 deleting a flag bypasses approvals; ask someone without approval requirements` (any non-empty list blocks it, as deletion affects every environment) |
| Promote into `prod` | Creates a pending approval request |
| Everything else (other environments, creating flags, reading) | Unchanged |

## The request

Promoting into a gated environment stores a snapshot: for each changed flag, the source config at that moment and the version the target config had (`0` if it did not exist). The response to the promote call returns `pending_approval` with the request id. Nothing is applied yet.

Requests can be listed (`GET /v1/approvals?status=&namespace=`, newest first, at most 200) and read (`GET /v1/approvals/{id}`) by anyone who can read the namespace and the target environment. Status is `pending`, `approved`, `rejected` or `cancelled`.

## Deciding

`POST /v1/approvals/{id}/approve` and `/reject` (optional body `{"note": "..."}`). The decider must:

1. be a logged-in **user**, not an [API key](/docs/api-keys/);
2. have `write` on the namespace and the target environment, **without** being subject to approval for that environment;
3. be able to read the source environment;
4. not be the requester (for a request made by a key, not the user who minted it).

Violations return `403 you cannot decide promotions into this environment` or `403 you cannot decide your own request`. A request that is no longer pending returns `409 request is already approved` (or the current status).

On approval, every change in the request is applied in one transaction and the request becomes `approved`; the audit log records it as `config.promote:<from>:approval <id>` followed by `approval.approve`.

## Stale requests

The snapshot remembers the target version it was based on. If the target config changed in the meantime, approving fails with `409` and a message like `version mismatch: current version is 2 ('checkout' changed since the request; request the promotion again)`. Nothing is applied (all or nothing). Cancel the old request and promote again, so the reviewer always sees what will actually be applied.

## Cancelling

`POST /v1/approvals/{id}/cancel` withdraws a pending request. The requester (or, for a key, the user who minted it) and any admin may do it.

All steps are written to the [audit log](/docs/audit-log/): `approval.request`, `approval.approve`, `approval.reject` and `approval.cancel`. Rollbacks and promotions each have their own [email events](/docs/versions/#emails).
