// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textrt runs a signed release on the server for a text channel
// (CHN-009, ADR-0124). It reads the same bundles as the devices, keeps the
// same state scopes, evaluates the same PXL and runs the same action graphs,
// and shows a page as a screen (package screen) instead of widgets.
//
// A session is driven by one reply at a time and holds no goroutine, lock or
// timer between two replies: everything a run needs to go on, a suspended
// action graph included, is in its snapshot, so that any instance can take
// the next reply (CHN-012). The shared vectors in schema/testdata/actions
// hold this engine and the Dart one to the same behaviour.
//
// The package reaches the outside only through a Host. It imports no
// database, signing, gateway or USSD package (L-8, CHN-028).
package textrt
