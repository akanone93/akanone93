<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 7: lists over the connections, publishing programs, key life, browser key

State: all five items built. Programs `identity` (`parts/identity`) and `staff-access` (`parts/staffing`).

## Proven (`../scripts/orders/t.sh -f` per crate, `cargo test -p crash --test register`)

- kit-request, kit-contract, kit-program, identity, staff, identity-part, staffing-part.
- Real programs: an ended session of a person and of staff is refused within 5 s. The session is seeded and
  the token signed by the test, because no program offers sign-in yet: the person sees 403/503 then 401.
- IDN-051: no key signs before `identity.keyOverlap`; a break-in without a ripe reserve signs nobody in.

## Not proven, next

- The reading side of the proofs `branch` and `review` (proofs §3): the PIN service is not built.
- `registers/parts/*.crates` (ARC-001) has no list for the two new programs.
- The programs refuse every outside port (PIN, token signing, settings, attestation): nobody signs in there.
- `tests/payment/tests/story/outside.rs` does not compile (`token` has two arguments, the port three); it did
  not before this order either.
- A missing token key raises `key_refused`; the signal table (security.md) has no signal of its own.
- `make wallet-check` not run.

## Traps

- A test that needs a token ages the key: disable the user triggers, move `listed_at`, enable them, and
  `guard` as ALWAYS again.
- `modules/identity`: `module.rs` and others are still over 500 lines (from before).
