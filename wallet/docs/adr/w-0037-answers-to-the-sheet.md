<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0037 Answers to the sheet of questions

**Status:** Accepted on 2027-01-01. The maintainer gave the rule: what the documents say counts; where they are silent, the usual way of the industry that is safe and fast. This record applies it to every open question of the [sheet](../../notes/questions-1.md) and to D-10 of the readiness plan.

## Context

Eighteen questions of rights and twenty-two of other kinds kept calls refused, among them every signed-in call of the app. Most are answered by a requirement whose text stood against a sentence somewhere else, or had no line in a register.

## Decision

Nothing here lets a program act on its word alone. Each right is one line for one operation; what has no line stays refused.

### Who may call

| No. | Decision | Comes from |
|---|---|---|
| A-01 | The pass of the person, unchanged and checked again by `wallets`, opens a wallet for exactly the operations of the register of calls. The owner of a goal is the person of the pass. A float and a merchant's wallet also need the contract signed by two of the staff | [Wallets](../modules/wallets.md) §15.1: "Pass of the owner", "signed by two staff"; `ARC-087` |
| A-02 | `settlement.EndPayoutAccount` names the right `shop.owner` | Settlement §14; [W-0021](w-0021-four-open-accesses.md) |
| A-03 | `settlement` keeps no shops. The owner and who acts for the whole merchant see the batches | `MER-071`; least data |
| A-04 | Text packs are signed with ES256 | Security §3.3, as K-14 |
| A-05 | `agent.ApproveContract`, which makes an agent active, leads to `risk.Screen` | `AGT-003` |
| A-06 | `lending` reads `segment` for `credit_application` | `LND-017` |
| A-07 | The signers of a release sign one `StaffContent`. Its digest is the hash over cell, release, documents and snapshot; it holds operation, effect, earliest time and end. Every part checks passkey, right, two persons, no author, and for `S4` the safety console. The same for `risk_rules` | `STF-030…034`, `CFG-040`, proofs §4; a passkey signs a challenge and no text of its own (WebAuthn) |
| A-08 | `onboarding.SubmitStep` and `onboarding.LinkCustomer` lead to `party.SetIdentityNumber` | `ONB-021`, `ONB-032` |
| A-09 | One new operation of `onboarding` tells `agents`, `merchants` and `business` three facts of an application of their kind: whose, which kind, which state; of an organisation also who acts for it and its proven owners | `AGT-001`, `MER-001`, `BUS-001`; least data |
| A-10 | `trust.ReportFraud`, `trust.ReportFor` and `trust.AddToReport` lead to `transfer.RequestRecall`, reason `fraud`, for own payments only | Trust §4.5 step 5 |
| A-11 | One new operation of `movement` tells `support`, and `trust` for a report of fraud, whose a payment is, its amount, time, type, other side and state. With a person only for a payment of this person | `SUP-060`, `SUP-093`, `SUP-071`, `SUP-072` |
| A-12 | The modules that start actions with money may ask `consent.Check` for `terms`. Without an answer nothing is begun; what is on its way goes on, and the exceptions of `CNS-031` stay possible | `CNS-031` names "the modules" |
| A-13 | `callback` calls `connector.ReceiveCallback` and nothing else | Answered in [W-0035](w-0035-answers-and-four-products.md); module map §4 |
| A-14 | The parts of the edge that serve persons fetch the signed lists of those whom they serve: `api` and `business` from `identity`, `portal` from `staff`. `callback` and `ussd` do not | `IDN-054`: "every part that serves persons", against one sentence of proofs §2.4, which is changed. The lists hold IDs and hashes only. To tell each receiver of a token what has ended is also the way of the OpenID Shared Signals framework (CAEP, `session-revoked`) |
| A-15 | A module takes a person from the service that hands on the pass, where the table of passed-on calls has the line, for the operation that the pass itself names. Never for signatures of staff | `ARC-087`: "every part on the way must check it itself". The pass is bound to the key of the phone, operation and content and counts once, as DPoP (RFC 9449) |
| A-16 | The acceptance of the terms is recorded once the personal data stand, before the first look-up in a register. A picture of the face needs the consent `biometric_check`, asked by an action of its own; who refuses goes to an outlet | `CNS-001`, `ONB-042`, `IDN-024`. A register is asked because the law demands the identity of a customer; a face is data of a special kind (GDPR Art. 9), whose consent is free only beside another way |
| A-17 | `books` asks `parties` for name and identity number, for the purpose `insurer_file` alone, after two of the staff have started the file | `WAL-095` |
| D-10 | `payments` and `transfers` ask `agent.ServeFromFloat` whether an outlet may serve a customer in cash | `AGT-081`, `AGT-082` |
| Q-01 | `migration.ChangeMode` for staff with `four-eyes+reason` and the right `wallet.migration.mode` | Migration §6, §14 |
| Q-02 | 600 calls a minute for each module and purpose, 60 for a purpose that returns personal data, until the measured peak is known; then three times the highest minute of 28 days, as for the keys. A raise needs two persons | `ARC-088`, `SCR-037` |
| Q-03 | `consent.SubmitPart` is taken from the modules that the register of processing names, each for its own part of an open request: such a module may receive `consent.partRequested`, and a foreign part, a second answer that differs and a late one are refused | Consent §6, §14 |
| Q-04 | Two of the staff decide with a reason. The hold ends by itself after `recalls.holdDays`, which is 0 without a rule of the country: then nothing is held | `TRF-083` |
| Q-05 | A customer debits only an account of which the core says that this customer may do so alone | `TRF-028`; no statement is a no |

