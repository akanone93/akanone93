<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0125. Server runtimes: an identity of their own, keys in the signing backend, releases as devices get them

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-19; plan L-10, L-12)
- **Date:** 2026-12-22
- **Requirements:** `USSD-031`–`USSD-034`, `SEC-053`, `CHN-010`
- **Revises:** [ADR-0055](0055-confidential-bundles.md) (runtimes as recipients), [ADR-0060](0060-signing-backends-and-audit-checkpoints.md) (key agreement in the backends)

## Context and problem

The `ussd` role receives releases, including confidential ones, and calls customer APIs. It is
not a device: it has no attestation, and one instance serves many people. Which identity does it
have, where are its keys, and how does it get releases?

## Decision drivers

- A runtime must not be mistaken for a device, or the reverse.
- Its private keys never lie in a file or a Kubernetes secret in production.
- Revocation works as fast as for devices.

## Considered options

1. **A separate identity type, enrolled by an administrator, that syncs like a device.**
2. Registering the role as a device with an exemption from attestation.
3. Reading releases from the database and object storage.

## Decision

Chosen option: **1**.

- **Identity.** A server runtime has an ID, the organisations and apps it may serve, the
  fingerprint of its mutual-TLS certificate, optionally a workload identity, and a status. An
  installation administrator enrols it with a WebAuthn step-up; enrolment, rotation and revocation
  are audited. All instances of one deployment share the identity.
- **Keys.** Two P-256 keys in the signing backend: one signs proofs, one agrees on content keys.
  - PKCS#11: the helper protocol gains `Derive` (`CKM_ECDH1_DERIVE`).
  - Vault Transit cannot do key agreement: the key is kept wrapped by a Transit key and
    unwrapped only inside `signing/`.
  - File: development only. `runtimeKeyBackend` refuses it under `strict` and `maximum`, and
    demands PKCS#11 under `maximum`.
- **Sync.** An internal service of the `api` role mirrors the device's manifest and bundle calls:
  update metadata, control document, rollouts, experiments, eligibility. A call needs the client
  certificate and a proof signed by the runtime key.
- **Content keys** are wrapped as in ADR-0055 with a `KeyInfo` that starts with
  `plux/runtime-content-key/v1` and carries the runtime ID, the app, the environment and the
  release sequence. A key wrapped for a device cannot be opened as a runtime's, or the reverse.
- Decrypted sections stay in memory. On revocation the runtime gets no more keys, and an instance
  that learns of it drops its releases and ends its sessions.

## Consequences

- **Positive:** the role needs no access to release tables (L-8); an administrator sees and
  revokes each runtime.
- **Negative:** a step more in the installation; Vault installations unwrap a private key in the
  memory of `signing/`, which is why `maximum` demands PKCS#11.

## Options in detail

Option 2 would weaken what a device identity means wherever it is checked. Option 3 would give the
part of the system that faces the operators access to every release.
