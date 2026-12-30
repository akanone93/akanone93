<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# M5 Finish (branch `feat/m5-finish`)

| Task | State |
|---|---|
| F1 | ready; what needs the reserved engine program stands below |
| F2 | ready; what is left out stands below |
| F3 | ready; the programs of F4 join it, the real key is reserved |

## Built

- F1: what is owed (`0450`, `movement/src/owed.rs`, `owed_booking.rs`): `card_payment`,
  `dispute_credit`, `dispute_credit_back`, `chargeback`, `debt_recovery` (`MOV-103`, `MOV-104`,
  `STL-014`).
- F1: the engine as `ClosureParticipant` (`closure.rs`, `MOV-094`).
- F1: the notice of a payment that waits long (`0451`, `tell_waiting`): `movement.pending` with
  `noticeDue`, once.
- F1: a contradiction opens one exception in `settlement` (`0452`, `contradicted.rs`) and alerts
  staff; `movement::Exceptions` offers amount and time with it.
- F1: mandates and containers of a company (`0453`, `company.rs`, `containers.rs`,
  `container_run.rs`; `MOV-056`, `MOV-080`, `MOV-081`).
- F1: reading for whoever has to decide (`0454`, `asked.rs`; W-0027 no. 7).
- F1: the day of execution from the cut-off time of the network of the route
  (`configuration::calendar::execution_day`, `Route::network`; W-0027 no. 15).
- F1: money received that was decided and not booked is booked by the job (`0455`, `arriving.rs`).
  A fault of before is gone: two reports that decided differently could credit a wallet while the
  movement said `held`.
- F2: checks of documents by the public are counted for each network address (`0456`,
  `accounts/src/receipt.rs`; `ACC-044`).
- F2: a refusal can carry a list of names (`kit/errors/src/names.rs`; W-0027 no. 14). `WLT-1811`
  names all missing items, `WLT-1800` the other ways that the institution offers (`TRF-007`,
  `TRF-031`). For the program of `transfers`: `Rules::ways` comes from `config.features`, and
  `Remittances::sender_lacks` from the verified data of `parties`.
- F2: the map of rights for all modules is made from the tables of §10.2 (`rights.rs` of
  `contract-gen`, `BUS-019`). An operation that no row names is refused to every user of a company
  (`WLT-2150`) and to every person of a shop. A fault of before is gone: every cashier could read
  the sales report of the shop (`merchant.GetReport`).
- F2: who acts for a company, a shop or a child in `transfers` needs the right of the table and
  `party.CheckRight` at every call (`acting.rs`, `TRF-004`).
- F2: `wallet.SetHolders` with `no_other_holder` (W-0027 no. 9). The confirmation of every holder
  is kept until the last one makes the change (`0457`, `WAL-042`); before, a change that needed all
  holders could never be made through the interface.

- F2: a company uploads a signed debit mandate (`0458`, `mandates.rs`, `mandate_work.rs`; W-0024
  no. 43, `BUS-084`). A second person confirms its hash, or the sole owner with a wait; then the
  payer is asked where the network can, and no charge rests on it before that yes. The payer lists and ends it. The document
  stands in the vault only.
- F2: the choice of a customer lowers `payment.debitMax` and never raises it (`PMT-082`).
- F14: a payment made because of a deception is a dispute `tricked` (`0460`, `tricked.rs`): one
  case for all payments, the bounds of the pack held in the database, evidence of the failings of
  the institution, shares of the others and money that comes back; random runs pay no loss twice.
- F14: the claim of another institution whose customer paid somebody here (`received_claim.rs`):
  `support.RegisterClaim`, `support.DecideClaim`, two staff, one payment.
- F8: the menus for bills, airtime, data, merchants, the last token, sending, claiming and
  requests (`reach.md` §15), the question of a warning before the PIN (`reach/src/ussd/warning.rs`)
  and a session that ends at any moment (`menus.rs`), against the simulator of the gateway.
