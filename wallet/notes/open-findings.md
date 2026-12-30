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
| guard | Owner notice only recorded; company rules refused; the signed permit holds the unkeyed `to_hash`; the gate has no transport, no lifts and does not compare the number of the outlet; second review | guard, next part |
| watch, gate, PIN service, tap | No `main`: transport, key service and archive are missing, so they refuse to start | frame, next part |
| movement | Does not call `tx.seal_proof` yet: the watch gives no proof for real movements | area money |
| every module | No module calls `record` for a used pass yet: a pass counts more than once within its 60 s | each module |
| proofs | 29 changes of the code that no test notices | review of proofs |
| movement | Joint wallet refused for jobs, mandates and second persons; the booking names `movement`, not the customer | wallets and movement, next part |
| risk | One person releases any amount; a rule check became looser; fixed deadlines; screening decisions untested | risk part 3 (ordered) |
| staff | The right of the signers of settings is not checked | staff part 3 (ordered) |
| staff | No way for the certificate of the computer; limits count per person, not per network | portal part |
| ussd | The menu page `1 Change PIN` (reach.md §15) asks for a word that proofs.md §2.5 keeps off every page without a signed content: the page is refused until the maintainer rewords one of them. The program and image `ussd` (`PLT-089`) belong to the platform | maintainer, platform |
| configuration | `risk` may not call `config.PutTrial`, so releases with `risk_rules` stay refused; no operation shows pack differences; no program wires `PersonValues`; fee schedules and `minor:XXX` pack units are missing | maintainer (access), pricing-limits |
| configuration | Ed25519 stands in for the security keys of staff | with staff |
| connectors, configuration | `connectors` uses `sign`, `json` and `calendar` of the crate `configuration`: code that two parts share belongs into the kit | frame part 2 |
| cards | Day and month of a card limit are those of UTC, not of the institution's calendar; a hold that ends (`CRD-017`), the 5 s of `CRD-030` and the race of a late answer (`CRD-042`) are not proven; no adapters for its ports | cards part 2 |
| connectors | The checks of §15.2 for description, credentials, translations, statement file, declarations and personal data have no test of their refusal; `Ports` has no real adapters; the suite does not run on the real module (ordered) | connectors part 4 |
| messages | The words of each language are not yet delivered with the text packs | configuration and reach |
| consent | Few tests (`suite::run`, repeats, deadlines, approval) | consent part 2 (ordered) |
| parties | `PTY-001` not met: `account.link.nickname` and `message.message.values` are `personal` in `core` | accounts, messages, maintainer |

Waiting for the maintainer: undoing a wrongly recorded death (`PTY-093`), the purpose `permit` of
`identity.GetEvidence` (`IDN-078`), who may call `consent.SubmitPart`.

## PIN service: an old reading of the enrolment (found 2026-12-24)

- `guard/pin/src/content.rs`, `with_entry`: since `proofs` knows the member `hash` of `phone_add`, this second reading is not needed. It still accepts an enrolment with `hash` whose reference is no registration, which [proofs](../docs/contracts/proofs.md) (row `phone_add`) refuses. Remove it; a test must show the refusal. Waits for the maintainer (`wallet/AGENTS.md`: changes to PIN).

## Permissions that only widen an answer (found 2026-12-24)

- The way is built (`widens` in a declaration, `Access::widening`). Still missing are the lines in `operations.proto` (`wallet.ops.view.protected`, every operation of `wallet.ops.view`) and `reporting.proto` (`wallet.report.confidential`, `wallet.report.secret`, the five of `wallet.report.view`): the next orders of these modules.

## Guard: size (found 2026-12-24)

- The guard has 7,822 of 8,000 lines (`GRD-044`). Company rules, `GRD-061` and the learning after a restore (`GRD-053`) are missing and need more; a larger program needs a decision record.

## Content of events that the check refuses (found 2026-12-25)

`kit/events/tests/schemas.rs` (`ARC-071`) is red for six fields and stays as strict as it is until each is settled:

- `card.issued.masked_card`, `consent.privacyRequestFinished.file_ref`: named by the tables of `cards.md` and `consent.md`, but personal or a way to a file. Proposal, for the maintainer: take them out of the events and the tables; `messages` asks the owner (`card.Get`, `consent.GetPrivacyRequest`).
- `card.activationDue.last_date`, `risk.partyRatingChanged.review_date`: deadlines of the institution, not dates of a person: type `business date`.
- `guard.keyRegistered.thumbprint`, `guard.keyEnded.thumbprint`: the SHA-256 of a public key: type `hash`.

## Watch after part 3 (found 2026-12-25)

