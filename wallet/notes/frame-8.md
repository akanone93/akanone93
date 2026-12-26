<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 8: modules in their programs (W0-09, ARC-001)

State: NOT complete. Only item 5 is done; stopped early to save the maintainer's token budget.

## Proven (`../scripts/orders/t.sh -f staffing-part`, `-f identity-part`)

- `registers/parts/identity.crates` and `staff-access.crates`, each held by a test of its program.
- `staff.PrepareChange` no longer lists the caller `watch` (SAF-061), held by a test.

## Open

- Item 1 (shared form of the program pattern) and item 2: none of the 17 modules runs in a program.
- Item 3: `identity` and `staff-access` still refuse the PIN service, token signing, settings and
  attestation, so nobody can sign in with the real programs.
- Item 4: no edge program exists (`parts/api` is a library); nothing sets `wallet-network` or drops a
  caller's.
- Item 6: no new group tests with real programs.

## Traps

- `cargo test -p reqcheck` has four failing workspace tests (lending floats, lint exceptions in
  `kit/program`, others); none names a file of this order.
