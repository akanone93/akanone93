<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0126. Identity on USSD: auth delegate, sealed PIN, session-bound tokens and strong customer authentication

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-12, D-13, D-32; plan L-9 to L-11, L-14, L-15)
- **Date:** 2026-12-22
- **Requirements:** `USSD-020`–`USSD-025`, `USSD-027`, `USSD-028`, `CHN-019`, `CHN-021`, `HST-010`, `SEC-027`, `SEC-032`
- **Revises:** [ADR-0056](0056-secure-gateway-and-sca.md) (a second kind of caller, an SCA method)

## Context and problem

On USSD the operator states the caller's number and the person types a PIN that is visible on the
screen and readable by the operator. There is no key in a phone. How is a person identified, what
does Plux see of the PIN, and what can someone do with a stolen token?

## Decision drivers

- Plux implements no login and stores no PIN (`HST-010`).
- A PIN seen on the way must be worth as little as possible.
- The customer's backend keeps one contract: the `Plux-Assertion` of the gateway (ADR-0056).
- At 1,000 sessions a second, no key can be generated in an HSM for each session.

## Considered options

1. **The institution verifies the PIN; its token is bound to the runtime's key and the session.**
2. Plux stores a hash of the PIN and verifies it.
3. A bearer token from the institution without binding.

## Decision

Chosen option: **1**.

- **Number.** It is taken only from an authenticated gateway connection, validated and written in
  E.164. Telemetry and metering carry `HMAC-SHA-256(app key, number)`.
- **Auth delegate.** Each app registers an endpoint (mutual TLS) or a Plux Function, and the
  institution's P-256 public key. The contract is versioned (`v: 1`). Unknown members of a reply are
  ignored and new optional members may be added, so that it can grow without breaking anybody.
  - `identify`: number, session, channel, language → known or not, user context, consent state. It
    carries no secret, so that the menu can open at once.
  - `verify`: the sealed PIN, the session, the thumbprint of the runtime's proof key and, for a
    transaction, its summary with the hash → outcome, end-user token, lifetime, attempts left, time
    of unlock.
- **Sealed PIN.** ECDH-ES with an ephemeral P-256 key, HKDF-SHA-256, AES-256-GCM. The key
  information is `plux/pin-envelope/v1`, the app, the environment, the session, a 128-bit nonce and
  the summary hash or an empty string, each preceded by its length. The PIN exists in clear only
  in the memory of the request that seals it. A replayed envelope fails on the nonce, which the
  institution accepts once.
- **Token binding.** The token's `cnf.jkt` is the thumbprint of the runtime's proof key and its
  `sid` is the session. Each gateway call carries a proof, signed through `signing/`, that names
  method, target, body hash, session, time and a unique ID. The gateway refuses another session,
  another runtime, an expired token and a repeated ID.
- **Caller of the gateway.** Beside a device there is a server-runtime caller. Every check of
  ADR-0056 runs unchanged. The assertion states `channel: ussd`, assurance `AL0` and the factors.
- **Lockout and SIM swap.** Attempts are counted per app and number, in Valkey with a durable audit
  entry. Before a sensitive action the adapter is asked for a recent SIM swap; without an answer,
  `ussdSimSwapUnknown` decides: allow, only within reduced limits, or refuse.
- **Strong customer authentication.** `signTransaction` shows amount and payee, asks for the PIN,
  and seals it with the hash of the canonical summary. The institution verifies both and returns an
  approval signed with its key over challenge and summary hash. The gateway checks it against the
  challenge and the mapped request fields as it does for a device, and states `sca.method: ussd-pin`.
- **Approval in the app** at `AL2` is an additional condition an operation can demand.

## Consequences

- **Positive:** a stolen token is useless without the runtime's key and the live session; the
  institution keeps its own rules for PINs; upstreams see exactly what was verified.
- **Negative:** the institution must operate a delegate; the PIN stays visible to the operator.
- **Open:** the wallet system asks for a secret input that Plux never sees in clear and a relay in
  front of the gateway (CR-0007). The contract leaves room for it: `verify` can take another kind
  of envelope. It is not decided and not built.

## Options in detail

Option 2 makes Plux a login system and a target. Option 3 lets anyone who reads one request act for
the person until the token expires.