- `SAF-041`: a touched decoy stops the part that served the person and names the staff account in a finding; the account itself is not stopped, because a stop order has no scope for staff. Needs a scope in `wallet/proofs`.
- `SAF-037`: an own stop is lifted only by two staff; the way of the person needs an act of its own in proofs.md.
- `security.md` §5 does not list `foreign_release` and `forbidden_ability`, which `watch.md` §15 names.
- No run loop, adapters, console page or sign-in; `kit.set_record_limit` must be applied by the installation before a module works.

## Reporting after part 3 (found 2026-12-25)

- `RPT-041`: the audit views and exports of `operations` must hide everything about a report of suspicion; nothing there knows of it yet.
- The extract for the warehouse takes a day once: an event of that day that arrives later is lost. It needs a second look at the day, or late events go into the next extract with their own day.
- `RPT-041`, equal time of the refusal rests on the same way through the code only; measure it when the program runs.

## Migration after part 3 (found 2026-12-25)

- High: a change of mode (`MIG-080`) has no operation. The module's function `change_mode` believes the two staff IDs that the calling program names. No program calls it, and none may before an operation with `four-eyes+reason` exists for it; its access rule needs the maintainer.
- The control sums of a full export come from the owner of the data alone; the module checks records and hashes. The ledger's own sums must be compared as a second source.
- The manifest of a full export is sealed, not signed: the institution cannot prove later who made it.
- `MIG-073`: no program calls `drive` yet. Without figures switching closes after 5 min in any case.
- After a stop between the change of the provider and its record, `change_mode` calls `take_effect` again; deletion does the same with `erase`. The adapters must take a repeat without a second effect.
- The steps of waves, reports, confirmation and deletion are marked, but no test stops them yet; change of mode and full export are tested at every step.
- `ListWaves` and `GetWave` give no figures or limits; the interface has no field for them.
- `MIG-050` and `MIG-052` are not proven under load, `MIG-063` (10 s) needs ports that bound their calls.

## Recovery after part 1 (found 2026-12-25)

- `RCV-005`: staff, rule, reversal, dated and several other types of movements cannot be judged yet; they are left out and named, and the exits concerned stay closed. The movement module has no way to restore reference, state and time.
- `RCV-007`: about 500 movements a second into the real ledger here (4 shared cores), 3,564 without an engine; the target is 2,000 on RI-1.
- `RCV-009`: proofs.md has no subject `change`; until `identity` and the PIN service seal one, every change of phone, PIN, address, limit or consent would be undone at a rebuild and the person asked.
- No real engine, keys, outside adapters or operations of the watch.

## Entrance `api` after part 1 (found 2026-12-25)

- Waits for the maintainer: the exporter of RFC 9180 §5.3 is written in `parts/api/src/hpke.rs` on the primitives of `aws-lc-rs`, because `rustls` has none; W-0013 says that sealing uses the HPKE of `rustls`. Read line by line against the RFC on 2026-12-25 and held by the vector A.3.1; an independent review is still needed before release.
- The same point for the PIN service: `wallet/guard/pin/src/envelope/hpke.rs` derives the key of the receiving side itself, because the private key stays in the key service and no library takes the result of its agreement. It needs the same answer and the same review.
- `PLT-082`: `api` can refuse a missing confirmation only where the declaration names the field (`PutMandate`, `ApproveOnlineCard`); every other operation with evidence needs that line in its declaration. The acting part refuses in any case.
- The signature of a pass without a token is not checked by `api`; `identity` has to.
- Reduced caps of the second address are only marked; the guard has to apply them.
- The runtime of the platform must use the byte form of sealed call, answer and key document of platform-integration.md §14: a request to the platform is needed.
- USSD: no operation is configured yet, so all are refused.

## Crash tests after part 1 (found 2026-12-25)

- 357 calls that write or send have no step boundary yet (`wallet/backend/tools/crash/lacking.txt`); the list only gets shorter. Each module registers its own steps.
- The full run covers a payment between two wallets. Payments with money out, batches, refunds and changes of mode need their own flows (`VER-050` to `VER-053` stay WIP).
- The full run (`cargo test -p crash --test crash -- --ignored full`) belongs to no target of the Makefile yet.

## Frame of the programs after part 2 (found 2026-12-25)

