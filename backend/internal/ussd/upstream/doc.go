// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package upstream makes the calls of a text-channel session from a server
// runtime: to customers' APIs through the secure gateway, and to functions,
// among them the delegates of an app that are one (CHN-019, CHN-025, USSD-020).
// It is the part of a textrt.Host that leaves the process.
//
// The runtime holds no signing key of the platform and reaches no customer
// itself. It asks the gateway, over mutual TLS, with a proof signed by its own
// key that names the session and covers the message (USSD-022, ADR-0126). What
// was verified of the person it only passes on: the gateway checks it again.
//
// A call ends with its context, which carries the budget of the reply
// (CHN-020), and is never repeated here: whether a step may run again is the
// text runtime's to know (CHN-014). An error says what happened by its code and
// never holds a request, an answer, a token or the text another role sent.
package upstream
