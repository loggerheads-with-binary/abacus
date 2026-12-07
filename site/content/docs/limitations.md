---
title: Limitations and roadmap
description: What abacus deliberately does not do yet, so you can plan around it.
---

abacus is at its first usable iteration. This page lists what is not built, so you are not surprised in production. Items under "Possible next steps" are ideas the design leaves room for, not commitments.

## Evaluation

- **No caching.** Every [evaluation](/docs/evaluation/) reads the database. Cache in your service for hot paths.
- **No batch evaluation.** One flag per request.
- **No mutually exclusive experiment groups.** Two flags can put the same user in treatment at once. A distinct [salt](/docs/flags/#salt) per flag keeps them statistically independent, nothing more.
- **No persisted assignments.** Stickiness is a [hash](/docs/bucketing/), not a stored fact. It survives restarts and multiple instances, but not changes to the salt, the weights or the order of buckets. Reducing and then increasing a percentage, for example, can move users that a stored-assignment system would keep.
- **No conversion metrics.** [Analytics](/docs/targeting/#analytics-dashboard) shows which variants were served, to whom, when and why, not what the subjects did afterwards. Join the `event_id` with your own events for that.

## Flags and configuration

- **No editing of a flag after creation**: its variants, kind and description are fixed. Create a new flag instead.
- **No namespace or environment deletion or renaming.**
- **No config history endpoint or rollback.** The [audit log](/docs/audit-log/) keeps the old and new config of every change, so you can restore by hand.
- **No per-environment approval policy.** [Approvals](/docs/approvals/) are a property of the user (and their keys), they are not configured on an environment. There are no notifications and no multi-approver rules.

## Security and operations

- **No rate limiting or lockout**, including on login. The seeded `admin` / `admin` account is a risk until you change it; see [deployment](/docs/deployment/#applying-the-schema).
- **No request-size limits.** Apply them at your reverse proxy.
- **No API key expiry.** Revoke them manually.
- **Logins and reads are not audited.**
- **No built-in migrations**: the schema is applied externally, by design.
- **No built-in TLS.**

## Users and authentication

- **No endpoint to reset another user's password.** Delete and recreate, or use break-glass on the host.
- **No invitations or email.** An admin hands over the temporary password.
- **No account recovery through the API.** A passkey-only user who loses every passkey, or anyone with a forgotten password, is fixed by an admin (delete and recreate) or by [break-glass](/docs/users-and-roles/#break-glass-lost-super-admin-password) on the host.
- **No MFA on top of passwords.** Use [passkeys](/docs/authentication/#passkeys) if you want a phishing-resistant factor.
- **Username-first passkey login only.** Discoverable (username-less) credentials are not used.
- **No user groups, no custom roles**; just [the three roles](/docs/users-and-roles/#roles).
- **No single sign-on.**

## Possible next steps

Ideas that fit the current design: a cache with change notification, batch evaluation, stored sticky assignments for experiments, conversion counters per variant, and per-environment approval policies. If one of these matters to you, say so; none is scheduled.

Back to the [introduction](/docs/) or the [strategies overview](/docs/strategies/).