- `ARC-081`: a refused file or port gives an error and does not end the program, and no alarm is raised; addresses are limited by port, the rest is for the rules of the network.
- `ARC-084`: nothing issues certificates to approved builds yet; a database on another machine is refused, because there is no TLS to it.
- `ARC-001`: the module `configuration` brings `movement`, `wallets`, `ledger` and `pricing_limits` into the program `staff`; the shared code belongs into the kit.
- `ARC-042`: a program checks its queries, not the applied migrations, because its role cannot read `kit.migrations`.
- Closed on 2026-12-25: every module has a door over its database, and every program compares the applied migrations at its start.
- Linux on x86_64 only. The limits of the file reader are constants without a row in the registry.
- Library versions younger than 14 days had entered the lock files unseen, because the check of age runs only with `make wallet-store`. All were set back on 2026-12-25; `aws-lc-rs` and `aws-lc-sys` reach the age on 2026-12-26. A helper that adds a library runs the check of age.

The questions of task M1 are answered in [W-0027](../docs/adr/w-0027-answers-money-and-products.md), except how the outside
account of an heir (`xac_`) is checked before an estate is paid to it (`WAL-072`): refused until then.
The code follows in the tasks F1 and F2 and in L2 of [finish.md](../areas/finish.md).

Found while task M1 was checked, in files that it does not touch (for the lead):

- `reqcheck` (workspace checks) names 22 places of the base: drafts under `areas/drafts` that no
  gate compiles, the feature `testing` in `kit/testdb`, exceptions from a lint without a reason or
  for a whole file in `guard`, `pin`, `configuration`, `consent`, `messages`, `risk`, `staff`.
- `wallet-errors-check` stops at `docs/modules/connectors.md:688` (a code outside an error table);
  `wallet-registers-check` finds `registers/settings/risk.json` out of date.

## Areas money and people after their first tasks (found 2026-12-25)

- `VER-050`: 129 calls that write or send in `identity` (47), `onboarding` (23), `risk` (22), `settlement` (14), `consent` (10), `staff` (8), `wallets` (4) and `movement` (1) came in without a step boundary, because the branches are older than the check. Each area marks its own modules in its next task and gives every flow of several steps the test that stops at each boundary.
- Each decision in the tables of the module documents that reads a requirement more strictly than written waits for the maintainer; none of them opens an access.
- No independent review of these two tasks has been made.
- Closed on 2026-12-25: `ops.RequestExport` with personal columns did not ask for `wallet.party.export` (parties.md §10); `identity` printed database errors, which can name values, to its error output.
- The lines for `accounts`, `cards`, `operations` and `reporting` in `modules/consent/register.tsv` are a first reading; the compliance officer confirms each.

## Frame of the programs after part 3 (found 2026-12-25)

- `IDN-054`, `STF-020`, `ARC-087`: nothing fills the copies of keys and ended sessions or the keys of tokens, so every call for a person is refused. Staff, acting for another person and USSD are refused always. The job that fills the copies checks a signed statement for each; the tables hold plain rows, which the role that serves calls cannot write.
- `ARC-088`: the fields, counts and rates of a purpose are not applied by the server.
- `ARC-036`: features and the assurance of the phone do not reach a call; such operations are refused.
- `ARC-009`: second interfaces of a module, such as the queue of `operations`, are not served.
- A read by a person is recorded without the person.
- Each failed handshake writes a record: a part of the cell without a valid certificate can fill them. Count them and write one record for each time span.

## Marketplace after part 2, lending after part 1 (found 2026-12-25)

- No program builds `marketplace` or `lending` yet; their traits have test stand-ins only, and nothing calls their jobs and event entry points.
- `MKT-125` is not built; paid places (`MKT-060`) wait for a decision who sells and sets them.
- A server call of a partner names no mini app, so a partner sees the union of what a customer granted to its live mini apps. Say so on the consent page, or let the call name the mini app.
- `configuration` does not call `lending::product::check` for `loan_products`.

## Support, security centre, onboarding, savings after joining (found 2026-12-25)

- The seven abilities of staff of W-0022 are approved and not built yet.
- The list of calls without a step boundary went from 481 to 600, because support, trust and onboarding were built before the check. The packages people-3 and people-4 bring it down.
- Data that an agent captured go to whoever proves the number that the agent typed. The person has to confirm the masked name before the data are taken over.
- While a participant is silent, the closing of a customer waits with the wallets restricted, and nobody is alerted.
- Savings: rules, deposits, posting and statement are not built. `UpdateGoal` and the exit operations ask other modules inside the transaction; a quote made before a new lock can still be submitted until `movement` asks savings.

## Lending after part 2 (found 2026-12-25)

- `movement` has no definition `loan_excess_return` (`LND-064`: what was paid too much goes back within one business day). The definition has to be added with the program that joins both.
- The daily run is not built: interest to the ledger, penalties, `overdue`. `LND-067` (another person pays) and the connected mode (`LND-069`) are open; until then the acceptance has to refuse the connected mode.
- Stops at the steps of `DecideApplication`, `SetAutoRepayment` and the return of an excess are not proven, nor `LND-018` at acceptance.

