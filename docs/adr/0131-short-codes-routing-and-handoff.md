<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0131. Short codes belong to organisations, open apps, and can continue a flow from the app

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-10, D-24, D-28.5, D-29, D-30)
- **Date:** 2026-12-22
- **Requirements:** `USSD-012`–`USSD-014`, `USSD-035`, `USSD-036`, `GEN-001`

## Context and problem

An operator leases a short code to a company. The company may have several apps on it, and sub-codes
for frequent tasks. Who may register a code, what does it open, and how does it relate to a release?

## Decision drivers

- Nobody claims the code of somebody else.
- A code is printed on posters: changing what it opens must not need a release.
- An app without data should not be a dead end.

## Considered options

1. **Routes as audited run-time configuration of the organisation, always through an app.**
2. Routes in the signed release.
3. Codes that open a plugin.

## Decision

Chosen option: **1**.

- **Registration** needs a proof: a verification dial that arrives through the adapter with a
  one-time number, or the provider's confirmation of the route. An installation administrator
  approves it. A code belongs to one organisation.
- **Routes.** A code opens one app, or the organisation's menu of apps. A sub-code opens a plugin or
  a page through the app, because the app gives identity, language, settings and data. A root code
  that points at a plugin is refused (`PLX-3201`).
- **Menus** are generated from the enabled plugins, or from the apps of the code, and stored only
  where they were edited.
- **USSD-only apps** have no Flutter project until the Flutter channel is added.
- **From the app to USSD.** When the phone has no data connection, the app offers to continue by
  dialling the page's sub-code. Android opens the dialler with the code; iOS shows it. Nothing of the
  state in the phone travels with it.

## Consequences

- **Positive:** codes change without a release; a campaign can have its own sub-code.
- **Negative:** what a code opens is not part of what a release approval shows; the change of a
  route has its own audit entry.

## Options in detail

Option 2 ties a poster to a release. Option 3 leaves identity, language and settings undefined.
