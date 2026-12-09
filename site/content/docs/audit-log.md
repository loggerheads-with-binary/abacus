---
title: Audit log
description: What is recorded, the action names, how to query the log, and who may read it.
---

Every state change in abacus writes an audit entry in the same transaction as the change: who did it, what, where, and the old and new values. The log is append-only from the application's point of view: no endpoint edits entries. The super admin can delete entries older than a chosen number of days (at least 7) from the System page's maintenance tab, or with `POST /v1/system/audit-log/truncate`. Each truncation writes its own `system.audit_log.truncate` entry.

## Querying

`GET /v1/audit?namespace=&limit=`, newest first. `limit` defaults to 100 and is clamped to 1-1000.

- **With `namespace`**: any principal that can read that namespace.
- **Without it** (the global log): [admins](/docs/users-and-roles/) only.

Entries from actions with no namespace (users, API keys, environments, passkeys, passwords) appear only in the global log.

```json
{
  "id": 14, "ts": "2026-12-03T08:17:35.283Z",
  "actor": "user:alice", "action": "config.update",
  "namespace": "default", "flag": "checkout", "env": "dev",
  "old": null, "new": { "enabled": true, "strategy": { "...": "..." } }
}
```

`actor` is `user:<username>` or `key:<key name>`. `old` and `new` are JSON, or `null` when not applicable. Config entries hold the full config.

## Action names

| Action | When |
|---|---|
| `namespaces.create`, `environments.create` | An admin created one |
| `flag.create`, `flag.delete` | [Flag](/docs/flags/) created or deleted |
| `config.update` | A config was written with `PUT` (`old` is the previous config) |
| `config.promote:<from>` | [Promotion](/docs/promotion/) applied directly |
| `config.promote:<from>:approval <id>` | A promotion applied by an [approval](/docs/approvals/); `actor` is the approver |
| `config.rollback`, `config.rollback:approval <id>`, `config.version.name` | A [rollback](/docs/versions/#rolling-back) applied directly or by an approval (`actor` is the approver), or a version name. A rollback request is an `approval.request` |
| `plan.create`, `plan.delete` | A [plan](/docs/targeting/#plans) |
| `approval.request`, `approval.approve`, `approval.reject`, `approval.cancel` | Approval lifecycle |
| `user.create`, `user.delete` | [Users](/docs/users-and-roles/) |
| `user.update`, `user.approve.grant`, `user.approve.revoke` | A user's [permissions were changed](/docs/users-and-roles/#changing-a-users-permissions); `old` and `new` hold the whole user |
| `region.create`, `region.update`, `region.delete` | A [region and its aliases](/docs/targeting/#regions-and-aliases) |
| `country_group.create`, `country_group.update`, `country_group.delete` | A custom [country group](/docs/targeting/#country-groups) |
| `user.break_glass` | [Break-glass](/docs/users-and-roles/#break-glass-lost-super-admin-password), recorded with the actor `break-glass` |
| `user.password_change`, `user.password_remove` | Own password, see [authentication](/docs/authentication/) |
| `passkey.add`, `passkey.remove` | [Passkeys](/docs/authentication/#passkeys) |
| `key.create`, `key.revoke` | [API keys](/docs/api-keys/) |

## What is not logged

- Evaluations ([only a log line](/docs/evaluation/#logging) with `event_id`).
- Logins and logouts, and failed attempts.
- Reads.
- Secrets: password hashes and tokens never appear. A created API key's token is not in its `key.create` entry.

Timestamps are UTC with millisecond precision. See also the [glossary](/docs/glossary/).
