<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# watch-4: console sign-in, run, separation

State: built in `watch/watch` (`console.rs`, `assertion.rs`, `run.rs`, migration 0010).

Proven by tests: sign-in refusals, ends that no copy undoes, pages and second look by right,
restart before the order of a stop, old and unknown snapshots, no number or name in clear.

Next, none of it built:
- An implementation of `StaffList` that checks the signatures of the entries (format in `proofs`).
- The page server calls only the `console_*` functions and `open_page`.
- Parts send their snapshot number as a `config` record; until then each is `snapshot_old`
  after a release.
- The run does not call `overdue_inbound` (business day), `day`, `renew_decoys`, `forward`,
  `operator_sessions`: each needs a source outside. `wallet-watch` still refuses to start.
- `SAF-030` p99 under load is not measured.

Open for the owner of access:
- The registers let the module `watch` call `staff.PrepareChange` (writes in the cell, against
  `SAF-061`) and six reads besides its orders. Pinned in `separation.rs`, not changed.
- `CFG-049` is owned by the configuration document; its row was set to WIP.

Traps: the watch shares only `proofs`, so it has no `kit-flow` boundaries; a stop is one
transaction and reactions run again until marked. A test fixture that stores a phone number as
a wallet number would put it into the archive.