- F14: the mark that more care is needed (`0461`, `parties/src/care.rs`): `party.SetCare`,
  `party.EndCare`, `party.GetCare`.
- F3: `kit/document`: a paper in finished words, forms that say which value stands where, the
  seal and its check. A value that a form does not know, a missing value and a missing word are
  refusals. `parts/worker` draws the paper (`worker paper <fonts>`, `worker picture <fonts>`): one
  process for each, no files and no network after the fonts are read; PDF/A-2a and PDF/UA-1, from
  right to left where the language asks for it. The same paper gives the same bytes.
- F3: `Press` draws and seals (`PAdES` baseline B-B, ECDSA P-256) through the port `Seal`; without
  a fitting answer of the key there is no paper. `check` knows only this one form of a seal, the
  whole file and the certificates of the institution: for `messages::Documents::facts`.
- F3: forms in `forms.rs` of `accounts`, `business`, `settlement`, `merchants`, `lending`,
  `savings` and `agents`. The test doubles of these modules fill them with every content that a
  test makes, so a new value without a place fails there.
- F15: the report of cash, the statement of yearly charges (`0465`, `reporting/src/cash.rs`,
  `yearly.rs`) and the resolution pack (`0466`, `wallets/src/pack.rs`).
- F15: which data of payer and payee the law asks for (`transfers/src/party_data.rs`): abroad, to
  banks, for schedules and for payments that a network asks for. A schedule could go on although
  the law had begun to ask for more; it pauses now.
- F16: the package for the maker (`operations/src/help.rs`, `OPS-112`) as an export of the kind
  `help`, and the six [instructions](../docs/instructions.md).

## Not built, with the place that was read

- F3, for the image of `worker`: a folder with the fonts of the installation, one file for each
  weight, tried in the order of the names. In `wallet/` they cannot lie: `REUSE.toml` marks all of
  it as proprietary, and the hook refuses files above 500 KB. The repository has Latin, Greek,
  Arabic and Ethiopic; Japanese of the example `XU` needs a font. A letter without one is refused.
- F3, for the lead: `Seal` from the key service (K-27, `security.md` §5), one key for each module
  that issues papers. The time stamp that K-27 names needs a time-stamp authority: no document
  names its connector, so a seal is as long good as its certificate.
- F3, for the programs (F4): words from the text pack under `paper.<form>.<field>`
  (`Form::keys`), names in place of references (`holder`, `agent`, customer and lines of an
  invoice), the QR address.
- F3: a password on a PDF (`ACC-052`, `MAY`): refused. `krilla` cannot encrypt, and PDF/A forbids
  it. No logo of the institution: a paper carries its name and colour.

- For the program of `business` (F4): join `payer_of`, `ask_payer`, `tell_payer`, `keep_document`,
  `read_document` and the job `run_mandates`. No function of `payment_network` asks a payer
  (`connector-types.md`), so the adapter answers `NotAsked` only where that is certain. Then the
  mandate holds after the second person, as W-0024 no. 43 says; a lost answer is an error and waits.
- `change:business_add_mandate:account` and `change:business_confirm_mandate:account` are not in
  the reserved list of `wallet/proofs`: until then the guard refuses both approvals.
- For the program of `payments` (F4): `Settings::own_debit_max` from the choice of the customer.
- `MER-100` stays `SPEC`: `business` owns the way to the tax authority (`merchants.md` §15), and
  `merchants` may not call `business` (module map §1). Proposed: `merchants` gets the call to one
  operation of `business` that registers a paper and gives number and code.
- `CRD-066` stays `SPEC`: the margin needs the rate of the institution, and `cards` may not call
  `pricing-limits` (module map §1). `rate` and `fee` of the processor (`connector-types.md`) alone
  do not make the row.

