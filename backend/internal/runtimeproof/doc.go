// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package runtimeproof makes and checks the two signed statements of a server
// runtime (USSD-031, ADR-0125): the request it is enrolled with, and the proof
// it adds to every call to the api role.
//
// Both are compact JWS signed with ES256 by the runtime's proof key, which
// stays in the signing backend. Their type headers differ from each other and
// from a device's DPoP proof, so none is ever taken for another.
//
// Invariants:
//
//   - Reading is strict: a header or a payload is accepted only when it is
//     byte for byte what this package writes for the same values. An unknown,
//     missing, repeated or differently spelled field is refused, and so is
//     every algorithm but ES256.
//   - An enrolment request holds public data only, so an administrator may
//     copy it from the role's log. Its signature shows that whoever made it
//     holds the proof key; that the key may serve anybody is the
//     administrator's decision.
//   - A call proof is bound to one runtime, one procedure and one moment. It is
//     not checked for replay here: the caller does that with its identifier.
//   - Every failure of Verify reads the same. What failed is available for the
//     log through Refusal.Check, and never holds any part of the proof
//     (SEC-092).
package runtimeproof
