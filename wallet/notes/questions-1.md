<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Sheet of questions 1 (FWA-01, decision D-11 of the readiness plan)

Only what the documents leave open. "As recommended" is a full answer, for all or for single numbers. Until
an answer stands here the operation concerned stays refused. What the documents did answer stands in
[W-0035](../docs/adr/w-0035-answers-and-four-products.md).

## Who may do something

| No. | Question | Recommendation | Read | Task |
|---|---|---|---|---|
| Q-01 | How is a change between own and connected wallets started (`MIG-080`)? Today the function believes the two staff IDs it is told | A new operation `migration.ChangeMode` for staff with `four-eyes+reason` and a right of its own. The two signatures are checked by the module | migration §6, §14; wallets §9 | FWA-21 |
| Q-02 | How often may a program read under one purpose (`ARC-088`)? No document names a number, so nothing is limited | One setting for each cell, 600 calls a minute for each module and purpose, 60 for purposes that return personal data. Above it: refusal and alarm. Raising it needs two persons | architecture §10, types §purpose, parties §15 | FWA-10 |
| Q-03 | Who may call `consent.SubmitPart`? | The modules that the register of consent names as holders of personal data, each for its own part of an open request only. The call gives nothing back | consent §6, §14; module map §1 | FWA-10 |
| Q-04 | A network says that received money comes from fraud (`TRF-083`). Who decides, and who may hold the money? | Two of the staff with a reason, by a new operation of `transfers`; never the software alone. `transfers` may ask `risk.KeepAmount` for this one case; the hold ends by itself after `recalls.holdDays` | transfers §5.7, risk §6, wallets §15.2 | FWA-15 |
| Q-05 | Which linked bank accounts may a customer debit (`TRF-028`)? The core names no kind of holding | Only an account for which the core says that this customer may debit alone. No statement counts as no | accounts §2, connector types §2 | FWA-17 |

## PIN, stop, keys

| No. | Question | Recommendation | Read | Task |
|---|---|---|---|---|
| Q-06 | A person lifts the own stop. Only guard and watch hold keys of persons, so the other programs cannot check it (W-0026, code point 3). Who checks? | Guard and watch each check the person's signature; the order goes out only with both signatures, and every program checks these two | trust §4.3, proofs §10 | FWA-08 |
| Q-07 | The page that stops an account asks for the stop code (BP-94, trust §4.2), and `PRT-561` forbids every code | The stop code becomes the one exception: it can only stop (`TRS-016`) | biz-public BP-94, business-portal §5 | FWA-05 FWA-24 |
| Q-08 | `portal` and `business` own "a key for browser sessions", but the list of keys has no number for it | Two keys in the key service, one for each part, exchanged every 90 days. They seal the session cookie; the browser's own key (K-42) still signs each request | architecture §4, security §4 | FWA-12 |
| Q-09 | `api` and the PIN service calculate steps of the sealing (HPKE) themselves, because `rustls` has none; W-0013 names that of `rustls` | Accept both, held by the test vectors of the RFC, with an independent review before release | W-0013, platform-integration §14 | FWA-04 HRD-07 |

## Money and data

