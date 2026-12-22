// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package routing keeps the short codes of organisations, decides what each
// of them opens, and holds an app's settings on the USSD channel (USSD-012 to
// USSD-014, CHN-024, ADR-0131).
//
// The Service is the control plane, which people use through Studio and the
// CLI. An organisation registers a code, shows that it owns it, and an
// installation administrator approves it; only then does the code serve. What
// it opens is run-time configuration, so a change takes effect without a
// release, is versioned and is audited. A code printed on a poster can so be
// pointed elsewhere at any time.
//
// The Resolver is the data plane, which the ussd role uses for every dial. It
// knows only the connection a dial arrived through, not an organisation, so it
// reads under storage.ScopeUSSD, and it writes nothing but the result of a dial
// that proves a code. It answers from a short-lived, bounded cache, so a busy
// code costs the database one read in that time.
//
// Invariants:
//   - A code is held by one organisation in its country, and a refusal to
//     register it does not say by whom.
//   - Only an active code serves routes, and a code is active only after a
//     proof and the approval of an installation administrator.
//   - The one-time number of a proof is stored as a hash and is never logged,
//     audited or cached.
//   - Every route goes through an app; only a sub-code names a plugin or page.
//
// Specification: USSD-012, USSD-013, USSD-014, CHN-024, LIM-001; ADR-0131.
package routing
