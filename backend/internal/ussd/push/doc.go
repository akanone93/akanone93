// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package push starts USSD sessions from the network's side: a screen appears
// on the phone of a person who has agreed to that (USSD-029, ADR-0130).
//
// A Service keeps what an app may push and decides on each push. A push that
// may go waits in an outbox in the database. A Sender takes it from there in
// the ussd role, which holds the operators' connections, and decides again,
// because a consent or a switch may have changed while it waited.
//
// Invariants:
//   - Each use is off until somebody else than the person who asked has
//     approved it. Switching a use off waits for nobody.
//   - Consent, quiet hours, the daily limit and the switches hold for every
//     push, whoever asks for it.
//   - A confirmation is taken, and a PIN asked, only shortly after the person
//     did something in the app, as this server saw it. No caller of the API
//     can claim that.
//   - Every pushed screen begins with the app's registered name.
//   - A push names a page of the release and its parameters, never a text.
//   - The number and the parameters are stored sealed and only while the push
//     waits. They are in no error, log or audit entry.
//   - A push is not repeated when it may have been shown.
//
// Specification: USSD-029, USSD-038, SEC-080, LIM-001; ADR-0130.
package push
