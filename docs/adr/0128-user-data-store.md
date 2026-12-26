<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0128. The user-data store of text channels: hosted by Plux or by the institution

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-9, D-21, D-28.7; plan L-18)
- **Date:** 2026-12-22
- **Requirements:** `CHN-015`–`CHN-018`, `CHN-031`

## Context and problem

Pages use a local database, a key-value store and saved state on the phone. A text channel has no
phone storage. The server must keep this data, although Plux does not host end-user data (§3.2).

## Decision drivers

- The same actions work on every channel.
- An institution that must not leave data with Plux needs a way.
- No default that nobody chose.

## Considered options

1. **One interface with two modes, chosen per app: hosted by Plux, or by the institution.**
2. Only hosted by Plux.
3. No storage on text channels.

## Decision

Chosen option: **1**, with a written exception to the non-goal for the hosted mode.

- **Scope.** Only what device storage would hold. Accounts, balances and PINs are never part of it.
- **Hosted by Plux.** Records are keyed by app, environment, user, collection and key, sealed with
  AES-256-GCM under a data key of the app that is itself wrapped (`SEC-106`). The user is stored as a
  keyed hash. Limits, retention, and export and erasure for one person (`SEC-162`) apply.
- **Hosted by the institution.** A storage delegate (endpoint with mutual TLS through `egress`, or
  a Plux Function) implements `get`, `put`, `delete` and `query` per user and collection. Erasure and
  export for one person are the institution's own duty in this mode, since Plux keeps nothing. The
  contract is versioned, grows only by optional members, and has a conformance suite.
- **Versions.** Each record has a version. A write names the version it read; a mismatch is
  `PLX-5601`, and the action's retry policy decides.
- **User.** The key is the end-user identity of the auth delegate, so the data follows the person.
- **Choice.** A plugin that uses storage actions cannot be enabled on a text channel until a mode is
  chosen. Switching is audited and moves no data.

## Consequences

- **Positive:** existing pages work; both kinds of institution are served.
- **Negative:** Plux holds personal data in the hosted mode, with the duties this brings.
- **Follow-up:** a tool that moves data between the modes.

## Options in detail

Option 2 excludes institutions with outsourcing rules. Option 3 blocks many pages for a reason a
user would not understand.