## Frame of the programs after part 5 (found 2026-12-25)

- `ARC-088`: no part has a file `purposes`, because no document names rates. Until then every call without a person to `party`, `consent`, `identity`, `onboarding` and `staff` is refused, except `party.CheckRight`.
- `identity` and `staff` make their signed lists, but no program delivers them: a program may write no file, and that stays so. They are to go over the stream `identity.WatchEnded` and its counterpart of `staff`.
- `IDN-051` is not held while no key has been listed for `identity.keyOverlap`: then the oldest listed key signs at once. To be made strict, with a key in reserve that is always listed.
- The form of the proof of the kinds `branch` and `review` for the PIN service stands in identity.md §14 only; it belongs into proofs.md.
- The register of calls (`registers/calls`) was filled from the ports of the modules. A second person has to go through it: a line too many widens what a module that is taken over can do.
- Closed on 2026-12-25: a pass counts for its own operation and the registered ones only; no part keeps keys of persons; `settlement.EndPayoutAccount` is built.

## Savings, part 2 (found 2026-12-25)

- Only stand-ins stand for `movement`, `ledger`, `parties`, the provider and the part `worker`; nothing calls the typed function for withdrawals yet. A lock that is set between that question and the booking holds from the next submission on.
- Tests are missing for: the handover at full age ends the rules of the guardian (`SAV-067`); posting waits for a pot that cannot receive.

## Support and security centre, second part (found 2026-12-25)

- A provisional credit and a compensation are refused until the program gives `support` the limit of a role (`role_limit`).
- `TRS-020` waits for the module of schedules.
- The request layer hands `trust` the signers of a lift, not their signatures; `risk` and `watch` cannot check them themselves yet (W-0022, P2 no. 2).
- No program asks `trust` before a payment yet (trusted person, first payment), nor for the notices of the start page.

## Rest of sign-in (found 2026-12-26)

- `identity.SetPin` is not built, so the first PIN of a child with a guardian stays refused (`IDN-130`).
- Bank sign-in works for a browser only and no operation links a person to the bank's own name; the app's way is open.
- Flows of `identity`, `onboarding`, `staff`, `risk` and `consent` with several steps that have no stop test: see `notes/people-3.md`.

## Signed lists and token keys (found 2026-12-26)

- The real-program test seeds the session and signs the token itself; no program offers sign-in yet.
- The lists of `registers/parts` (`ARC-001`) have none for the programs `identity` and `staff-access`.
- A missing token key raises `key_refused`; it needs a signal of its own in `security.md`.
- Lists are fetched on the certificate of the part alone, without a purpose rule (`IDN-054`). Read this again in the independent review.
- The PIN service does not read the proofs `branch` and `review` yet.

## Lending, third part (found 2026-12-26)

- The new ports and the added fields of product and terms are supplied by test stand-ins only.
- A failed posting of the day-end run tells nobody yet; it needs a signal for operations.

## Agents, second part (found 2026-12-26)

- The new ports of `agents`, `service_ended` and `movement_reversed` are not wired in a program.
- Nobody proves yet that what `agents` counts equals the ledger (`AGT-072`), nor the 2 s of `AGT-060`.
- The payer code is checked by `movement` alone; a test through both modules is missing (`AGT-075`).

## Lending, fourth part (found 2026-12-26)

- The guarantor (`LND-104`, `LND-105`) stays refused: until W-0025 is built.
- Stop tests are missing for `follow_reserved`, `follow_batch`, `lapse_notices`, the two steps of hardship, the shorter term, DecideApplication, SetAutoRepayment and the return of an excess.

## Sign-in, limits and questions of a browser (found 2026-12-26)

- No program at the edge sends `wallet-network` yet. It must set it from the connection and drop what a caller sent; until then all unknown addresses share one count, so one attacker can use up the new sign-ins of everybody else.
- `risk` is told at three numbers or phones an hour; the number is fixed in the code, a setting is missing (`IDN-120`).

## Rest of business banking, marketplace and insights (found 2026-12-26)

- `notes/ready-p3.md` does not name W-0024. Compare each of its answers with the code; no. 9 (default 0), 43 and 44 are certainly not built.
- Nothing of the three modules is joined to the real modules yet; a debt from a returned debit blocks the closing until no. 44 is built.

## Savings groups (found 2026-12-26)

- The answers in the samples of groups were made from the output of the module itself. Read them against the document in the independent review; they prove nothing alone.
- Stop tests exist for the scheduled payout only; expiry and the new request (`SAV-047`), freeze, admission, votes on rules and the change of officers have no test.
- `movement` has to check the approvals of a group request over one content and ask `risk`.
- Insurance, `ClosureParticipant`, USSD and the transactions of `SAV-066` are open. §6 has no operation to open a dispute (`SAV-054`).

