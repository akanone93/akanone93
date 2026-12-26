// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package ussd is the ussd role of the server: the process that connects to
// the gateways of the operators and passes what they send to the session
// engine (USSD-001, ADR-0123).
//
// The role runs the configured adapters. It starts, replaces and stops them
// as the configuration changes, serves those an operator calls over HTTP on a
// listener of its own, and stands between every adapter and the engine: each
// event has a deadline, a failure or a panic ends the session with the
// adapter's neutral text, and a role that is stopping turns new sessions away
// while it finishes the running ones.
//
// Invariants:
//   - The package and the adapters depend on no signing key, no gateway, no
//     release or document store and no API handler (L-8); layering_test.go
//     checks it.
//   - No log and no metric holds a phone number, a session ID or a text.
//   - Stop returns within the drain timeout.
//
// Specification: USSD-001, USSD-010, USSD-011, USSD-019, DEP-061.
package ussd