| No. | Question | Recommendation | Read | Task |
|---|---|---|---|---|
| Q-10 | An heir wants the money on an account at another bank (`WAL-072`). How is the account checked? | The bank's own answer to the name check must match the verified heir exactly; "similar", "unknown" and no answer are a no. Then two of the staff, as for every estate | wallets §15.3, connector types, W-0027 | FWA-16 |
| Q-11 | A reversal finds the money gone. Who keeps the claim (`MOV-043`)? | `support`, as a case without a booking. Nothing is taken from the receiver later without approval or an order from outside | movement §14, support, settlement §5 | FWA-14 |
| Q-12 | May names of suppliers stand in a report (`CNX-115`, `RPT-061`)? Read models hold no texts today | Yes, names of companies only, taken from the signed document of the connector. Never of a person | reporting §2, connectors §15 | FWA-15 |
| Q-13 | In which form is the pack for a failed institution encrypted (`WAL-094`)? It must be readable without our system | The standard form CMS, sealed to the certificates of the named persons and readable with OpenSSL. No new library | wallets §4.3, security §3 | FWA-18 |
| Q-14 | Are ledger entries removed after the legal time (10 years)? | Not in this release. Nothing can be older than 10 years before 2036; a removal gets its own decision then | ledger §14, `LED-090`, `SCR-172` | parked |
| Q-15 | The guard has reached its limit of 8,000 lines (`GRD-044`), and company rules are still missing | 10,000 lines, with a decision record of `W-GUARD` | guard §5, open findings | FWA-07 |
| Q-16 | Paid places in the list of mini apps: W-0024 no. 9 says none by default, marketplace §9 says one | None. The institution switches them on | W-0024, marketplace §9 | FWA-13 |
| Q-17 | 29 rows for the four approved products are written as `SPEC` (`CRD-080…086`, `PMT-090…096`, `PMT-100…106`, `PTY-120…127`). Do they say what you want? | Yes. Above all: a program that pays has its own key and never your PIN, and a helper signs in as himself | W-0028, W-0035 | FWA-02 |
| Q-18 | `lending` checks the highest penalty per day, the highest sum of penalties and the highest fees against the country pack, but the pack has no key for them | Add `loans.penaltyDailyMax`, `loans.penaltyCapMax` and `loans.feesMax` (each `max`) to the pack and research the values per country. Until then only loans without fees and penalties are offered | lending §2.1, countries §3 | FWA-07 |
| Q-19 | A new fee, limit or rate needs a trial over 30 days of movements, or over the reference data (`PRL-050`). No document says where the reference data comes from, so a young institution can never change a price | A made-up set of movements delivered with the release line, signed like the country pack, one per country. `pricing.TrialRules` runs in the engine, where the real movements are, and hands its result to `config.PutTrial` as pricing-limits §8 says | `PRL-050`, `CFG-031` | FWA-13 |
| Q-20 | The country pack lacks two rules of registration: the shortest notice when the institution closes an account, and the class of bank data that each level accepts when a bank customer is linked | Two keys: `accounts.closureNotice` and `levels.<n>.bankData`, researched per country. Until then the notice is 180 days, and no bank customer is linked | onboarding §9, `ONB-052`, `ONB-076` | FWA-07 |
| Q-21 | How many emergency stops an hour may `risk` and `identity` take from `trust`? The breach analysis names 0.05% of the customers an hour; only the watch counts, and only its own stops | Both count themselves. Above 0.05% of the active customers in an hour a stop still acts for payments, because a real wave of fraud looks the same, but sessions are no longer ended by `trust` and staff are alerted at once | breach analysis row `trust`, watch §9, trust §8 | HRD-14 |

Asked already in the plan and not repeated here: D-10 (agents and the float, `AGT-081`).

## Access rights met while joining the programs (FWA-10)

Added here while the calls are built. Each stays refused until it is answered.

