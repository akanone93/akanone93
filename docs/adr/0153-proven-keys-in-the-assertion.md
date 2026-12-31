# 0153. The assertion can name the proven keys of a device

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** SEC-037, SEC-004, SEC-027, SEC-031, SEC-110

## Context and problem

An application that registers the keys of a phone has to know that they lie in secure hardware. The server checks the
evidence of Apple and Google already (ADR-0012); the application should not repeat it. The maintainer accepted the
request CR-0013 as recommended: the request key becomes part of the binding value.

## Considered options

1. The server names the keys and what it proved in the assertion
2. The application gets the evidence and checks it itself

## Decision

Chosen option: **Option 1**.

- **Binding.** The request key is attested at the registration, or later by `EnrolRequestKey`. Its thumbprint is a
  fourth field of the binding hash, written with its separator only when the device has the key. A device without one
  keeps the value of today, so no registered device is lost. Thumbprints contain no dot, so no two sets of keys share a
  value.
- **Android** needs a Key Attestation chain of the key itself, bound to the challenge, and hardware wherever the DPoP
  key is in hardware. **iOS** vouches with App Attest over the binding, at the registration by the attestation and
  later by an assertion whose counter advances.
- **Assertion.** With `assert_keys` of the upstream it has the member

  ```
  "keys": [ { "use": "request" | "confirmation", "jkt": "<RFC 7638>", "proven": true | false } ]
  ```

  `proven` is true only for a key in secure hardware by the evidence of Apple or Google. The entries come from the
  server's record; nothing in the call changes them. A revoked device gets no assertion at all. A text session has no
  such keys, and its assertion no such member.

## Consequences

- **Positive:** an application can refuse a phone whose keys are not proven without a contract with Apple or Google.
- **Negative:** the application trusts the server's statement about the hardware. It still verifies each signature with
  the key itself.

## Options in detail

### Option 2

Each application would need the trust anchors, the revocation lists and the identifiers of the host app.
