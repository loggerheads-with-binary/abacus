---
title: Error reference
description: HTTP status codes and the exact error messages abacus returns, grouped by status.
---

Every error abacus produces is a JSON object with one field, and the HTTP status tells the category:

```json
{ "error": "flag not found" }
```

Messages in angle brackets (like `<status>`) vary. Internal failures are logged on the server and returned as an opaque `500 internal error`.

## 400 Bad request

The request is understood but invalid.

| Message | Where |
|---|---|
| `'subject_id' is required by this flag's strategy` | [Evaluation](/docs/evaluation/#errors) |
| `'attempt' is required by this flag's strategy` | Evaluation with [rotation](/docs/strategies/rotation/) |
| `attempt starts at 1` | Evaluation with `attempt: 0` |
| `name must be 1-64 chars of a-z 0-9 - _ .` | Creating a namespace or environment |
| `key must be 1-64 chars of a-z 0-9 - _ .` | Creating a [flag](/docs/flags/#creating-a-flag) |
| `multivariate flags need >= 2 variants with unique, non-empty keys` | Creating a flag |
| `percentage: weights sum to <n>, expected 100` | Config validation, see [percentage](/docs/strategies/percentage/#fields). Same checks for `phased`. |
| `<strategy>: unknown variant '<v>'`, `<strategy>: duplicate variant '<v>'`, `<strategy>: weight must be >= 0`, `<strategy>: buckets must not be empty` | Config validation, `<strategy>` is `percentage`, `phased`, `static` or `rotation` |
| `off_variant is required for multivariate flags`, `off_variant: unknown variant '<v>'` | [Config fields](/docs/flags/#config-fields) |
| `override for '<id>': unknown variant '<v>'` | [Overrides](/docs/flags/#overrides) |
| `phased: steps must not be empty`, `phased: step times must be strictly ascending` | [Phased](/docs/strategies/phased/#fields) |
| `rotation: variants must not be empty`, `rotation: weight must be > 0` | [Rotation](/docs/strategies/rotation/#fields) |
| `window: unknown variant '<v>'`, `window default: unknown variant '<v>'`, `window: unknown timezone '<name>'`, `window: from and to must differ` | [Window](/docs/strategies/window/#fields) |
| `scheduled default: unknown variant '<v>'`, `scheduled: change times must be strictly ascending`, `scheduled: unknown variant '<v>'` | [Scheduled](/docs/strategies/scheduled/#fields) |
| `from and to must differ` | [Promotion](/docs/promotion/#request) |
| `username must be 1-64 chars of a-z 0-9 - _ .` | [Adding users](/docs/users-and-roles/#adding-users) |
| `password must be 8-256 characters` | Creating a user, [changing a password](/docs/authentication/#changing-your-password) |
| `role must be 'user' or 'admin'` | Adding users |
| `namespaces: names must be a-z 0-9 - _ . or *` (also `environments`, `approval_envs`) | Adding users and keys |
| `you cannot delete yourself` | [Deleting users](/docs/users-and-roles/#deleting-users) |
| `current_password is required`, `new password must differ from the current one` | Password change |
| `register a passkey before removing the password` | [Passkey-only](/docs/authentication/#passkey-only-accounts) |
| `this is your only way to log in: set a password first` | Removing the last passkey of a passwordless user |
| `unknown or expired challenge`, `passkey verification failed` | [Passkey](/docs/authentication/#passkeys) ceremonies |
| `name must be 1-64 characters`, `namespaces and environments must not be empty` | Creating [API keys](/docs/api-keys/#creating-a-key) |
| `unknown namespace, environment or flag` | A referenced namespace, environment or flag does not exist (for example creating a flag in an unknown namespace) |

Bodies that are not valid JSON, or miss a required field or have the wrong type, are rejected by the web framework before abacus sees them, with a plain-text message and status 400, 415 or 422 rather than the JSON shape above.

## 401 Unauthorized

| Message | Cause |
|---|---|
| `missing or invalid API key` | No token, or an unknown, revoked or expired one. See [tokens](/docs/authentication/#tokens). |
| `invalid credentials` | Failed [login](/docs/authentication/#password-login), or a wrong `current_password`. |

## 403 Forbidden

| Message | Cause |
|---|---|
| `you do not have permission for this action` | The principal's [permissions](/docs/users-and-roles/#permission-fields) do not cover the namespace or environment, or the action needs admin. |
| `password change required before using the API` | [Forced password change](/docs/authentication/#forced-password-change) is pending. |
| `this action needs a logged-in user, not an API key` | See [API keys](/docs/api-keys/#what-keys-cannot-do). |
| `'<env>' requires approval: change it through promote instead` | Direct `PUT` into an [approval](/docs/approvals/) environment. |
| `deleting a flag bypasses approvals; ask someone without approval requirements` | Flag deletion by a user with approval requirements. |
| `you cannot decide promotions into this environment`, `you cannot decide your own request` | [Deciding](/docs/approvals/#deciding) an approval. |
| `you may not add users`, `you may not delete users` | Missing `add_users` / `delete_users`. |
| `a user can only be given permissions you hold yourself (and must inherit your approval requirements)` | The ["no more than you hold" rule](/docs/users-and-roles/#adding-users). |
| `an API key cannot have more access than you do` | Creating a key. |
| `the super admin cannot be deleted`, `that user holds permissions beyond yours` | [Deleting users](/docs/users-and-roles/#deleting-users). |

## 404 Not found

`flag not found`, `flag has no config in this environment`, `no config for this flag in this environment`, `environment not found`, `environment '<env>' not found`, `flag '<flag>' has no config in '<from>'`, `user not found`, `key not found`, `approval not found`, `passkey not found`.

## 409 Conflict

| Message | Cause |
|---|---|
| `already exists` | Duplicate namespace, environment, flag, username or passkey. |
| `version mismatch: current version is <n>` | `if_version` did not match, see [versions](/docs/flags/#versions-and-if_version). |
| `config changed concurrently, retry` | Lost a race on the same config. |
| `request is already <status>` | The [approval](/docs/approvals/) was already decided or cancelled. |
| `… ('<flag>' changed since the request; request the promotion again)` | A [stale approval](/docs/approvals/#stale-requests). |
| `request was decided concurrently` | Two deciders raced. |

## 500 Internal server error

`internal error`. Look at the server log (the real message is logged as `internal error`).
