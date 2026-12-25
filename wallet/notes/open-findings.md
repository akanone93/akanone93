<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Open findings, kept for the reviews

The independent reviews are parked until the functions of a group are built (maintainer,
2026-12-24). Nothing here is dropped: a finding leaves this list only with the commit that
closes it. No real money moves before the list is empty and the reviews are done.

| Part | Finding | Goes into |
|---|---|---|
| every part | Independent review, mutation run, load measurement, `suite::run` on the real module | end of the group |
| guard | Mandate and destination proofs stored in clear (`GRD-062`); owner notice only recorded; company rules refused; gate W1-09.6; second review | guard, next part |
| proofs | 29 changes of the code that no test notices | review of proofs |
| movement | Joint wallet refused for jobs, mandates and second persons; the booking names `movement`, not the customer | wallets and movement, next part |
| risk | One person releases any amount; a rule check became looser; fixed deadlines; screening decisions untested | risk part 3 (ordered) |
| staff | The right of the signers of settings is not checked | staff part 3 (ordered) |
| staff | No way for the certificate of the computer; limits count per person, not per network | portal part |
| configuration | A cleared emergency switch is accepted without a signature; "active in test" is unsigned; a repeated call answers `WLT-0006` | configuration part 4 |
| configuration | Ed25519 stands in for the security keys of staff | with staff |
| messages | The check for requests of secrets knows English only (`MSG-022`); a stop does not reach calls under way | messages part 3 |
| consent | Few tests (`suite::run`, repeats, deadlines, approval) | consent part 2 (ordered) |
| parties | `party.guardianshipEnding` sends a date, the document says IDs only | parties, next part |

Waiting for the maintainer: undoing a wrongly recorded death (`PTY-093`), the purpose `permit` of
`identity.GetEvidence` (`IDN-078`), who may call `consent.SubmitPart`.

Waiting for the maintainer since task M1, because no document answers it:

- `settlement.EndPayoutAccount`: the caller is a module (`merchants`, `agents`), the approval is
  `session`, which no module has. Who must confirm the end of a payout account? Refused until then.
- May a guardian close the wallet of a child (`wallet.Close`), or only staff? Refused until then.
- May another holder of a joint wallet with `signing` `all` read the payment that waits for them
  (`movement.Get`, `List`)? `MOV-052` says that the second person sees the same content, the
  operations answer the payer only. Refused until then, so the app cannot show it yet.
- `wallet.SetHolders` has no form for "no other holder", so a joint wallet that had one is never
  closed by a person. How is the outside account of an heir (`xac_`) checked before an estate is
  paid to it (`WAL-072`)? Refused until then.
- May `account_bank_link` stand in the list of changes that a person can confirm
  (`wallet/proofs`, `content/declared.rs`)? The list is empty; without it no account is linked.

Found while task M1 was checked, in files that it does not touch (for the lead):

- `reqcheck` (workspace checks) names 22 places of the base: drafts under `areas/drafts` that no
  gate compiles, the feature `testing` in `kit/testdb`, exceptions from a lint without a reason or
  for a whole file in `guard`, `pin`, `configuration`, `consent`, `messages`, `risk`, `staff`.
- `wallet-errors-check` stops at `docs/modules/connectors.md:688` (a code outside an error table);
  `wallet-registers-check` finds `registers/settings/risk.json` out of date.