- **Needs a decision:** `AGT-081`, `AGT-082` from the float (W-0027 no. 1) stay `SPEC` and refused.
  Whether the service is in the class of the outlet, whether the source is its float and whether the
  limits of the assistant hold is known to `agents` alone. `payments` and `transfers` may not call
  `agents` ([module-map](../docs/module-map.md) §1), W-0027 does not say that they may, and a check
  that the page makes itself can be left out. Proposed: both get the call to one new operation
  `agent.ServeFromFloat` (`session` of `payment.PrepareBill`, `PrepareAirtime`, `transfer.Prepare`),
  asked with the quote before it is given out. It checks right `assist`, hours, device, place,
  class, open shift, float and limits, and records the service, the sender of a claim and who gets
  the receipt and token. The stop button waits for no. 2 in any case. A cash-in by another person
  records the sender already (`AGT-052`).
- No event and no message tells the other holders that a change of a joint wallet waits for their
  confirmation: `wallets.md` §7 and `messages.md` name none. The answer names them (`waiting_for`).

- The programs ask `party.CheckRight` for the exact name, for example `company.payments.create`
  (`kit/program/src/rights.rs`). So the relation that `business` gives a user has to carry these
  names beside `view`, `operate`, `approve` and `manage`, and that of `merchants` the names
  `shop.*`. The adapters come with F4; until then every such call is refused.
- `TRF-083` stays `SPEC`: `risk.KeepAmount` may be asked by `trust` alone, `wallet.SetRestriction`
  has no source for a network (`wallets.md` §15.2), and no document names who decides about the
  money or which movement returns a part of it without the approval of the customer.
- `BUS-102`, and with it `BUS-016`: refused until the guard holds rule, key, suppliers and daily
  amount (W-0024 no. 27); `wallet/guard` is reserved.

- For companies the engine program (reserved) must give `Engine::with_confirmers`
  (`identity.VerifyApproval`), `MandateGuard::register_company` and `Directory::may_decide` for
  `COMPANY` and `COMPANY_ALONE`. Without them everything of a company is refused.
- `TRF-024` stays `SPEC`: the engine program (reserved) must give `Claims::offered` from
  `transfers::claim_offers`, `Claims::claimant` from `may_claim`, and `Directory::asks` for
  guardians and joint wallets. Without them the lists are empty. Both halves are tested. The offer
  of `transfers` had a content that the engine would have refused; the engine alone writes it now.
- Money to other banks stays refused in the programs: `Current` of the engine program (reserved)
  must hand `execution_day` on to its `Reader`, and `Configuration::sending` must name
  `Route::network`.
- `MOV-031` stays `SPEC`: crediting and its event are tested, also after a crash. Its method is
  `E`, and the message to the receiver needs `messages` with the events of `movement` (F5, F9).
- Single payments of a company (`movement.Quote` with `acting_for`): refused; only files and
  mandates are built.

- `Arrivals::stated` has no reader in the engine program, which is reserved: clearings and
  chargebacks are refused there (`proofs.md` §13.2).
- `card_withdrawal`, and clearings against a hold of a card: refused (`movement.md` §15.7).
- A statement is not bound to the card or the shop that the module names; the connector gives no
  such field (`connectors.md`).
- `MOV-026` stays `SPEC`: the engine program (reserved) must give `with_exceptions` an adapter to
  `SettlementModule::contradicted`. Both halves are tested.
- `MOV-091` stays `SPEC`: `messages` takes no events of `movement` yet, so no message goes out.
  `Configuration::pending_notice_ms` has the default of the setting until the engine program
  (reserved) reads it.

## Traps

- `movement.owed`: who may start what stands twice, in `owed.rs` `fits` and in `owed_fits` (0450).
- `Constraint` `owed_split` means "draw again", not a fault.

- F4, jobs: `registers/parts/jobs.tsv` names them with rhythm, longest delay and effect;
  `kit_program::jobs` starts exactly those, lets them rest under a stop order and alerts staff.
  `ARC-107`, `ARC-108` stay `SPEC`: the jobs of the engine, `identity` and `staff` (reserved) run
  in loops of their own and do not stand in the register, and the signal to the watch for day
  closing, cover, reconciliation and permits is missing. `onboarding` has no program.
