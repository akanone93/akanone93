<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0145. A person can confirm any act of an application, and the application can check it itself

- **Status:** Accepted (maintainer, 2026-12-31, "as recommended": CR-0009 D1 to D3, readiness decision D-05)
- **Date:** 2026-12-31
- **Requirements:** `SEC-027`, `SEC-028`, `SEC-032`

## Context and problem

The confirmation sheet of [ADR-0056](0056-secure-gateway-and-sca.md) shows amount, currency and payee, and only the Plux
server checks the signature. Two needs stay open. An application wants a person to confirm something that is no payment, or
a payment with more facts. And an application with the highest level of security wants to check the signature itself, so
that nobody who takes over the Plux server can state a confirmation that never happened.

## Decision drivers

- What is signed is what was read, and it can be proven later.
- One form for the app, for a PIN typed over USSD and for the secret input, so that one checker serves all.
- The platform does not know what a confirmation is about.
- Nothing changes for an application that uses the present form.

## Considered options

1. **A second form of codes and values, with the words from the plugin's translations.**
2. The application sends the finished sentences.
3. More members in the present summary.

## Decision

Chosen option: **1**, beside the present form and chosen per operation.

- **Content.** A canonical object (RFC 8785) of codes and values, all of them texts, without a sentence or a language. Its
  form is in [reference/confirmation.md](../reference/confirmation.md), with vectors in
  `schema/testdata/confirmation/vectors.json` that every implementation reads. It has one member more than CR-0009 names:
  `for`, the one for whom somebody else confirms, which the first application that uses the form already signs.
- **Words** come from the translations of the plugin: `confirm.<act>`, `confirm.<key>`, `confirm.<key>.<code>`, with
  `-` for each `_`, which a translation key cannot hold. The runtime
  formats every value itself by its type. A label cannot hold or replace a value. The compiler refuses a release in which a
  word is missing in a language, and the runtime refuses to sign without it.
- **What was shown is signed.** The key signs 96 bytes: the challenge, the SHA-256 of the content and the SHA-256 of
  `shown`, which names the digest of the plugin's release, the language and the SHA-256 of the lines.
- **`challenge`** is `platform` (default: 32 random bytes of the server, used once) or `application`: computed on the phone
  from two texts of the app's configuration and the content, so that no call to the Plux server is needed.
- **`verify`** is `platform` (default) or `application`: the operation then receives content, `shown`, challenge, signature
  and the thumbprint of the key as its evidence. `PLX-6073` does not apply to it.
- **`method`** is `biometric` (default), `secret` or `either`. A secret is sealed for the application, bound to the hash of
  the signed bytes (`FPL-03`).
- **The sheet** belongs to the runtime and lies above every plugin. The button works only after the last line was visible.
  While another app draws over it or the screen is shared it warns, or refuses where the application asks for that.
- **The public key** of the confirmation key with its hardware proof is readable by the application, which registers it with
  its own proof of the person.

## Consequences

- **Positive:** an application can prove a confirmation without trusting the Plux server; one form serves app and USSD.
- **Negative:** an application that checks itself carries the whole check: the content computed again from its own facts, the
  release and language on its own list, the signature, the end, and that `ref` is used once. The reference page lists it.
- **Neutral:** a signature of the present form can never be one of this form: that message is a challenge and a JSON object,
  this one three hashes.

## Options in detail

### 2. Finished sentences from the application

One translation less, but the text bypasses the release that was reviewed and signed, and a broken server could write a
sentence that says something else than the value beside it. Rejected.

### 3. More members in the present summary

The members are the names on the sheet, so each new act would need a new release of the runtime. Rejected.