## Agents, third part (found 2026-12-26)

- `AGT-052` asks for the identity of another payer from a threshold on, `AGT-082` for that of every sender. Built is the stricter: always. A third value of `payer` would let the threshold work again.
- `AGT-081`, the transfer to a person without a wallet (`AGT-082`) and the score of `AGT-111` are open; the mark of `AGT-103` needs a field.
- USSD cash services need a shift that was opened in the app; an agent without a smartphone cannot open one.

## Sign-in, stop tests (found 2026-12-26)

- The ten stops that left another effect are corrected. A held `PrepareApproval` can still leave a second approval in review, and `AnswerApproval` for a new phone and the job `EndPhone` have no stop test.
- No test yet repeats a request from another person or session with the same key, or twice at once, at these stops.
- The PIN service refuses proofs of agents, and has neither a registration nor a first PIN on USSD.

## Watch, last part (found 2026-12-26)

- `StaffList` (checks the signatures of the staff key list), the pages of the console and the run calls for money from outside, day, decoys, monitoring and USSD are missing; the program `wallet-watch` refuses to start until then.
- The parts do not send the number of their snapshot yet (`CFG-049`); the 5 s of `SAF-030` are not measured.

## Savings, last part (found 2026-12-26)

- Open: `SAV-069` (USSD, needs a port for the PIN proof), group tests (payout through `DecideGroupRequest`, `SAV-047`, freeze, votes on admission and rules, change of officers, late contributions, stops) and the check of the group samples against the document.
- An insurance product with one or a yearly premium cannot be sold; the interface lacks the frequency.

## Lending, last part (found 2026-12-26)

- The day end handles 2,000 loans within their share of the half hour of `LND-121` on a small machine; to be measured on RI-1.
- A repeated `SetAutoRepayment` after a stop can raise the version of the loan again.

## Staff actions and prices (found 2026-12-26)

- The host of `operations` must answer `Peers::staff_decision` with `risk.Decide` (`staff_action`); until then every sensitive action is refused.
- The report of `RSK-102` reads all judged acts without a bounded period, and results of disputes are not attached to rules.
- Nothing calls `CheckedFees::check_notice` yet and customers are not told of a fee increase (`PRL-052`).

## Portal kit (found 2026-12-26)

- `Reveal` asks no reason yet, though §7.3 of the extension and `ops.RevealValue` need one.
- No picture comparison with the approved reference; some shadows and corners were replaced by standard values.
- Five parts hold functions over 60 lines; new `biome-ignore` lines (roles, index keys) need a review.

## Wallets of a bank (found 2026-12-26)

- Connected mode is chosen for each wallet, but the real ports to connector, guard and movement are missing and no program builds it from `wallet.mode`.
- It refuses opening, closing, single entries, reversal and a partial release; §8 has no own codes for refusals of the provider or the guard.
- `WAL-091`: own limits and running mandates are not converted. `WAL-092`: balances, quotes and receipts of other modules carry no second currency yet.

## Rules of the workspace (found 2026-12-26)

- **To correct before release:** `cargo test -p reqcheck` has four red tests, which the lead's test runs left out: `wallet/recovery` and the drafts are compiled by no gate; `kit-testdb` uses the feature `testing` of `kit-db`; floating point in `modules/lending/tests/calculation.rs`; exceptions from lints without a reason (`kit/program`, `kit/record` and others).
- From now on every test run of the lead includes `reqcheck`.

## Price trials and rechecks (found 2026-12-26)

- Fee, limit, rate and commission documents have no format yet and no program implements the owner hook, so no price can be released.
- `config.priceChangeScheduled` is not in the table of events. The host must call `recheck` each night and `fraud_report_sent`; the ports `fraud_report_due` and `decisions_differ` do nothing until wired.
- The nightly recheck does not compute challenges, lists and protections again (`RSK-110`).

## Programs (found 2026-12-26)

- Served by real programs: messages, operations, reporting, configuration, trust, support, reach, insights, risk. Their ports to other modules are still refused, `risk` and `insights` take currency and country from their settings, and there are no events or jobs yet.
- The edge program that calls `api::set_network` does not exist yet.

## Operations portal (found 2026-12-26)

- A signature beside a call (S1) states the effect `loosens` and a life of 5 min; the module `staff` builds other statements (a key: `neutral`, whole days), so such a signature is refused until both use one table of kind, effect and life for each operation, with vectors made by the module.
- All tests run against the stand-in, which refuses by `registers/rights`; none against the modules.
- Many columns and filters are generic, and a queue case shows the fields of its item, not the full case.
- Reasons (`PRT-041`): no interface gives the codes of reasons yet.