- F4, events: `Common::delivers` and `Common::receives` (`kit_program::news`), with
  `events.receivers = risk 127.0.0.1:9001` in the file of the sender. Every program of `service`,
  `people` and `staff` delivers; `risk` takes. **For the lead:** the engine and `identity` need one
  line for each module, `common.delivers::<movement::MovementEvent>(&database, &alerts)?`, and the
  receiver `risk` in `published!` of `movement`, `pricing-limits` and `identity`; the engine
  needs `common.receives` for the two events of `risk`. `ARC-106` stays `SPEC` until then.
- F4, `messages` gets no events yet: no document gives the rules and texts of an institution to
  its program (`Book`), so it would take an event over and send nothing.
- F4, `risk` reads `party.merged`, `trust.fraudReported` and `trust.fraudReportDecided` since
  `0467`. Not yet: `party.erased` (signals are history, which the database never deletes; no
  document says what stays), `onboarding.started` (it names no device, which the signal counts by),
  `support.disputeDecided`, `agent.*`, `merchant.*`, `ops.*` (no signal of `risk.md` is made of them).
- F4, `ARC-105` stays `SPEC`: ports without another side stand in `absent!` of each file of
  `parts/service/src`. The largest: purposes for changing calls to connectors are not
  registered; phone numbers are not readable for `transfers` and `payments`; `movement.Get`
  answers customers only; no operation reads a mandate; `settlement`, `ledger` and `pricing-limits`
  serve nothing over the network; the engine refuses the kind `fee` and types that a module
  makes; `risk` has no kind of decision for loans; the queue of staff (`operations`) is not open to
  `marketplace`; the text shown is missing for `consent.Give`; rights of a standing relation cannot
  be changed (`party`), which `business` needs; `transfers` cannot ask `business` who acts for a
  company (module map), so it refuses (`BUS-002`); `merchants` cannot review, tell or dispute.
- F4, not built: the edge programs. `callback`: `connector.ReceiveCallback` is not open to it
  (`connectors.md` §15, an access right), and no document says how it gets the key of a
  connector program for which it seals. `business`: needs the sign-in of the business portal
  (reserved). `portal`: open; it needs a decision only about its own key for browser sessions.
- The modules answer over the network one operation each in `parts/service/tests`; their whole
  suites do not run over the network yet.
- F13, access right, settled by the documents at the request of the maintainer:
  `operations` may ask `config.WatchSnapshots` as itself, and nothing else beside `risk.Decide`
  (`configuration.md` §6, `CFG-011`). It follows the releases; actions of class `S0` go on while
  `configuration` is silent (`OPS-036`). For the lead: under the service level `read_only` or
  `closed` of the watch the request layer still refuses them, which `OPS-036` forbids.
- F13, fault corrected: `Place::offset_seconds` never gave an answer, because it read a time without
  milliseconds. `agents` refused for it, and `risk`, `insights` and `support` counted by the time of
  the world. It answers now, and a zone that cannot be read stops the start instead.
- F13, fault corrected: a bare `0` is a span (`market.benefitHold`, `business.supplierWait`).
- F13: `idle.txt` counts a key as read when any crate names it, also one that only checks its
  bounds. Read by no program although not in the list: the settings of `connectors` (the program
  `connector` takes the delivered ones; it refuses every real connector today and follows no
  release), of `staff` and the keys `identity.external`, `keyOverlap`, `confirmers` (reserved),
  `insights`, `ledger` and `pricing-limits` (no program serves them), `consent.retention`,
  `wallet.mode` and `wallet.numberFormat`. For the lead: the rule should count programs only.
- F13, last round: the programs `business` (15) and `marketplace` (23) read their settings; both
  took the delivered values before. Opening hours of shops follow the zone of the institution.
