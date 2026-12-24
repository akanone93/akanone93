// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package simulator plays an app's USSD flows without an operator, a runtime
// or a customer's API (USSD-003, STU-135, CLI-009). It runs a development
// compilation of the app on the engine, the executor and the renderer that
// serve real sessions; only the world around them is made up: data sources
// have their design-time values, every PIN is right, the person is new and
// what they store is kept in memory until the session ends.
//
// Studio and `plux ussd simulate` share it: a Phone is what a person holds
// and an App what answers it. Compare lists the screens of two versions of
// an app beside each other for the approval of a release (CHN-029).
//
// The package needs no database and no signing key, so that the CLI can use
// it.
package simulator