### PIN, keys, money, data

| No. | Decision | Comes from |
|---|---|---|
| Q-06 | Guard and watch each check the signature of the person. The lift goes out with both signatures, and every program checks these two | Trust §4.3; keys of persons stand nowhere else |
| Q-07 | The stop code is the one code that the page may ask for. It can only stop | `TRS-016` |
| Q-08 | `portal` and `business` each have a key of their own for the cookie, in the key service, new every 90 days | Architecture §4; rotation as K-21 |
| Q-09 | The two own calculations of HPKE stay, held by the vectors of RFC 9180, until an independent review before release | W-0013 |
| Q-10 | Only an exact match of the name at the other bank, then two of the staff | `WAL-072`; "close match" is no match where nobody can ask the payer |
| Q-11 | `support` keeps the claim as a case without a booking (`support.CloseReceiverClaim` ends it). Nothing is taken later without approval or an order from outside | `MOV-043` |
| Q-12 | Names of suppliers that are companies stand in the report; never of a person | `CNX-115` asks for them by name |
| Q-13 | CMS (RFC 5652) with AES-256, sealed to the certificates of the named persons, opened with OpenSSL | `WAL-094`: "readable without any part of the wallet system" |
| Q-14 | No entry of the ledger is removed in this release | `LED-090`; none can be 10 years old |
| Q-15 | 10,000 lines. The record and the rules of companies belong to `W-GUARD` | `GRD-044`: "a larger change needs a decision record" |
| Q-16 | No paid place by default | W-0024 no. 9 is the later text; marketplace §9 is changed |
| Q-17 | The 29 rows of the four products count as written | W-0028, W-0035 |
| Q-18 | The pack gets `loans.penaltyDailyMax`, `loans.penaltyCapMax` and `loans.feesMax`. Without them only loans without fees and penalties | `LND` §2.1 |
| Q-19 | Reference movements come with the release line, one signed set for each country; `pricing.TrialRules` runs where the real movements are | `PRL-050`, `CFG-031` |
| Q-20 | The pack gets `accounts.closureNotice` and `levels.<n>.bankData`. Without the first the notice is 180 days, the longest of `onboarding.closureNotice`; without the second no bank customer is linked | `ONB-076`, `ONB-052`. The law elsewhere asks for two months (PSD2) or 90 days (United Kingdom, from April 2026) |
| Q-21 | `risk` and `identity` count the stops of `trust` themselves. Above 0.05% of the active customers in an hour a stop still holds payments, no longer ends sessions, and staff are alerted | Row `trust` of the breach analysis; `watch.autoStopLimit` |
| Q-22 | Protected keys: `party.protectedRate` for each 100,000 customers, whose number is a signed value of the release. Contact keys: a signed number that the operator renews. The program raises neither by itself | `PTY-018`, `SCR-037` |

## Consequences

- Every line is tested both ways: the named call passes, and the same call from another module, for another operation or for another person is refused.
- Rows of the [breach analysis](../breach-analysis.md) change with each slice that uses a decision.
- Q-05 to Q-07, Q-09, Q-15 and Q-18 are built by their owners (`W-ENGINE`, `W-GUARD`); the letter box names them.
- An institution or a lawyer can still choose a stricter value where the decision is a setting.