## USSD through the platform (found 2026-12-26)

- The platform now writes `channel` and `factors` for a session of a text channel. `api` refuses such an assertion; the way of USSD into the cell (W7-04) has to check them by its own rules. The pin in `platform.lock` is older than this change.

## Prices, provider and roles (found 2026-12-26)

- No program implements `pricing_limits::Surroundings` or registers `configuration::Prices`, so a price stays unchecked. A higher exchange margin gives no notice yet; the stricter reading of `PRL-052` is to treat it as a fee increase.
- The provider for tools of staff (`STF-050`) has no endpoints over HTTP and no key; both ports refuse. `STF-051` is not started.
- The delivered roles are content; the step that offers them at the first start is missing.
- `AGT-081`, `AGT-082`: the transfer of an agent for a sender without a wallet waits for the kind `claim_transfer` of `movement` (M2).

## App of the customer (found 2026-12-26)

- `live` refuses every plugin until the platform has sealed calls, secret input and confirmation (CR-0009, CR-0010, CR-0012) and until the form of money is agreed: the platform reads an amount and a currency, the cell sends minor units.
- `pricing-limits` has no interface in `wallet/proto`, so the pages for fees and own limits say that the service is not offered.
- No page has run on a phone. Arabic texts are drafts. The labels of rows of a confirmation are not checked yet.
- `make -f mk/wallet-plugins.mk wallet-plugins-check` is not in the list of the root `Makefile`, which is outside `wallet/`.

## Business portal (found 2026-12-26)

- `identity.md` §4.7 says that a page repeats its request with the approval ID, but the request layer has no place for it and no operation withdraws a question. Until then every marked action of the business portal is refused before a question is asked.
- Many pages show lists and parts, but not yet the sections, sentences and figures of their card. All pages that need `merchant`, `transfer`, `payment` or `pricing` refuse, because their interfaces are missing (M2, M3, pricing).
- The number after a scan (sign-in by QR code) has no interface; the portal signs in with a passkey alone.
- BP-94: the stop page takes no stop code, because `PRT-561` refuses every code. The card and the requirement contradict each other.

## App pages of the services (found 2026-12-26)

- 35 rows wait for their module interface (`accounts`, `send`, `pay`, `merchant-tools`) or are small; the list is `wallet/scripts/plugins/open_rows.txt`.
- Agent pages send no position, so the cell refuses cash operations until the platform gives it. Many IDs are typed as text where a tap should hand them on; codes are shown as sent.
- The warning page (`TRS-041`) shows one general sentence and a fixed pause of 10 s; it needs the words of each warning and the setting.

## Interface of prices (found 2026-12-26)

- `pricing.TrialRules` is refused, `pricing.limitReached` and the events of rates are not written, and the first version of a price asks for no notice.
- No program registers `Prices`: products carry no movement types, channels, roles and amounts, the packs no format for taxes and limits, and there is no source for the history of a trial.

## Stop orders and sign-in of staff (found 2026-12-26)

- Staff sign in through the real programs, but the test writes the first person and key by SQL: the first signed list gives keys, not persons. No program holds the rights of staff yet, so a signed-in person reads nothing (403).
- A stop of a person now leaves reading, reporting and lifting open at the door of every program, but `identity` still refuses everything, as `IDN-124/a` says. `trust.md` §4.3 needs the own phone for the lift. Settled by W-0026 point 2; the code follows below.
- The counter of a security key is checked at the sign-in, not yet at approvals of changes. A sign-in whose token cannot be signed leaves an open session.
- No path makes the first access administrators of a new cell (`staff.md`, decisions; proofs §4: the list of the ceremony names no right). Settled by W-0026 point 3; the code follows below.
- The header `wallet-approval` reaches the call, but no part declares its content yet and `Confirming` has no connection to `identity`, so an approval of another phone does not count anywhere yet. `identity.md` names no operation that withdraws a question.
- The scopes `key`, `account` and `release` of a stop order have no caller at the door.

## Programs of the PIN service and the guard (found 2026-12-26)

- The guard serves no `RegisterMandate`, `RegisterDestination`, `RegisterCompanyRule`, `EndCompanyApprover`, `ListDestinations`, `GetPolicy`, `GetState`, `ListRefusals`; `GetPermit`, `ReportPinSet` and `ProposePolicy` differ from `guard.proto`. Bring the library and the definition into agreement (`guard.md` §14).
- `ReportPhoneChange` does not judge its evidence, `ApplyReleases` ignores two members, and the same permit after a hard stop is proven only inside the process, not through the program.
- Both programs read their keys from private files, not from a key service (`GRD-043`), and reach the database only on their own machine. The reader of JSON is own code and needs the independent review.
- `GRD-044`: the guard with its program has 8,021 lines, 21 more than allowed.

