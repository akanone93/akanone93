// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package securegw is the USSD gateway that an institution runs itself, so that
// the ussd role never holds a secret (CR-0007, ADR-0146,
// docs/reference/ussd-gateway.md).
//
// The operators' lines end here. An ordinary page and an ordinary reply pass
// unchanged. A page with a secret is written again from its content and the text
// pack of an approved release and compared; what is typed for it is sealed to
// the application before anything else happens with it.
//
// Invariants:
//   - No digit typed for a secret leaves this process, except sealed, or stands
//     in a log, a metric, an error or the state of a session.
//   - A page that names a secret goes to a phone only when this package has
//     written it itself.
//   - Whatever cannot be checked ends the session with a neutral text.
//   - The package has no database, and nothing that it keeps outlives it.
package securegw