- F13: `registers/readers/idle.txt` names the 314 keys and settings that no program reads,
  `unproven.txt` the 308 with a reader that no test names; `reqcheck` holds both lists exact and
  lets them only shrink. `CFG-113` stays `SPEC` until both are empty, `CFG-114` until a test
  refuses `live` for one of them. Of the unread ones, those of sign-in, sessions and devices
  (`identity`), of `guard`, `ledger`, `movement`, `pricing-limits` and `wallets` belong to
  programs that are reserved.
- F13, second round: `trust`, `cards`, `merchants`, `agents`, `payments` and `support` read 35 more
  keys, `messages`, `operations` and `risk` about 25 (`operations` its delivered values only).
  `risk` now knows the thresholds that a signed set of rules names; `risk.packs.*` of an institution
  and the shares of country keys are not read yet, so a set that needs them is refused.
  The case of a fraud report now reaches `risk`; its other steps (dispute, recall, notice,
  evidence, sessions, blocks, keeping) stay "not yet done" until those parts answer.
- Tests, for the lead: `free_port` in `parts/identity`, `parts/staff`, `parts/staffing` and
  `parts/engine` looks for a port and lets it go before the program starts; under load another
  connection can take it ("the address cannot be used"). `parts/service/tests/harness` shows the cure.
- F11, changed code (`cargo mutants --in-place -p <crate>` on `345b34305`): `kit-money` 100 of 102
  found (the two others, `instant.rs:65` and `split.rs:43`, change nothing); the pure files of
  `pricing-limits` 585 of 639, 91.5%; `ledger` shard 0/8 17 of 18 (the other is a list of the
  test helper). `VER-140` stays `SPEC`: not every shard of `ledger` and `movement` was run, and
  `guard`, `proofs`, `pin` and `gate` are reserved.
- F13, not built: `CFG-115` for the kinds of §15 beyond the ten in `schema.rs`, and `CFG-116`.
- F14: `settlement` has no operation for a claim against another institution (`settlement.md` §6),
  and nothing that pays one. The ports `claim_share`, `set_against`, `arrived_movement` and
  `pay_claim` of `support` stay unanswered in `parts/service`: the refund of the customer does not
  wait, shares are tried again, and `RegisterClaim` finds no payment. `SUP-096` to `SUP-098` stay
  `SPEC` until `settlement` answers.
- F14: `movement` does not say yet that a payment left the institution or which evidence words
  hold for it. Unknown counts against the institution, so `gross_negligence` is refused always.
  Nobody calls `Support::money_returned` yet: the recall in `transfers` has to.
- F14: `SUP-093`: `trust` must open the dispute `tricked` with `related_movement_ids`; `SUP-095`:
  the report of a passed time by the watch is reserved. `SUP-099`: `support` asks
  `party.GetCare` itself; the other words (name check, warnings, open alerts) still wait for
  `movement` and `risk`.
- F14: `PTY-110`: clearer warnings, the offer of a longer wait and the human contact are not built
  in `trust` and `support`; until then the mark is stored and told, and changes nothing.
- F5, rows that stay `SPEC`: `SCR-123` needs the official technique list, which is not in the
  repository; `SCR-130` is work of `watch`; `SCR-162` needs every part; `QLT-053`: a movement type
  is still code; `ARC-080`: four programs of the edge are missing; `ARC-096`: no target `wasm32` in
  the toolchain; `ARC-061`: the texts of the languages besides English are missing; `ARC-016`,
  `ARC-062`, `ARC-073`, `ARC-075`, `ARC-102`, `MKT-125`, `STF-051`, `SCR-061`, `SCR-116`,
  `PLT-022`, `RCV-011`: no test proves the whole row.
- F6, rows that stay `SPEC`: `ACC-024`, `ACC-063` to `ACC-065`, `ONB-015`, `PLT-023`, `PMT-023`,
  `PMT-067` to `PMT-069`, `TRF-005`, `TRF-009`, `TRF-032`, `TRF-077`, `TRS-004`, `TRS-021`,
  `TRS-077`, `TRS-078`, `ARC-104`, `RCH-006`, `RCH-010`, `RCH-034`, `RCH-035`, `RCH-037`,
  `RCH-041`, `RCH-043`, `RCH-044`. The pages exist; what is missing is a run on a device with the
  runtime of the platform, which does not run the wallet plugins in this repository yet.
