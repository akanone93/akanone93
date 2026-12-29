// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package runtimesync is the api role's side of the sync of server runtimes:
// it serves releases, update metadata, control documents and keys to the
// deployments of the ussd role an administrator enrolled (USSD-033, USSD-034,
// SEC-053, ADR-0125). It translates; internal/runtimes decides who may ask and
// seals keys, and internal/release answers as it does for devices.
//
// Invariants:
//
//   - Every call is authenticated before anything of it is read: the client
//     certificate of the connection, and an unused proof for this procedure.
//   - A call names an app, and the runtime serves it in an environment that
//     accepts where the runtime's keys are; or the call is refused.
//   - PLX-6309 is only ever about the runtime, and has one text. A runtime
//     drops all it holds on it, so what does not exist is "not found".
//   - The certificate of a call comes from the TLS connection. Only the
//     process that owns the Handler can put another in its place, for a
//     runtime that runs inside it (InProcess).
//   - Keys and secrets leave only wrapped for the runtime's agreement key.
package runtimesync
