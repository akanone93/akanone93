<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# P1: hand-over to the lead

Branch `feat/p1-access`: onboarding-1, identity-6 to -12, consent-2 and -3, risk-3 and -4, staff-3 and -4. The notes of the packages (`w2-06`, `w2-03`, `w2-02`, `w2-04`, `w1-08`) hold the details.

## Questions, each with the recommendation

Everything a question touches is refused until it is answered.

| No | Question | Recommendation |
|---|---|---|
| 1 | Library: may `ciborium` read the attestation of passkeys? Until then no passkey can be added | Yes |
| 2 | May the request layer tell `identity` that a request was signed with the key of the browser (`Outside::signed_by_browser`)? Until then no sign-in by scanned code ends | Yes |
| 3 | Is a passkey whose use counter is always 0 refused? | Yes for now |
| 4 | Is approval over USSD built (`IDN-113`)? | Later |
| 5 | May `SendCode` be called with a session, for a new number (`IDN-076`)? | Yes |
| 6 | Do `AnswerApproval` (no) and `BlockAccess` declare `session`? The code needs one | Yes |
| 7 | An answer with a token, code or content to sign is never stored; its repeat gets `WLT-0008`. Another session with a used key gets `WLT-0007`. Right (`contracts/types.md` §6)? | Yes |
| 8 | Are the staff signatures handed to the PIN service in `ConfirmPerson` and `DecideRecovery`? Until then no recovery ends | Yes |
| 9 | How does staff learn whose recovery a shown code belongs to? | An operation that shows the masked name |
| 10 | Who decides a new phone or a change that `risk` has put on hold? | Those who review recoveries |
| 11 | Which event tells `risk` of one phone with many numbers, and what carries the network address (`IDN-120`)? | One event, one field of `Call` |
| 12 | Usual number of sign-ins of a cell in an hour (1 000 is assumed)? | A setting of the cell |
| 13 | May an approved upgrade expire (`ONB-017` against the state table)? | No |
| 14 | Is `consent.ConfirmClosed` for `onboarding` alone? | Yes |
| 15 | Which staff right opens cases of the kinds `aml` and `insider`? | A right of its own |
| 16 | Which module may call `risk.GetSuspicionReport`? | None for now |
| 17 | May wrong samples of `risk` be corrected (rating factors, allowed entry answered as a block, one person prolongs)? | Yes |
| 18 | How are the first access administrators of a new cell set up? | Once, signed by two named persons |
| 19 | Which form has the signed list of keys in `staff.GetLists`? | As in proofs §10 |
| 20 | Is `InvitePerson` four-eyes or a signed change? Document and sample differ | Four-eyes |
| 21 | Names of the preparing rights that no table lists; the event for the notice of `STF-023`; how relatives are declared | Add to `staff.md` |

## Final run on this branch

`cargo fmt --check`, clippy with `-D warnings`, `wallet-registers-check` and `wallet-fakes-check` pass; tests: onboarding 32, identity 158 (1 load test ignored), consent 35, risk 81, staff 45, fakes 5, none failed.

## Weak spots

- Ports of other modules refuse until the program joins them; everything ran against stand-ins.
- `wallet-errors-check` is red since before this branch: `docs/modules/connectors.md:688` (area money). So `make wallet-check` has not passed as a whole.
- Shared suite on the real modules: `identity`, `risk` and `staff` list their open findings with reasons in `suite.txt` or the interface test.
- `movement` has to refuse payer codes for actions with `approve+` (`IDN-082`); every `agent.*` approval is refused.
- A legal hold placed while a deletion claim runs does not stop that claim (`consent`).
- A public caller can fill the table of keys for 7 days: the edge has to limit that.
- Equal duration of answers (`IDN-121`) is by construction, not measured.
- The program has to call `run_job`, `forget_requests`, `stop_arrived` and the sweeps.