- F6: the page of disputes for merchants shows "Add a file" as coming; the platform needs a way to
  upload a file from a page. `mk/wallet-plugins.mk` is not included by the root `Makefile`, which
  lies outside `wallet/`.
- F8: `ONB-057` stays refused: the request layer hands no number of the operator to a call over
  USSD (`onboarding/src/start.rs`). The menus stand in the document and run in the simulator; the
  platform does not render the wallet plugins as menus yet.
- F7, for the lead (sign-in): `STF-007` and `PRT-072`. A screen for a room needs `staff.StartDisplay`
  to open a session, and the training mode needs `ops.GetSystemState` with the area `training`, which
  answers `WLT-2517`. The wall itself is built (`PRT-073`) and opens with the rights of its person.
- F7, rows that stay `SPEC`: `PRT-071` and `PRT-582` (every page has its test for full and empty
  answers, refusals, lost answers and pictures, but not for each rule of its card), `PRT-023`,
  `PRT-041` and `PRT-042` (rules are built, no test in the browser), `PRT-500`, `PRT-533`,
  `PRT-541`, `PRT-542`, `PRT-551`, `PRT-552`, `PRT-570`, `PRT-571`, `PRT-580` and `PRT-583` (see
  §2 of `business-portal.md`: no test proves the whole row), `OPS-093` (the help of each page is
  built, in English only: the release has no texts of the portal in other languages), `OPS-110`
  (palette, keyboard and saved filters are built and played against the stand-in; the
  journey against running programs is missing), `QLT-045` (no operation answers the
  error budget), `VER-102` (the pictures are compared for 360, 768 and 1280 px in both directions;
  no job of the CI runs `bun run pictures`).
- F7: the forms take text, numbers, choices and yes or no. An action that needs an amount, a list or
  a file says so and sends nothing (`kit/src/engine/inputs.ts`), so `business.AddMandate` is not
  sent from BP-33. Pictures and files of an application are shown as their data, not drawn
  (`onboarding.OpenImage`): `DocumentView` needs the parts put together.
- F7: the pages of a partner ask for the number of the partner, because no operation names the
  partner of whoever asks; `merchant.GetOwnMerchant` is the pattern.
- F7: `refunds_side_by_side_never_pass_the_amount` once saw `WLT-0010`. Most likely, not proven: a
  request that waits longer than 1 s for a lock is told to ask again (`DbError::Locked`). The test now asks again with the
  same key, as the answer says; the sum is checked as before.
- F7: `portal/e2e/pictures.json` holds the first pictures as the program drew them. No person has
  looked at them yet; `VER-102` asks for that before they count as approved.
- F9, built: `parts/service/tests/leaks` starts each of the 17 modules of the program and sends
  every sample request of its interface twice with marker values in it (names in six scripts,
  numbers, a token, a card number), over TLS. No marker stands afterwards in an error, in the
  output of the program, in its files or in its tables. `VER-023` stays `SPEC`: metrics, events on
  their way, the watch and the platform have no run in which to search.
- F9, not built: the code E of the rows of `m2`, `m3` and `m4`. A payment over the running
  programs needs what `ARC-105` lists as missing (F4 above), most of it access rights.
  `VER-022`: faces and documents of the generator are missing. `VER-003`: no run in another order,
  because the pinned test program has no such option. `VER-113`: the suites of the connector and of
  the gateway run against their simulators; the simulators of the core, the card system and the
  USSD gateway have no suite of their own.
- `CNX-075` belongs to the gate, which alone opens connections to external systems and is not
  built. `ACC-015`: the module translates and tells staff; the table comes with the release of a
  connector, whose program refuses `translations` until they have an owner (`parts/connector`).