| No. | Question | Recommendation | Read | Task |
|---|---|---|---|---|
| **A-01** (first of all) | 14 operations open a wallet for somebody (first wallet, goal, group, merchant, float). `wallet.Open` believes only an approval, and all 14 carry only the signed pass of a session. So over the network no wallet is opened (`WLT-1055`). What may count as evidence? | The pass handed on unchanged, checked again by `wallets`, for exactly the operations of the register of calls. For a goal the owner must be the person of the pass. For merchant and float the calling module also names its contract signed by two of the staff. A program's word alone stays a no | wallets §15.1, `WAL-003`, `ARC-087`, `registers/calls` | FWA-10 |
| A-02 | A company ends its payout account (W-0021). settlement §14 asks for `shop.owner`, but the declaration of `settlement.EndPayoutAccount` does not name that right, so nobody asks for it and every merchant is refused. May the right be added to the declaration and to merchants §10.2? | Yes. It follows W-0021, and it only lets the owner take away. Until then only agents, who act for themselves, can end an account | settlement §14, merchants §10.2, `GRD-014` | FWA-10 |
| A-03 | A person of a shop with `shop.report` opens the batches. The pass names the shop (`sto_`); `settlement` knows only the merchant. May `settlement` keep the shops of each merchant? | Not now. The owner and persons who act for the whole merchant see the batches; a person of one shop sees the report of `merchants` | merchants §10.2, `MER-071` | FWA-10 |
| A-04 | A text pack is signed by the platform (`RCH-083`, K-51), but no document names the algorithm. Which one? | ES256 (P-256, SHA-256), as for the approved list (K-14). It is built so; without a key file no pack is accepted, so nothing depends on it before you answer | reach §14, security §3.3 | FWA-10 |
| A-05 | `AGT-003` asks for a screening without an open hit before an agent is approved. `risk.Screen` lets `agents` ask, but the register of calls has no line that lets the signed pass of `agent.ApproveAgent` lead there. May the line be added? | Yes. The document asks for the call, and it only adds a check. Until then no agent can be approved | agents §5.1, `ARC-087` | FWA-10 |
| A-06 | A loan is offered by age, level and segment (`LND-017`). `lending` may read `date_of_birth` for `credit_application`, but not `segment`. May `segment` be added to its line in parties §15? | Yes. It is a code of the institution, no personal detail, and other modules read it already. Until then no person can see or ask for a loan | parties §15, `LND-017` | FWA-10 |
| **A-07** (blocks every later change of configuration) | Staff sign with passkeys: all signers sign one common content, and a passkey signs no time. `configuration` still expects a text of its own for each signer, with the time inside. What do two persons sign for a release? | The `StaffContent` of proofs §4: operation, release, effect, earliest time, end, and as digest the hash of what is signed today without signer and time (cell, release, documents, snapshot). Every program checks it as `kit-program` checks assignments: passkey, right `wallet.config.approve`, two persons, no author, for `S4` one in the safety console. The wait after the last signature is kept by `staff` and `configuration` by their own clocks; the other parts check the signed earliest time. The Ed25519 list stays for tests only. `risk_rules` (`RSK-032`) are signed in a third form today and follow the same answer | configuration §14, `CFG-040`, `STF-030…034`, proofs §4 | FWA-10 |
| A-08 | A register confirms an identity number, and `onboarding` has to record it (`ONB-021`) and find a second customer with it (`ONB-032`). `party.SetIdentityNumber` lets `onboarding` ask, but the register of calls has no line that lets the pass of `onboarding.SubmitStep` and `onboarding.LinkCustomer` lead there. May the two lines be added? | Yes. Without the number the search for duplicates finds nobody, so until then nobody passes the step `register` | `ONB-021`, `ONB-032`, `ARC-087` | FWA-10 |
| A-09 | `agents`, `merchants` and `business` need the application that an organisation has made (whose it is, its kind, whether it still counts: `AGT-001`, `MER-001`, `BUS-001`). `onboarding.GetApplication` lets only customers, agents and staff ask. May these three modules ask too? | Yes, with one new operation that returns only these three facts, not the application with its checks and papers. Until then no agent, no shop and no company can begin. | onboarding §6, `ARC-087` | FWA-10 |
| A-10 | After a report of fraud the recall of the payment is to begin by itself (trust §4.5 step 5). The register of purposes names `trust` for `transfer.RequestRecall`, but the register of calls gives the right to none of its operations. May `trust` ask for it? | Yes, for `trust.ReportFraud`, `trust.ReportFor` and `trust.AddToReport`, with the reason `fraud` and only for payments of the person who reports. It asks for money back and moves none. | trust §4.5, calls of `trust`, purposes of `transfers` | FWA-10 |
