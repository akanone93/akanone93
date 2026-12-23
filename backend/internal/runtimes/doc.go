// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package runtimes keeps the server runtimes of an installation: who they are,
// which apps they may serve, and the text-channel keys they are given
// (USSD-031 to USSD-033, ADR-0125).
//
// An installation administrator enrols a runtime with the request its role
// logged (package runtimeproof), and rotates or revokes it. The api role's
// internal listener asks Authenticate about every call, and then what the
// caller may do.
//
// Invariants:
//
//   - A runtime is not a device and shares no table, credential or key context
//     with one.
//   - A call is accepted only from an active runtime, over the client
//     certificate it was enrolled with or one that carries its workload
//     identity, with an unused proof of a key generation that is not retired.
//     Every refusal is PLX-6309 with one text; the log says why.
//   - What a call is decided by is at most five seconds old, so a revocation
//     holds everywhere within that time. Revocation is final.
//   - A runtime whose keys lie where an environment's runtimeKeyBackend
//     setting does not allow is not enrolled for its app, and gets nothing for
//     it when the setting changes later (USSD-032).
//   - Text-channel keys are stored sealed and leave this package only wrapped
//     for a runtime's agreement key.
//   - Keys, proofs and fingerprints appear in no log and no audit entry.
package runtimes
