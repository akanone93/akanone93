// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package release is a server runtime's side of the sync: it gets releases,
// control documents and keys from the api role as a device gets them from the
// public API, and trusts them no more than a device does (USSD-033, USSD-034,
// ADR-0125).
//
// Releases answers which release a caller of a channel gets. The order of the
// checks is that of the device (SEC-052): the root of the environment, the
// timestamp, the snapshot and the signatures of the manifest, the security
// configuration against its hash, each bundle against its hash, and only then
// is anything decrypted or read. ChannelKeys opens the keys of an app's text
// channels, and Client carries the calls.
//
// Invariants:
//   - Nothing is parsed beyond a container header before its signature and its
//     hash are verified.
//   - No version of the update metadata goes back while the process runs.
//   - The package opens no file: decrypted bundles and keys are only in
//     memory, and in no log, error or metric (USSD-033).
//   - A refusal of the runtime itself (PLX-6309) empties everything it holds.
//
// Specification: USSD-033, USSD-034, CHN-010, CHN-033, SEC-052; decisions:
// ADR-0124, ADR-0125.
package release