## Program of the people (found 2026-12-26)

- `wallet-people` serves parties and consent. All ports of consent answer "not known" and nobody holds data, so consent refuses more than it must until the other modules are asked; its jobs do not run.
- Without an answer of the watch, reads of personal data still pass (rule of the kit). Key openings are fixed at 60 a minute for each kind; the settings `party.contactRate` and `party.protectedRate` do not reach the program.

## Signed settings over the wire (found 2026-12-26)

- `Reader::follow` checks every release itself, but no program runs the loop yet. Notices, the state of the institution (suspended functions) and the country do not come over the wire.
- A program that starts anew accepts the newest number it is told, since it remembers none: a taken-over `configuration` could show it an older signed snapshot until the watch notices (`CFG-049`).

## Last rows of the finished modules (found 2026-12-26)

- Still open: `CRD-066` (the processor sends no rate, fee or margin), `ONB-057` (the request layer hands no operator number), `LED-064`, `LED-091`, `TRS-020`, `STF-051`, `BUS-016`, `BUS-019`.
- Savings over USSD refuses balances and votes until its ports `private_pages` and `ussd_pin` are joined with `identity`. The app does not yet offer the article for an error code.
- Nothing removes entries of the ledger after `ledger.retention`; that needs its own decision.

## Sign-in of customers through the programs (found 2026-12-26)

- `identity` asks the PIN service, the guard and the people over the wire, but no test has run it against the real PIN service and guard. `register_key`, `check_right`, the change of a number and the code by SMS still get no answer.
- A refused counter of a security key at a change is not recorded; the release of a setting and signatures beside a pass do not count it.

## Program of the engine (found 2026-12-26)

- Level and masked name come from `people`; without an answer a customer counts as `level0`. The residence does not reach the engine: every customer counts as resident of the home country (register `residence_country` for `movement`).
- The question to `risk` is asked inside the transaction for at most 2 s (`ARC-098` wants the step stored before), and its answer names no movement: only the call and its key bind it.
- Mandates and `approve_with_pin` do not ask about the owner first, so they are refused.
- How long a level has held is remembered in memory only: after a restart a risen level counts at once.
- No movement runs over the wire yet: approvals do not reach the module. Events of ledger, wallets and movement stand in the outbox without a subscriber.
- The reader of packs refuses the payer `source` and the levy by amount of the pack `xt`.

## Registration of a phone (found 2026-12-26)

- `identity` hands the guard the keys and the confirmed enrolment, but its ports for attestation, SIM, face and the code by SMS have nobody behind them, the approved releases are empty, and `messages` has no book of rules. So no phone can be registered through the programs.
- From reading: the guard would refuse a second enrolment that names a phone key it already holds, so `identity.ReplaceKey` would fail there. `guard.md` has to say which of the two is right.
- Nothing says yet who checks the hardware proof of a phone key (`IDN-026`): the connector contract has no operation for it and the platform treats its level as a hint. Settled by W-0026 point 4; until CR-0013 is delivered no phone counts as proven. A stopped release takes effect only at the next start of `wallet-identity`.
- `wallet-connector` reaches one connector program (one SIM question, the sending of an SMS) from one signed release file. Not there: more than one connector, callbacks, files, credentials, owners of calls, and a real gate; the simulator plays its own gate.
- A stop order for a connector was obeyed up to 1.1 s after its row in the watch (`CNX-038` asks 1 s from arrival), and program and gate are not told of it.
- The file `trust` is read in four programs by four readers (`staff`, `risk`, `engine`, `connector`); one shared reader in the kit is safer.

## Staff rights and approvals in every program (found 2026-12-26)

- `identity.VerifyApproval` is asked without the pass of the person, so `identity` does not see the session of an approval. The register of calls needs a line for it before any operation declares its content (`Common::marked`); none does yet.
- `identity` needs one purpose rule per acting module and operation for `VerifyApproval`.
- In every program `staff.listAge` (10 min) and `staff.loosenWait` (24 h) are fixed; the wait counts from the signed `not_before`, not from the last signature. `STF-022` and `STF-026` are checked by `staff` alone.
- The files `site`, `custodians` and `staff-keys` of the folder of keys are not made by the installation yet, and further keys of staff reach no program.

## Rules for the tests (found 2026-12-26)

