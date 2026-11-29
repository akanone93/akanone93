<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0114. Signed-in calls are limited per principal, not per address

- **Status:** Accepted (maintainer decision, 2026-11-29)
- **Date:** 2026-11-29
- **Requirements:** SRV-065, LIM-001, SEC-140

## Context and problem

`SRV-065` asks for rate limits per principal, per device and per IP. The server applied the per-address limit
(`api.requestsPerMinutePerAddress`, 300 a minute) to every call before authentication, signed in or not, and then
the principal's (`api.requestsPerMinute`, 600) or the device's (`api.requestsPerMinutePerDevice`, 120).

The systematic audit measured what that means for Studio (finding AUD-API-01, build log row 336): an idle canvas
makes 10–12 calls a minute and a full load of one 28–29, and every person behind one address shares that
address's 300. A team in one office, behind one NAT, therefore runs out after about thirty idle canvases or ten
canvases opened in new tabs within a minute, and then every one of them is refused (`PLX-8040`). The per-person
limit never comes into play for them. The address limit exists so that no single client can flood the API or guess
credentials; a caller whose credential has been verified already has an allowance of its own.

## Decision drivers

- An anonymous client must not be able to flood the API, and must not be able to guess sessions, tokens or proofs
  faster than its address's allowance.
- A credential that does not verify must not buy a way around the address limit.
- People who share an address must not share an allowance.
- No limit is hard-coded (`LIM-001`); the audit log keeps recording the client's address (`SEC-140`).

## Considered options

1. **Count only calls without a verified credential against the address.**
2. Keep counting every call against the address, with a higher default.
3. Keep the behaviour and document that a team behind one address raises the limit for its installation.

## Decision

Chosen option: **1**. A call counts against its client address when it runs without a verified credential (a public
call, including one whose session has ended) or when it is refused for its credential (no credential where one is
needed, a session or token that does not verify, a CSRF mismatch, a device token on a person's procedure, a DPoP
proof that fails). A call whose credential is verified counts against its principal, device or phone instead, and
not against its address.

The order matters, because a made-up cookie must not exempt a call: the address allowance is put in the call's
context at the front of the interceptor chain (`api.AddressAllowance`); the authentication interceptors mark a call
verified only once its credential has verified and its own allowance has passed, and charge the address when they
refuse it; the last interceptor before the handler (`api.SettleAddress`) charges every call that nobody verified, so
a chain without authentication still counts every call as before.

## Consequences

- **Positive:** the people behind one address each have their own allowance; anonymous calls and credential
  guessing stay bounded per address exactly as before.
- **Negative:** one address with many valid accounts can make 600 calls a minute per account, bounded by each
  organisation's own ceiling (`organisationRate`) rather than by the address.
- **Follow-up:** the limits registry's description of `api.requestsPerMinutePerAddress`, the server reference and the
  runbook say which calls count; a Helm installation still lists Studio's BFF in `server.trustedProxies` so that
  anonymous calls through it are counted per browser (AUD-API-12).

## Options in detail

### Option 1 — only unverified calls count against the address

Meets every driver; the cost is the negative consequence above, which the per-principal and per-organisation limits
already bound.

### Option 2 — a higher address default

Simple, but a large office can still reach any fixed number, and it gives anonymous floods and credential guessing
proportionally more room.

### Option 3 — document it

Leaves every team behind one address to discover the limit by being refused, and to raise a limit that also guards
anonymous calls.