- F15, built: `RSK-113`, `ONB-081`, `WAL-096`, `RPT-060`. For the engine (leading session): the
  wallets module needs `safeguard_banks` (ledger account and bank of each safeguarded account) and
  `bank_share_max` (`safeguarding.bankShareMax`) in its settings and the alarm `bank_share`;
  without them the share cannot be told and the alarm says so. The extract of the warehouse has the
  new last column `entry`.
- `CNX-115` stays `SPEC`: the document of a connector names its supplier and without it nothing goes
  active in `live`, but the report `suppliers` is missing. The read models of `reporting` hold codes
  and amounts, no texts (`RPT-055`); a data set with names of suppliers is a decision on its form.
- F15, built: `RSK-112` (the module `connectors` takes no answer of a model without a check in
  time) and `CNX-113`. For the engine: `model_review_months` of the settings of `connectors` is
  `aml.modelReviewMonths` of the pack; until it is set no model answers.
- F16, built: `QLT-064`. The day in `portal/operations/src/release.ts` is a placeholder of 24
  months; the maker of the product has to name the real one with the first release.
- `TRF-084` waits: a suspected entry has to reach the rules of `risk`, which needs a new field in
  the requests of `movement` and `risk`. `RSK-111`: `risk` holds hashed numbers only, so the module
  that knows the account has to enter it. `CNX-114`: no program of a payment network exists yet
  that could send an address (`tools/wallet-sim` and the sample only).
- F10, built: a step boundary stands before every write and every call of all modules and parts of
  this session; `tools/crash/lacking.txt` fell to 64. What is left belongs to the leading session
  (`guard`, `watch`, `proofs`) or to the kits, where `kit-flow` needs `kit-db` and `kit-jobs`, so
  these cannot name a boundary without a circle.
- F10, built: 61 more error codes are caused by a test; 20 are left. Raised by no operation:
  configuration 1566, 1569, 1570; consent 1503, 1509; migration 2603, 2604; movement 1120; risk
  1703, 1706; settlement 1262. The nine of the watch are for the leading session, so `VER-005`
  stays `SPEC`.
- F10, faults corrected: (1) two mandates of one payee for the same debit of a network at the same
  moment: only one paid, but the other stayed open for ever; it is refused now. (2) No institution
  could set `config.minAppVersion`: its bounds were read as words and the reader looked in a place
  that the form refuses. `configuration.require_app` is asked by no program yet (engine).
- F10, for the engine: an arrival that the ledger can never book (an amount above its bound, a
  currency without an account) stays `checking` and the job reports it at each run. No money moves.
- F10, left: `notes/parked.md`. `VER-070` and `VER-071` need the running cell with its watch, a
  spare database and a second machine.
- F10, built: `kit_contract::suite::stops` stops every changing sample of an interface at every
  boundary, starts it again with a second stop, repeats it and compares answer and effects with an
  undisturbed run. It runs in `cards`, `operations`, `payments`, `risk`, `settlement`, `transfers`
  and `wallets`. Operations that a caller's transaction holds have no boundary inside. Left:
  `ledger`, `consent`, `reach` and `reporting` change only in the transaction of the caller, so the
  suite finds no stop in them; the loss of the database in place of the stop runs for payments only.
- F11, built: `tools/fuzz` plays changed inputs against 20 readers of outside data and keeps every
  input that failed (`fuzz <seconds> <seed> [target...]`). Written and read again must be the same.
  `VER-092` stays `SPEC`: §10.3 names `cargo-fuzz`, whose targets need the library `libfuzzer-sys`,
  which `W-0013` does not list (decision of the maintainer); the evidence of confirmations and
  sealed PIN belong to `guard`; no reader for `pain.002`, `pacs`, `camt.053`, ISO 8583 and MT940
  exists yet (programs of connectors).
- F11: `VER-131`, `VER-132`: the register, its 7 days and the refusal for money, identity and access
  are tested; that a flaky test is found and the merge is stopped needs CI. `VER-133`: `make` does
  not call `test/suites/run.sh` (outside `wallet/`).