- 165 error codes stand in no test, some of them are raised nowhere (`wallet/test/suites/untested-errors.json`); 137 numbers in tests look like those of real persons (`real-data.json`). Both lists can only become shorter.
- A new field in `wallet/proto` or a changed register of a part makes the test `rules` of `reqcheck` fail until it is stored with `WALLET_PICTURE=add`. `make` does not call `wallet/test/suites/run.sh` yet.

## Code after W-0026 (2026-12-27)

The documents are changed; of the code points 1, 2, 3 and 5 are. What waits: the lift by the person (3, 4) and the proven keys of a phone (6).

1. Done on 2026-12-27: guard, PIN service and watch read certificates with `rustls-webpki`; `x509-parser` is gone from both workspaces. Exactly one URI name and no other name of any kind, and a life of 1 s to 1 h, both ends taken from the errors of `webpki`. The tests stand at the door of the guard and the PIN service (`guard/door/tests/certificates.rs`); the same check in the watch (`server.rs`, `part`) has none for wrong names and lifetimes, because its workspace cannot make certificates. A new minor version of `webpki` must keep the order "period before signature"; the test of exactly one hour fails if it does not.
2. Done on 2026-12-27: the receiver keeps the reason of each order; the door of every program opens reading, reports and what `stopped.rs` lists only under a stop of a person whose orders all have the reason `own_stop`. Not done: the refusal at the door carries no `WLT-0018`, only `permission_denied` (as before); and no program calls `identity.stop_arrived`, so the sessions under a full stop end at the next request of the person, which is refused, and not when the order arrives.
3. Done on 2026-12-27: `identity` and `parts/identity` follow the reason, so that the person can sign in under an own stop (identity.md, decisions). **Not done: the lift by the person.** Only guard and watch hold keys of persons, so the other programs cannot check the evidence of such a lift, and an order that they cannot check would hold their whole cell. It needs a decision about the design before the watch may hand out such an order.
4. Guard, PIN service and watch refuse the lift of a person; it is the act `change` with the subject `trust_stop_lift` (`GRD-018`). Side of the guard.
5. Done on 2026-12-27: `staff` enters the persons and keys of the ceremony list, and module and shared check give them the two rights of access administration as the guard does. Left: the PIN service lets a ceremony key administer without end (side of the guard). `STF-061` against this rule: once two persons have held a right, a renewed list gives it to nobody, so with fewer than two administrators left the renewal restores nothing (`staff.md` `STF-061`; `proofs.md` §4 and `has` in the guard). `STF-061` decides, because it names the exact case: a renewed list has to make administrators again, so the count of holders has to begin anew with each list, in `staff`, the shared check and the guard. Until then more is refused than asked. A new cell still needs the signed setting `staff.managedComputers=optional` before anybody signs in, and its release needs rights that the ceremony does not give. A part that reads an ended assignment for the first time does not count it as held. `parts/staffing/tests/real.rs` still writes the first person and assignment by SQL.
6. `identity`: the port `attested` takes the proven keys of the platform's assertion in place of a proof of its own, and `phone_key_proof` of `identity.proto` is no longer read (a published field stays, `DLV-005`). The simulator of the platform signs such an assertion. Waits for CR-0013 only in `live`.

## Tasks M2 to M4 after joining (2026-12-29)

Joined with tests and lints, not reviewed line by line. For the review:

- `transfers` and `payments` start runs of mandates without a person beside them. The engine and its database hold payee, highest amount, rhythm and end; no intruder test proves it yet (`BRC-001`).
- The role of `movement` can call `answer`, `resolve`, `note_report`, `accept_claim`, `receive_payment` and `put_reversal` with invented facts: the database checks sums and states, not signatures.
- `movement` has no way to give the watch a signal or a security event (`MOV-034/a`, `MOV-051/a`).
- No program builds `accounts`, `transfers`, `payments`, `cards`, `lending`, `savings`, `agents`, `merchants`, `business`, `marketplace` or `settlement` yet; events between them are carried by hand in the tests (F4, L3).
- Loans kept by an outside lender are proven against a stand-in only.
- `movement-fake` refuses `movement.Replay` on purpose; its suite stays red until L3 decides the access.
- The attacks that nobody has tried stand in [parked.md](parked.md) (F10).
- `reqcheck` (`VER-021`) also reads `portal/kit/sample/dist`, a build output that git ignores: with that folder the test is red, without it green. It should read only files of the repository (F7).
- The signature of an online shop (`MER-090`) covers a text of its own form (`ShopCall::signed_text`); whether the edge makes it from HTTP Message Signatures has to be shown with F4.
- No program delivers events or runs jobs, and 80 keys of the country packs change nothing ([audit-2](audit-2.md); F4, F13).
