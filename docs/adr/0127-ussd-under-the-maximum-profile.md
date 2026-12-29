<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0127. USSD under the maximum profile needs an audited exception that names its factors

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-14; plan L-13)
- **Date:** 2026-12-22
- **Requirements:** `USSD-026`, `SEC-007`, `SEC-180`

## Context and problem

Financial institutions need the profile `maximum` for their app and USSD for their customers. A
USSD session has no attested device; its device assurance is `AL0`. Lowering the profile would
weaken the app; ignoring the guard would make assurance levels meaningless.

## Decision drivers

- The level of a session is never raised silently.
- An unsafe setting is never a default and always gives a distinct warning.
- The upstream sees what was verified, not a promise.

## Considered options

1. **An exception per app, optionally per guard, that names the accepted factors.**
2. Treating SIM and PIN as `AL1` or `AL2`.
3. No USSD under `maximum`.

## Decision

Chosen option: **1**.

- A guard or operation that needs more than the session has refuses it, and the user sees the
  "available in the app" screen, unless an exception covers it.
- An exception names the app and environment, the channel, optionally the guards, the factors it
  accepts, a reason and an end date. The factors are `sim` (the operator's number, with the SIM-swap
  rule satisfied), `pin` (verified by the institution) and `inapp` (approved in the registered app
  at `AL2`). It may state that an unknown SIM-swap answer is accepted.
- It is requested with `ussd.exceptions.request`, approved through the approval engine with a WebAuthn
  step-up by someone else, shown with a warning of its own in Studio, and audited when it is
  requested, approved, used for the first time in a session, and revoked.
- `ussdChannel` is `allowed` under `standard` and `strict`, and `exception-only` under `maximum`.
- Without the compensating controls of ADR-0126 an exception has no effect.

## Consequences

- **Positive:** the app keeps its profile; an auditor finds each exception with its reason.
- **Negative:** institutions decide and document more.

## Options in detail

Option 2 would let a USSD session pass every guard written for devices, also those that exist
because of what only a device can prove. Option 3 excludes the institutions that need the channel
most.
