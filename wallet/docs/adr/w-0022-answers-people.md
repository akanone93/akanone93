<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0022 Answers to the open questions of sign-in, onboarding, support and security centre

**Status:** Accepted, 2026-12-25, except the part "Waits for the maintainer".

## Context

The builders of `feat/p1-access` and `feat/p2-care` left 41 questions ([P1](../../notes/ready-p1.md), [P2](../../notes/ready-p2.md)). What a question touched stayed refused. The answers below follow a document that already decides the matter, or take the stricter reading.

## Decision

**Sign-in, onboarding, staff (P1)**

| No. | Answer |
|---|---|
| 1 | No new library. The portal asks for passkeys with the attestation `none`, whose object has one fixed form; the reader compares it byte by byte, takes only an ES256 key in its fixed form and refuses everything else. A passkey only opens a session (`IDN-025`, `IDN-093`) |
| 2 | Yes. The request layer checks the pass of the browser key ([proofs](../contracts/proofs.md) §2.4) and hands the fact on |
| 3 | A counter that is 0 and was always 0 is accepted, as the standard says: keys that are kept on several devices have none. A counter that was above 0 and does not rise is refused and ends the passkey |
| 4 | Later, with the USSD package |
| 5 | Yes, for the new number of the person signed in, within the limits of `IDN-120` |
| 6 | The no in `AnswerApproval` needs `session`. `BlockAccess` takes a session, or a pass signed by an active phone key of the person without a session, because taking away has to work without sign-in (`TRS-013`, `TRS-014`) |
| 7 | Yes |
| 8 | Yes. The PIN service checks both signatures itself |
| 10 | Those who decide recoveries, with `four-eyes` |
| 11, 12 | One event for one phone with many numbers and many phones with one number, without the numbers; the network address reaches the module as a keyed hash; the usual number of sign-ins is a setting of the cell |
| 13 | No; the state table changes |
| 14, 16 | `consent.ConfirmClosed` for `onboarding` alone; `risk.GetSuspicionReport` for no module |
| 17 | Yes, only where the document is stricter than the sample |
| 18 | By the key ceremony of `STF-060`: at least four persons in two groups, signed by two custodians |
| 19 | As every signed statement of [proofs](../contracts/proofs.md) |
| 20 | `four-eyes` by two access administrators (`STF-010`) |
| 21 | The names go into `staff.md`. Relatives are declared by the person and confirmed by an access administrator |

**Support, security centre, rest of onboarding (P2)**

| No. | Answer |
|---|---|
| 1 | `approve+`, as proofs §10 and every receiving part ask: a thief with the unlocked phone must not undo the stop |
| 2, 5, 6 | The signed evidence is handed on and each part checks it itself: `risk` and the watch the two staff signatures, `movement` the trusted person through a typed function of `trust`, `risk.SetProtection` the content of `trust` |
| 3 | A guardian does not lift a stop; stricter protections yes |
| 4 | `manage` |
| 7 | `approve+` and `trust.liftWait` (`TRS-035`) |
| 11 | A second movement by rule, never a change of the first |
| 12 | `partyId` counts for the caller `system` (`trust`) only |
| 13 | A list in the country pack |
| 15 | Functions of the program, no operation |
| 17 | The guardian begins; the minor joins with a code; staff prove the guardianship with a document |
| 18 | Those of the level in the country pack |
| 19 | The bank, through `connectors` |
| 20 | Only while the application is open |

After five wrong call codes in 24 h `support.CheckCallCode` refuses this member of staff until a team lead has looked at it.

**Waits for the maintainer**, because staff would see or do more than today; refused until then: P1 9 (masked name for a recovery code), P1 15 (cases of the kinds `aml` and `insider`), P2 8 (sealed note of a fraud report), P2 9 (`provisional_credit`, `compensate`), P2 10 (evidence of a dispute), P2 14 (operations for complaints), P2 16 (data review).

## Consequences

- No caller gets more than a requirement already asks for, and no library is added.
- Undoing a stop by mistake costs the person the PIN.

## Alternatives considered

| Alternative | Why not |
|---|---|
| Library for CBOR | A general reader for one fixed form is more code that can be attacked |
| Refuse every passkey with the counter 0 | Nearly all passkeys of phones would be refused |
| Undo with `approve` | `approve` can be a finger on the phone that was taken |
