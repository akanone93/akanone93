// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package sessions answers what the operators' gateways send with the
// releases of the apps (USSD-011 to USSD-019, CHN-012 to CHN-014, ADR-0123).
//
// A Handler turns the events of the adapters into contacts of the session
// engine (package textchan): it finds what a dial opens, names the person by
// a keyed hash, and turns the answer back into what an operator shows. What
// an app reaches while it runs, such as its user data or an SMS, comes from
// the Parts, which a Host puts together for one step.
//
// Any instance answers any event. A gateway names a session by an identifier
// of its own and not by the app, so the app of a session is kept in the
// shared cache beside the state of the engine.
//
// Invariants:
//   - A person sees a screen, whatever happens: a refusal is a short text in
//     their language and never an error or a code of the inside.
//   - The number is in memory for as long as the event is answered and in no
//     log, metric, key of the cache or row. The same holds for what was
//     typed, and for the sub-code, which can hold a PIN.
//   - Without the shared cache no session begins and none goes on (PLX-4501).
//
// Specification: USSD-011 to USSD-019, USSD-040, CHN-012 to CHN-014,
// CHN-021, CHN-024.
package sessions
