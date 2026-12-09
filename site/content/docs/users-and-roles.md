---
title: Users and roles
description: Role-based access control - user, admin and super admin, the permission fields, the "no more than you hold" rule for adding and deleting users.
---

People sign in as users. Each user has a role and, for plain users, a set of permissions that limits which namespaces and environments they can touch, whether they can write, and whether they can manage other users. Users are created and deleted through the API and the dashboard; there is no self-registration.

## Roles

| Role | What it gets |
|---|---|
| `user` | Exactly the [permission fields](#permission-fields) it was granted. |
| `admin` | Everything: all namespaces and environments, write access, add and delete users, create namespaces and environments, read the global [audit log](/docs/audit-log/), list every key and user. No approval requirement. |
| `super_admin` | The same as `admin`, plus protection: it cannot be deleted and cannot be created through the API. |

For `admin` and `super_admin` the stored permission columns are ignored; they always hold every permission.

### Super admin

Migration `0001` seeds one super admin, the initial setup user, with the username `admin` and the password `admin`. It is flagged as must-change-password: until it sets a new one, only the [account endpoints](/docs/authentication/#forced-password-change) work. It can be given passkeys and made [passkey-only](/docs/authentication/#passkey-only-accounts) like anyone else. Creating a second super admin is not possible, and deleting it is refused with `403 the super admin cannot be deleted`.

## Permission fields

A `user` has these, set when it is created:

| Field | Meaning |
|---|---|
| `namespaces` | Names the user can access, or `["*"]` for all. |
| `environments` | Environment names the user can access, or `["*"]`. |
| `write` | May create flags, edit configs and promote. Without it the user can read and evaluate only. |
| `approval_envs` | Environments where the user cannot write directly and promotions need [approval](/docs/approvals/). |
| `version_envs` | Environments where the user holds Version Management and may [roll back](/docs/versions/#rolling-back) a config. Not implied by `write`. Admins hold it everywhere. |
| `add_users` | May [create users](#adding-users). |
| `delete_users` | May [delete users](#deleting-users). |

Access to a flag's config needs the namespace **and** the environment to be in scope. Creating a flag needs only the namespace. See the [flags page](/docs/flags/) for what each operation requires.

## Adding users

`POST /v1/users` with `username`, a temporary `password`, an optional `role` (`user` default, or `admin`) and the permission fields. The caller needs `add_users` or the admin role, and the new user must not exceed the caller:

**The "no more than you hold" rule.** A new user's permissions must be less than or equal to the caller's:

- the role must not rank above the caller's (user < admin < super admin) and it cannot be `super_admin`;
- `namespaces` and `environments` must be subsets of the caller's. A list containing `*` is only allowed to a caller whose list contains `*`;
- `write`, `add_users` and `delete_users` can only be granted if the caller has them;
- `approval_envs` must include every environment in the caller's own `approval_envs` (or contain `*`). A person who needs approval cannot create someone who does not.

Otherwise the call fails with `403 a user can only be given permissions you hold yourself (and must inherit your approval requirements)`. An admin can create admins and users; a plain user with `add_users` can only create plain users within their own scope.

The new user starts with `must_change_password` set, so the temporary password works only to reach the [password change](/docs/authentication/#forced-password-change). Usernames follow the [naming rules](/docs/concepts/#namespaces); passwords are 8 to 256 characters. A duplicate username returns `409 already exists`.

## Changing a user's permissions
`PATCH /v1/users/{username}` changes the permissions of an existing user. Send only the fields to change: `namespaces`, `environments`, `edit_namespaces`, `edit_environments`, `write`, `approval_envs`, `version_envs`, `add_users`, `delete_users` and `approve`. The dashboard's **Permissions** button on the Users page does the same.
- The new permissions are read on the user's **next request**. Nothing cascades: sessions stay signed in, and API keys they created keep the scope they were created with.
- The rules are those of creating a user. The caller needs `add_users` or the admin role, and the result must be less than or equal to the caller's own permissions (`403 a user can only be given permissions you hold yourself (and must inherit your approval requirements)`). The target must not hold more than the caller (`403 that user holds permissions beyond yours`).
- Only users have permissions to change: an admin or the super admin holds everything (`400`), and you cannot change your own (`400`).
- If `namespaces` or `environments` change and the edit scope was the same as the read scope, the edit scope follows, unless you send it.
- `approve` is the separate global approval switch. Only an admin changes it, on any role, as before.
- The change is in the [audit log](/docs/audit-log/) as `user.update` (or `user.approve.grant|revoke` when only `approve` changed), with the old and new user.
## Deleting users

`DELETE /v1/users/{username}` needs `delete_users` or the admin role. Besides that:

- you cannot delete yourself (`400 you cannot delete yourself`);
- you cannot delete the super admin;
- the target's role must not outrank yours and the target's permissions must be less than or equal to yours (same comparison as above), otherwise `403 that user holds permissions beyond yours`.

In one transaction, deleting a user removes their sessions, passkeys and pending passkey challenges and **revokes the [API keys](/docs/api-keys/) they created**. Approval requests they made stay in the history. The deletion is recorded in the [audit log](/docs/audit-log/).

## Seeing users

`GET /v1/users` returns every user to an admin or anyone with `add_users` or `delete_users`; everyone else sees only themselves. `GET /v1/me` returns the current user, including their effective permissions.

## Break-glass: lost super admin password

Break-glass is a command, not an API call. It runs wherever the database lives, so whoever can run it already controls the data. Use it when nobody can sign in as a super admin, or a user has lost every way to sign in.

```bash
docker compose run --rm api break-glass                  # the first super admin
docker compose run --rm api break-glass --username <name>
./abacus break-glass                                     # native build, same ABACUS_DATABASE_URL as the server
```

It:

- sets a new generated password (24 letters and digits) and prints it once on standard output. It is not stored anywhere else, so copy it at once;
- sets `must_change_password`, so the password only opens the [forced password change](/docs/authentication/#forced-password-change);
- ends every session of that user;
- records `user.break_glass` in the [audit log](/docs/audit-log/), with the actor `break-glass`.

`--username` can name any user, including a passkey-only user, who then gets a password and can sign in with it. Without it, the command targets the first super admin. An unknown user or a bad argument exits with status 1 and changes nothing.

## Not supported

There is no endpoint to reset another user's password through the API. Delete and recreate instead, or use [break-glass](#break-glass-lost-super-admin-password) on the host to reset a password. There are no user groups or custom roles. See [limitations](/docs/limitations/).

How people sign in is covered in [authentication](/docs/authentication/); services use [API keys](/docs/api-keys/).