- F12, built: `walletctl cell create <file>` (databases, roles, migrations, keys, staff key list,
  first documents, all from a signed release; a stopped set-up continues, a finished cell is
  refused) and `walletctl ledger prove <file>` (`LED-064`: any copy, with a signed result; the key
  is a file of the person who proves, until the key service has a client). One command from an
  empty machine to a payment: `wallet/scripts/cell/up.sh` builds everything, creates the cell,
  starts `staff-configuration`, `people`, `risk-program` and `wallet-engine` over mutual TLS and
  pays; `up.sh once` ends after it. `CFG-090` is `WIP`.
- F12, fault corrected: `staff-configuration` took any country pack without looking at its signature
  and refused every release with prices or limits, so no cell could have used it. It checks the
  signature of pack and base now (`pack.base` is a new setting of its file).
- F12, not built: `ARC-044` stays `SPEC`: guard, watch, portals, simulators of the outside and
  seeded data are not in that cell, and `make wallet-dev` needs a file in `mk/` (outside
  `wallet/`). The confirmation of the simulated payment is made by the tool, since app and guard
  are missing; the payment runs in the process of the tool, through the engine as its program
  composes it, because `wallet-engine` takes customers only through the gateway.
- F12, for the leading session: no procedure puts the first release of the rules of `risk` in force;
  the simulated cell writes it by SQL. Without it `risk` refuses every payment. `CFG-116` (a signed
  set of first documents for each test country) is not built.
- F12, replay: `modules/movement/tests/server/replay.rs` plays one recorded day twice into two empty
  databases; journals, accounts, states and events are equal except the columns that the database
  fills from its own clock (`posted_at`, `cause_id`, event `id`, ...; listed in the test).
  `ARC-092` stays `SPEC`: for every byte the engine would have to give these times itself, which
  changes the tables of `ledger`, `movement` and `wallets`; the day has 60 steps, not 200,000.
- F12: `VER-054`, `VER-055` stay `SPEC`. The simulated cell of [testing](../docs/testing.md) §6.2 runs
  all programs in one process with a simulated network, disk and clock; the programs open real
  sockets and PostgreSQL has no simulated form. That is a step of its own.

- F15, `TRF-085` stays `SPEC`: the data are complete before the confirmation, but do not travel.
  `movement.Quote` carries no data of parties, and nothing hands them to the connector
  (`connector-types.md`, `PartyDetails`). It needs a reference to them in the quote (engine, F1/L3).
- F15, `TRF-086` stays `SPEC`: `movement` receives money without data of the payer beside a name
  (`connectors.md`); `transfers.partyDataMissing` has no reader.
- F15, `TRF-084` stays `SPEC`: the register is asked (`CNX-113`), but `movement` and `risk` have no
  field for its answer.
- F15, `RPT-061` stays `SPEC`: the definition `suppliers` is missing. Names of suppliers are texts,
  which no read model takes (`reporting.md` §2). `RPT-062` stays `SPEC`: its method E did not run.
  The program has no `Statements`, `Books` or facts of the new data sets yet; every one of these
  answers "not available", and nothing is sent.
- F15, `WAL-093` stays `SPEC`: pack and sums are built and tested; no program writes it, because
  the taker that encrypts is `WAL-094`. That one needs keys of the named persons and the archive
  outside the cell (L4, L7), and a decision about the format of encryption.
- F15, `WAL-095` is not built: no document describes the format of the insurer (`xu.md` names only
  `bond_insurer_1`).
- F16, `QLT-063` stays `SPEC`: somebody who did not write the instructions has to carry each one
  out. What they mark as **Open** waits for images, the key service and the procedures of
  `recovery.md` §6.
- F16, `OPS-112` stays `SPEC`: package, signatures and the search for personal values are tested, but the
  program of `operations` has no source for versions, digests and failures of the other parts; it
  says `not_known` for them until `Help` is given.
