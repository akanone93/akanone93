// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package registry keeps what an app says about identity on a text channel:
// which delegate of the institution verifies a PIN, the institution's public
// keys, and the exceptions that let the channel into what its level of
// assurance refuses (USSD-020, USSD-026, USSD-037, ADR-0126 to ADR-0128). The
// risk limits of USSD-025 are not here: they are part of the signed app
// document.
//
// Service is the control plane, in the api role; the worker role runs its
// Settle. Reader is what the ussd role and the gateway ask at run time.
//
// Invariants:
//   - The private key of a client certificate is stored sealed and is opened
//     by DelegateMaterial and TestDelegate only. No answer, error, log or
//     audit entry holds one, nor the number of a test call.
//   - An auth delegate in service has a key to seal a PIN to and, over HTTPS,
//     a certificate to show. Its last valid key cannot be retired.
//   - An exception has factors, a reason and an end within a year, and takes
//     effect only when somebody else has approved exactly what is stored.
//
// Specification: USSD-020, USSD-026, USSD-037, STU-147, SEC-106, LIM-001;
// ADR-0126, ADR-0127, ADR-0128.
package registry
