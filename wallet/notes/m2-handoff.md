<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Hand-off of the tasks M1 and M2

State of 2026-12-27. The lead alone merges into the shared branch.

- M1: branch `feat/m1-core`, reported READY, waits for the lead. 88 of 103 rows.
- M2: branch `feat/m2-services`, on top of M1. 164 of 204 rows: transfers 50 of 62, payments 54 of
  60, movement 60 of 82. All code of the helpers is merged here; no other branch is needed.
  Check a merge with `scripts/orders/check.sh <crate>…`.
- Orders: `areas/orders/o-*.md` with `areas/build-phase.txt`; `parked.md` holds the attacks that wait.

## What each built row still lacks

- `DONE`: `PMT-040`, `PMT-054`, `MOV-064` (risk Low, every code proven).
- Every other built row has a passing test for each of its codes but E and A, and waits for the
  review of a separate session (`VER-013`).
- E needs the simulators of testing.md §1, which do not exist: `MOV-001`, `005`, `006`, `018`, `025`,
  `040`, `052`; `TRF-001`, `012`, `020`–`023`, `027`, `034`, `047`, `050`, `060`, `061`, `065`, `068`,
  `070`, `074`, `075`; `PMT-003`–`005`, `011`, `016`, `026`, `030`, `033` (also A), `035`, `043`, `051`,
  `052`, `061`–`063`, `066`, `080`, `083`–`085`.
- `TRF-006` lacks U: the check digits of a country come from its pack, and no pack has them yet.
- A test of one function of the database that alone holds a rule counts as U.
- `MOV-034/a` and `MOV-051/a`: the refusal is proven. The signal to the watch and the security event
  are not: `movement` has no way to either.
- Schedules (`TRF-040`, `043`, `046`) pay wallets only; see the decision in movement.md §14.

## Next

1. Review by a separate session, then `DONE` row by row.
2. `parked.md` empty or agreed; `make wallet-check` of the whole workspace after the merge with the
   shared branch.

Whole backend workspace, 2026-12-27: clippy clean; 1404 tests passed, 5 failed. None of the 5 is of
movement, transfers or payments; all stand in code from before this branch:

- `movement-fake`: only `movement.Replay`, refused on purpose until its access is decided (`w0-13-iface.md`).
- `kit-events`: examples of connectors, configuration and staff without a real subject; texts of consent,
  guard and risk. The examples are repaired on the shared branch.
- `reqcheck` (3): exceptions from lints, the drafts of settlement and watch, `kit-testdb`.
- `wallet/guard/pin` does not compile its tests (`first_envelope`); repaired on the shared branch.

A trial merge with the shared branch has 12 small conflicts: 5 in the code of movement, 2 in tests, 2 in
documents, `Cargo.lock`, `acts.json` and `scripts/orders/check.sh`. Movement changed there too, so its
tests must run again after the merge.

## Decided from the documents

- Partial reversal: a new linked journal, never above the original (`wallets.md` `Reverse`, `MOV-044`);
  `LED-022` governs only the mirror of a whole journal. Charges as the fee rule says (`PRL-006`).
- A reversal never blocks a wallet: finance has no right to (operations.md §15, §17; `proofs.md` §2.4).
  A fraud analyst blocks the exact rest with `wallet.SetRestriction`. New money can be spent before.

## Questions for the maintainer; refused until answered

M1:
1. Is `account_bank_link` one of the changes that a person confirms (`proofs/src/content/declared.rs`)?
2. May other holders read a joint payment that waits?
3. Who confirms `settlement.EndPayoutAccount`?
4. May a guardian close a child's wallet?
5. How does `SetHolders` say "no other holder"?
6. How is the outside account of an heir checked?
7. Which library makes receipts as PDF or picture?

M2:
1. Which operation shows a claimant the claim that waits?
2. When is a session fresh enough for a pick-up code (`TRF-033`)?
3. Who may send from a linked bank account (`account_transfer`)?
4. Which act approves a separate `fee`?
5. Which right lets a person act for others in transfers and payments, and for whom do the callers
   `agent`, `business` and `system` act?
6. May a cashier refund (`MER-061`)?
7. How does a refusal carry a list (`TRF-007`, `TRF-031`)?
8. Which module may start `rule` movements such as `dormancy_transfer`? Suggested: only the owner of the rule.
9. Who may read `movement.GetState`?
10. Which cut-off of a network sets `execution_day`? Without it money to other banks is refused.
11. Which module owns the claim for money that is gone (`MOV-043`)?
12. Restrictions for incoming money; rows for `ListObligations` and `Close`; the signing for a real gate.

`PTY-093`, the purpose `permit` of `IDN-078` and callers of `consent.SubmitPart` stay refused.

## Weak spots

- The role of movement can call `answer`, `resolve`, `note_report`, `accept_claim`, `receive_payment` and
  `put_reversal` with invented facts: the database checks sums and states, not signatures.
- No real gate, connector or `Arrivals`; no job calls `Engine::unaccounted`; no merchants module.
- Events are carried by hand in the test world: no program joins the modules yet.
- A claim settles the sender's limit just after it completes; the crash between is parked.
