// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package messaging sends the SMS an app declares: a template of a plugin,
// written by the server, to the person's own verified number or to another
// one where the app allows it (CHN-027, ADR-0130).
//
// A Service decides whether a message may go and puts it in an outbox in the
// database. It serves devices, text sessions and Studio. A Sender takes the
// waiting messages, hands them to the operator and records what the operator
// reports. It runs in the ussd role, which holds the connections (ADR-0132).
//
// Invariants:
//   - The text and the number of a message are stored sealed, in one column,
//     and only while the message waits. The statement that records its
//     hand-over, its failure or its expiry clears them, and the database
//     refuses a finished message that has them (USSD-030).
//   - No number and no text is in an error, a log, an audit entry or a list.
//     A number is known by its keyed hash.
//   - A device names a template and its parameters and never supplies a text.
//   - A sensitive value is not sent, because operators and phones keep an SMS
//     in clear (SCH-012).
//   - A message is handed over once. When it is not certain that the operator
//     refused it, it counts as handed over and is not sent again, unless the
//     operator recognises a repeated ID.
//   - A final state stays, whatever is reported later.
//
// Specification: CHN-027, USSD-030, LIM-001; ADR-0129, ADR-0130.
package messaging
