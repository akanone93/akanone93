<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0129. Gateway adapters: two complete interfaces, a profile per operator, an SMPP client of our own

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-6, D-15, D-27, D-31; plan L-15, L-16)
- **Date:** 2026-12-22
- **Requirements:** `USSD-002`–`USSD-011`, `USSD-040`, `CHN-014`

## Context and problem

Ethio Telecom and Safaricom Ethiopia give their gateway specification only under a contract.
Waiting for it would stop the phase. What can be built and tested without one?

## Decision drivers

- What varies between operators is known: SMPP with USSD parameters, or requests over HTTP.
- Operators retry, and money must not move twice.
- Input from outside is hostile until proven otherwise.

## Considered options

1. **Two complete interfaces and a profile per operator, tested against a simulator.**
2. An interface only, with adapters after the contracts.
3. An SMPP library.

## Decision

Chosen option: **1**.

- **Interface.** `begin`, `continue`, `end`, `abort`, `push`, `sms`, `delivery report`, `sim swap`. An
  adapter declares its capabilities. Adapters hold no state.
- **HTTP.** A profile maps fields of JSON, XML or form requests and replies, and says how a screen
  continues or ends. Authentication is mutual TLS, an HMAC signature with a time window, or both, and
  always the IP allowlist. XML is parsed without a document type definition or entities.
- **SMPP.** A client on the Go standard library for the messages and parameters USSD needs, with
  bounded lengths, a window, `enquire_link`, reconnection with back-off, and TLS. A library would be
  a dependency for a protocol of which we use a tenth. The decoder is fuzzed. A test server plays
  the operator.
- **Profiles** (`schema/ussd/profiles/`) hold everything operator-specific: Ethio Telecom and
  Safaricom Ethiopia over both interfaces, Africa's Talking with its public API, the simulator.
- **Contract suite.** One suite that each adapter and profile passes; `plux ussd adapters test` runs
  it against a real sandbox.
- **One active provider per short code**, because the operator routes a code to one endpoint. A
  standby is prepared, and switching is approved and audited.
- **Overload.** Above its limits an adapter ends new sessions with a short message and lets running
  ones continue.

## Consequences

- **Positive:** a contract means filling in a profile and running the suite.
- **Negative:** a surprise in a real gateway shows only with a contract; the guide tells what to ask.

## Options in detail

Option 2 leaves the risk for later and proves nothing now. Option 3 has no candidate on the
allowlist whose USSD support is tested.
