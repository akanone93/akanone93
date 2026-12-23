// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package connections keeps the connections to operators and providers as
// configuration: which profile each is made from, what was filled in, the
// sealed secrets, and which connection serves a short code (USSD-002,
// USSD-010, USSD-011, USSD-037, ADR-0129).
//
// It is part of the control plane. An operator is added by filling in a
// profile, so a new contract needs no code. The ussd role runs the
// connections; it reads their plain fields itself and gets the secrets from
// the api role, which opens them with Material.
//
// Invariants:
//   - A secret is stored sealed and is opened by Material only. No answer,
//     error, log or audit entry holds one; they name the field at most.
//   - A connection that receives calls names the networks they come from.
//     The last part of its address is drawn here, shown once and stored as a
//     hash.
//   - A short code has one active connection, and nothing changes it but a
//     person who has just confirmed their presence. Replacing the connection
//     of a code in service, or changing where that connection leads, is also
//     approved where a policy asks for it.
//   - An approval is bound to the version of the connection and to what would
//     be stored, so the change that is applied is the one that was approved.
//
// Specification: USSD-002, USSD-010, USSD-011, USSD-037, SEC-106, LIM-001;
// ADR-0129, ADR-0131.
package connections
