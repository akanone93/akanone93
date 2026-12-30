<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 10: sign-in through the real programs

State: NOT complete. No point of the order is finished; nobody signs in yet.

## Built and proven (`../scripts/orders/t.sh -f` of kit-program, identity-part, staff-part)

- `kit_program::signing::TokenKeys`: signs with the file `token-<name>` of the folder of keys
  (P-256, PKCS #8), nothing without it; wrong key, other cell, changed and old tokens fail.
- `identity` signs `wallet-session` with it. No test signs a person in through the program.
- kit program and request: reasons for every lint exception; the migrations of a build are data.

## Open, each needs a decision or another owner

- Point 1: the order wants `wallet-pin` behind the request layer; `ARC-093` lets the guard
  workspace share only `proofs` and `wallet/proto`. So it needs its own server, pass check and
  generated code there (hyper and tokio-rustls in its lock), or `ARC-093` changes. Point 2
  takes its form from that.
- Staff sign-in: `staff.FinishSignIn` returns the contract type `Token` (at most 500
  characters). A `wallet-staff-session` naming every serving part is 2936 characters; even one
  audience is above 500 by estimate. The contract or the generator has to change.
- Both sign-ins ask for the stop orders of the watch (`identity` `stops`, `staff` `stopped`)
  and are refused without an answer. The watch has no program and no form in which a program
  here gets its orders.
- Person sign-in also asks `party` for the person of a number and the guard to register the
  key; neither has a program.

## Traps

- `staff` ports are still all absent; `identity` has `NoPin` and, beside the signer, `NoOutside`.
- `session` tokens are about 3 kB; the pass allows 8 kB.
- reqcheck still fails outside kit program and request (other crates, `wallet/recovery`, drafts).
