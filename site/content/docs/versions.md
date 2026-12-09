---
title: Versions and rollback
description: Every config a flag has had is kept as a version numbered per flag, so one version number means the same config in every environment. Name versions, comment on them, and roll an environment back with Version Management.
---

Every distinct config a flag has had is kept as a **version** of that flag. Versions are numbered **per flag, not per environment** (`v1`, `v2`, ...), so a number is a stable tag: `v5` is the same config wherever it appears. When a config is saved in any environment (a direct edit, a [promotion](/docs/promotion/), an applied [approval](/docs/approvals/) or a rollback), abacus checks whether the flag has ever had exactly that config. If so, the environment is simply on that existing number. If not, the config gets the flag's next number.

So promoting dev's `v5` to uat puts uat on `v5` too, and rolling uat back to `v3` puts it on `v3`, not on a new number. Environments therefore have different, overlapping sets of versions: `v5` is either in an environment's history or it is not, and when it is, it is the same `v5`. Saving the config an environment already has changes nothing. A config's numbers only ever go up for new content; they never repeat or change, and are deleted only with the flag.

Versions written before this feature existed are not available, except each config's current version. Databases that ran the earlier per-environment version of this feature are renumbered by migration `0022`: equal configs share one number, oldest first. Approval requests still pending at that moment hold the old numbers and fail with a version conflict; request them again.

The `version` of a config (in `GET`, `PUT` and evaluation responses, and for `if_version`) is this same number. Because rolling back lowers it, it no longer rises on every write. The server keeps a separate internal write counter for ordering concurrent changes.

The dashboard lists an environment's versions under **Flag, environment, Versions**, with the other environments each one is also in. Opening one shows a diff against the current config, its name and its comments.

## Names and comments

- **Name** a version (names and comments belong to the version, so every environment that has it sees them) (up to 64 characters, for example `Black Friday setup`) with `PUT .../versions/{v}/name`. Send `{"name": null}` to clear it. Needs `write` on the environment, and the environment must have been on that version. Recorded as `config.version.name`.
- **Comment** on a version with `POST .../versions/{v}/comments` (`{"body": "..."}`, up to 2000 characters). Anyone who can read the environment can comment and read comments. Comments cannot be edited or deleted.

## Rolling back

`POST /v1/namespaces/{ns}/flags/{key}/envs/{env}/versions/{v}/rollback` puts the environment back on version `v`, which it must have been on before (a version only another environment has had is reached by [promotion](/docs/promotion/)). History is not rewritten: rolling `prod` from v7 back to v4 leaves prod on v4, and v5 to v7 stay in its history. Rolling back to the version it is on is a `400`.

Send `if_version` (the version the environment is on now) to refuse the rollback if someone saved in between (`409`). Send `reason` (plain text, up to 1000 characters); it is optional for a direct rollback and recorded in the audit log.

A rollback needs **Version Management** in that environment: `version_envs` on a [user](/docs/users-and-roles/#permission-fields), a list of environments (`["*"]` for all). Someone can hold it for `dev` and not `prod`. Admins hold it everywhere. [API keys](/docs/api-keys/) never have it, so rollback is a dashboard action. It also needs `write` on the namespace and environment, and a version that still fits the flag: if its variants or the segments and country groups it names no longer exist, the rollback is refused (`400`) with the reason.

### Environments that need approval

Where a promotion into the environment would need [approval](/docs/approvals/) (the environment has `required_approvals`, or the caller has `approval_envs` covering it), so does a rollback. Nothing is applied: the call returns `pending_approval` and files a request, with a required `reason`, that the environment's approvers decide exactly like a promotion. The final approval puts the environment back on that version, and fails with `409` if the environment moved since the request. The request shows in **Approvals** as "Rollback of prod to v4"; in the API it is a request whose `from` and `to` are the same environment, and its change carries `rollback_to`.

Environments that only accept promotion but have no approval requirement take a rollback directly: the restriction is on editing a config by hand, and a rollback restores something that was already saved.

### Emails

Rollbacks have their own [notification events](/docs/configuration/), off by default and set under **System, Email notifications**: `rollback_applied` (a direct rollback, to the flag's creator and whoever rolled back), and `rollback_requested`, `rollback_approved` and `rollback_closed` (rejected or cancelled), sent to the same people as the matching promotion approval emails.

## Endpoints

All under `/v1/namespaces/{ns}/flags/{key}/envs/{env}/versions`. See the [API reference](/docs/api-overview/) for schemas.

| Method and path | Needs |
|---|---|
| `GET` | Read access. Returns the newest 200 versions this environment has been on, with name, who first saved it, who last applied it here and when, `also_in` (other environments that have it), comment count and `current`, plus `can_roll_back` and `needs_approval` for the caller. |
| `GET /{v}` | Read access. The version's full config, if this environment has been on it. |
| `PUT /{v}/name` | `write` on the environment. |
| `GET`, `POST /{v}/comments` | Read access. |
| `POST /{v}/rollback` | Version Management, as above. May return a pending approval request. |
