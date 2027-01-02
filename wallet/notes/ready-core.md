<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->

# Readiness, role W-CORE: how it is built and what is open

The questions for the maintainer stand in [questions-1.md](questions-1.md).

## FWA-10: calls between programs

A program that holds several modules runs one server for each: its own address, its own checks, its own records. The
frame needs no change; `people` does the same for `consent`.

| Called module | Other side | Callers connected | State |
|---|---|---|---|
| `ledger` | `parts/books` | none | Built and tested over TLS; the engine must start it |
| `wallets` | `parts/books` | `parts/service` calls it already | The same |
| `pricing-limits` | `parts/books` | none | The same |
| `settlement` | `parts/books` | `merchants` (batches, end of a payout account), `agents` (end of a payout account) | Built and tested; reads and ends work, everything that needs money around it still refuses |
| `messages` | `parts/service` | `agents`, `lending`, `payments`, `business` (payers) | Runs with rules, signed texts, people, gateways and its job `deliver`; tested over TLS from the call to the gateway |

`messages` needs in its file `texts.folder`, `connector.sms` (`_second`, `connector.push`, `connector.email`), and in its
folder of keys `text-packs` (one public key on each line). The purposes of `parties` and `consent` need its lines for
`message.Send`: `party.GetMasked`, `party.Get` with `data.contacts`, `consent.Check`; `tests/harness/neighbour.rs` shows
them. A gateway names the purpose `delivery` in its document.

What the engine has to do (`W-ENGINE`): read `Books` from its settings, hand over the modules it has composed, and
serve them beside its own interface. The request is in the letter box.

Connectors that `parts/service` asks itself, each named by a setting: `connector.payment_network` (list of banks, accounts,
receive codes), `connector.registry` (reported accounts, organisations) and `connector.biller` (catalogue, references,
bills, operators). Without the setting the other side counts as absent. What is left in the list below waits for the
engine, or for an operation that no module has; a card at the till is not
started either, because nobody books the charged card yet.

The ports that nobody answers stand in `registers/parts/ports.tsv`, and a test compares it with the source. It is the
measure of this task: it may only become shorter.

### Decisions taken on the way

- `settlement` decides itself whose batches a pass opens, from the party of the pass and its own table; the port that
  asked somebody else is gone (`ARC-087`). A module without a pass keeps the access of the document.
- A program hands a pass on also to an operation whose document names that pass. The generator writes these names into
  `kit-contract`, because the caller has no declaration of the other module. The receiver checks the same as before.
- `0500_settlement_engine.sql` lets the sign-in `engine` write `settlement`: a cut-off books in the ledger in one
  transaction with the batch.
- A payment that `settlement` asks for is answered with "unknown", never with "not sent", as long as nobody carries it out.

### Found while building

- `wallet.Open` believed only an approval that the call itself carries, so every opening over the network was refused
  (`WLT-1055`). Since A-01 is answered a module opens the kinds of its own on the pass of the operation that it hands on,
  with the IDs of the evidence (application, contract, two of the staff, goal). A job or an event has no pass and opens nothing.
- `pricing.GrantTemporaryLimit` runs in a transaction and asks nobody there (`ARC-024`): it is refused for a customer
  whose level is not known yet.
- `cargo test -p engine-part --test e2e` has one failing test on `plux3_cld`, `a_movement_from_quote_to_completed`: its
  release has no document `institution`. It fails without the changes of this role; it belongs to `W-ENGINE`.
- 13 of the 32 kinds of documents have no schema in `configuration`, so a release with one of them is refused and the
  module never gets its rules. `message_rules`, `releases`, `agent_classes`,
  `merchant_categories`, `savings_products`, `card_products`, `loan_products`, `billers` and `terms` are added, each with its reader in `parts/rulings`; the others follow with their modules.
- The program of `configuration` attaches no owner of prices (`PRL-050`), so a release with fees, limits, commission or
  rates always ends with `trial_missing` and cannot start. `parts/books/src/prices.rs` answers all but the movements to try.
- The program of `configuration` does not reach `staff` (`NoChanges` in `parts/staff/src/setup.rs`): no change is opened
  or counted as signed, so after the first documents no release starts at all (`CFG-040`). The registers allow both calls; what is signed
  does not fit yet, which is question A-07. The trial of prices waits for Q-19.
- `payments` sends a token also to a number that is not the customer's own. `message.Send` takes a number only for a
  code, so `send_token` stays refused; the token stays visible in the app.
- `identity` lets no module end or list sessions yet (`BUS-008`): the request is in the letter box for `W-ENGINE`.
- A document can satisfy its schema and still be refused by its module. The readers are therefore in `parts/rulings`,
  and the program of `configuration` tries them before a release passes or starts. A new reader goes into `unusable`.
- A job slept its whole pause when it could not work, also in the first moments after a start, when a program does not
  know its orders yet: a daily job lost a day with each restart. Resting jobs now look again after 5 seconds.
- `ListBillers` of the contract `biller` answers in the language of the request, but no field carries a language. The
  contract needs one (or names per language) before the catalogue of a connector can be read.

**Calendar and settlement (2026-12-31).** Business days now come from the pack and the released `calendar` together,
in the engine and in every other program (`CFG-100`); a country whose zone is a rule and no name can send money to
other banks. `Clearing` of settlement holds the release: shares, business day and the end of a past one answer. Still
without a source: `terms` (`staff.moneyStep` is "1 daily product limit" with no product for a counterparty, and no
document says when a payout at once arrives), `scheduled` and `next_payout` (no document says how a schedule is
written).

**Events (2026-12-31).** Only `risk` took events. Now nine modules of `service` take those that their documents name
(`parts/service/src/news.rs`), and `risk` sends its own:

| Receiver | From | What it does |
|---|---|---|
| `insights` | `consent`, `parties` | Deletes the results when the consent or the person ends |
| `marketplace` | `consent`, `parties` | Ends the access of a partner for what no consent covers any more; suspends a restricted partner |
| `payments`, `savings` | `parties` | Stops automatic payments; ends the dues of a member who has died |
| `accounts`, `business` | `parties` | Ends links and access with the relation |
| `agents`, `merchants` | `onboarding`; `merchants` also `parties` | Goes on or ends with the registration; ends the work of a cashier |
| `onboarding`, `trust` | `risk` | New due date of the review; the decision about a report of fraud |
| `risk` | `onboarding` | Rates again after a new level |
| `payments`, `transfers`, `agents`, `support`, `onboarding` | `movement` (sent once the engine sends) | Ends the purchase; joins the check of the payee with its movement; ends the cash service; closes what a dispute decided; the first use of a customer registered by an agent |

Each sender names the addresses in `events.receivers`. What the documents name and what does not arrive yet stands in
`registers/parts/events.tsv`; the test `events` of `standing` compares it with the source, and it may only become shorter.
Most lines wait for the engine and `identity`, which send nothing. `business` does not hear of a finished registration,
because nobody answers its question for the owners of an application (`Others::application`).
`agents` took the ID of a quote as a plain UUID; `movement` names it `qte_…`, so every cash service would have been
refused as damaged. The definition now says `qte_`, as those of all other modules do.

**Messages from events (2027-01-01).** `messages` took no event, so nobody was told of an overdue loan, a stop or a new
payee unless a module asked for the message itself. It now takes 143 events of 22 modules. 33 events of messages.md §15
still tell nobody; `registers/parts/silent.tsv` names them, and a test lets the list only become shorter. Of them 23
belong to `movement` and `identity`, which do not send (CR-0016); the others go to many at once (new terms, maintenance,
a rate, a notice of a service) or name no person. `Books` sends the events of `wallets`, `pricing-limits` and
`settlement`; the engine needs `institution` and `events.receivers` for it.
A rule cannot tell yet a cash service from a transfer or USSD from the app, so `movement.completed` needs that first.

An event brings no person, and its work had no purpose: every question to another module was refused before it was sent.
So the marketplace could not take over a withdrawal. Five modules now ask for a purpose of their own; the files
`purposes` need `consent.Check marketplace market.ListAccess <per minute> allowed`, beside the lines that the jobs of
`messages` (`message.Send`), `merchants` (`merchant.Apply`), `onboarding` (`onboarding.SubmitStep`) and `trust`
(`trust.ReportFraud`) need in any case.

Seven tests depended on the real date and failed from 2027-01-01 on (five of `wallets`, `onboarding` the measures of a month, `parties` the end
of a right); they are independent of the day now. `a_guardianship_ends_on_the_birthday_of_majority` in `parties` will fail
from 2027-03-10 on, because the database looks at its own clock: to be repaired before.

**Age and guardians (2026-12-31).** `consent` asks `parties` inside the program `people` ([W-0036](../docs/adr/w-0036-calls-inside-a-program.md))
and takes consents of adults and of active guardians; before, it refused everybody. The file `purposes` of `people`
needs `party.Get consent <operation> <per minute> partyId,data` and `party.ListRelations consent <operation> <per minute>
relations,nextPageToken` for each operation that asks (`consent.Give`, `consent.PlaceHold`), and the first of them also
for the job (`consent.StartPrivacyRequest`), which looks once a day at everybody for whom a guardian has consented
(`CNS-074`). Open: a guardian cannot withdraw by the ID of a record, because the module knows the person only after it
has read the record.

**Registration (2026-12-31).** `onboarding` was served by no program; `parts/service` serves it now. Its job carries
applications on, `parties` gives and takes persons, levels and states, `risk` screens and rates, `wallets` opens the
first wallet, `messages` sends the code; the rules come from the pack and the settings. The terms come from the documents `terms` of the release,
which `people` puts into force for `consent`, and the acceptance goes there in the version and language of the
applicant. Not joined: the registers and the
supplier of identity checks (no contract data), the store of pictures, the queue of staff, the end of a relationship.
An application therefore ends in the review at best and is never approved by itself. `parties` needs in its file
`purposes` the lines of the job (`party.GetMasked`, `party.SetLevel`, `party.SetStatus`, `consent.Give` for `onboarding.SubmitStep`);
`tests/harness/neighbour.rs` shows three of them. Open in the module: when the terms change between the step and the
activation, the application waits and nobody asks for the new version. Open: A-08 and Q-20 of the sheet. The register of ports has grown by the
22 ports of this module, which were missing in it because the module ran nowhere.

### The emergency stop, reports and own protections (`trust`)

- `payments` goes to `risk.SetProtection`, `sessions` to `identity.EndSession`, a lost phone to
  `identity.BlockAccess`, the own protection to `risk.SetProtection`. The job `resume` repeats what has
  no answer, also after a restart; nothing ran it before, and nothing answered the steps of a stop.
- Every sending of a step has a key of its own. A stop that is kept during its lift is sent again under
  the same number: with one key `risk` would answer from memory and the payments would stay open.
- A module that begins a task of its own hands the work in hand on (`ReportPorts::beside`,
  `OnWork::taken_along`). Before, every question from such a task was refused before it was sent, the
  case of a report at `risk` as well. A test in `parts/standing/tests/tasks.rs` finds the next one.
- Open, and repeated until somebody answers: `exits` (order of the watch), `cards` (`card.Freeze` takes
  one card, and nobody tells `trust` the cards of a person), `waiting` and everything about a payment
  (facts of `movement`, CR-0014), the end of other sessions after a report (its own session is not
  stored), the recall (A-10), the limit of stops an hour (Q-21).
- A lift never ends yet, and a looser protection is never taken over: `risk` and the watch have to check
  the evidence of the person themselves, and `risk` has no keys of phones. The stop stays; that is the
  safe side, but no customer may meet it.

### Work that nobody started (FWA-11)

A module can be finished and tested while no program ever starts its work. Found by reading what each
module offers and no program calls; now two registers say it, and both only become shorter
(`parts/standing/tests/unused.rs`): `registers/parts/unstarted.tsv` (work) and
`registers/parts/unanswered.tsv` (questions that a module answers itself with "not known" because no
program does).

- **Started now:** the upkeep of `risk` with its five alarms; in `staff` the end of rights, of emergency
  access and of accounts that nobody uses (before, a right that had ended went on until somebody looked);
  the calendar check of `configuration`; notices, reminders, ended permissions, collected payments and
  purchases of `payments`; the desk, the scan, the assistant and the disputes of `support`; credited
  returns and recalls of `transfers`; forecasts of `insights`; gaps of `reach`; old messages.
- **One step that failed held back all after it** in seven modules. In `operations` nothing after the probe
  ever ran, because nobody answers the probe. `kit_flow::Round` does every step and tells the first
  fault at the end; a test reads the source for the old form. The probe is a job with its own alarm.
- **Every job runs once** in the real program, as the role of its module (`parts/service/tests/jobs.rs`).
  Eight fail there for a reason that the test names; a ninth is a fault.
- **Still not started:** interest of `savings` (needs the closed day of the ledger), the jobs of `wallets`
  and `settlement` (CR-0014), `connectors`, `staff.follow_directory` (no source), `risk.recheck` (needs
  the root of the watch), `agents.watch_float`, and what follows events of `movement` (CR-0016).
- **For the owner of `tools/crash`:** its check does not see `transaction_boxed::<…>(`, the form that
  `accounts` uses; so `accounts` has no boundaries and is not on the list.
- **CR-0013 is delivered by the platform** (`keys` in the assertion, only where asked for). `api` still
  refuses it; the sign-in (W-ENGINE) decides when a cell asks for it.

## Checks: what proves what (2027-01-01)

- `cargo run -p reqcheck check` does **not** run the rules about settings (`CFG-113`), alerts and
  runbooks, the breach analysis, pictures of the interfaces and reasons of lint exceptions. They
  run only as tests: `cargo test -p reqcheck`. Earlier slices of W-CORE were checked with the first
  command alone and left six of these rules red on `plux3_cld`; all six hold again.
- 259 settings are read by nothing and 308 have no test (`registers/readers/`).
- The rule about readers compares the prefix `levels.`, so `levels.<n>.name` counts as read; nothing
  reads it.
- `make wallet-fakes-check` fails: `tools/cell-sim` and `tools/fuzz` link `kit-contract` with the
  feature `suite`. Neither tool belongs to W-CORE.

## The batch of 2027-01-01: settings, migration, formats, test data, places of data

- `migration` was served by no program. The staff program (`parts/service`, `moving.rs`) holds it now, with nine of its
  settings. No copy of the cell and no old system can be reached, so no run starts; that is the safe answer.
- Settings that got a reader: deadlines of cases, queues, disputes and complaints (never later than the law), the limit of
  an adjustment, the mode, notice and group limit of savings, bounds and countries of the rating, the migration.
  `parts/books/src/pockets.rs` reads the 16 settings of `wallets`, **but the engine does not use it yet** (letter box).
- `kit/formats` reads and writes what banks, networks and card hosts speak: `pain.001`, `pain.002`, `pacs.002`, `pacs.004`,
  `pacs.008`, `pacs.028`, `camt.053`, MT940, ISO 8583. Each is strict, has its bounds in front, and refuses a statement
  whose balances are not the sum of its entries.
- `wallet/connectors` holds five connectors as pure functions: `iso20022-online`, `iso20022-file`, `iso8583-host`,
  `sms-http`, `screening-http`. **Open in FWA-17:** the program around them (it needs the gate of `W-GUARD`), the suite of each type against a
  simulator that speaks the real format. `Message` and `RawAnswer` of the kit carry raw bytes for it.
- `tools/testdata` makes every kind of person, staff for each duty, movements with each end, drawn papers, and the marker
  values with a search that also finds them in hexadecimal, Base64 and UTF-16. **Open in RUN-02:** planting them in the run of
  the whole cell (RUN-01).
- `walletctl cell migrate` brings a finished cell to the migrations of the program. **Open in FWA-21:** the procedures of
  recovery §6 with two persons; their signatures wait for A-07.
- The residency table is read (`standing::Residency`), the officer is told 90 and 30 days before a permit ends, and a place
  whose permit ended counts no more. **Open in FWA-19:** every part asks the table before it writes; for that a part has to know its
  place from the proof of its machine.

## The programs at the edge (FWA-12, 2027-01-01)

| Program | What it does | Still refuses |
|---|---|---|
| `callback` | Takes messages of banks over TLS at registered addresses, seals the original for the watch and the message for the program of the connector | Everything with 503: the watch has no interface for originals (CR-0019), and the call to `connectors` is question A-13 |
| `api` (`wallet-api`) | Sealed calls of the app through the gateway (mutual TLS) and through the second address; opens, checks, hands on, seals the answer | Every signed-in call: an edge may not read the list of ended sessions (question A-14). Every sign-in: CR-0018. USSD: no operation is configured |
| `portal`, `business` | One origin each: pages of the release from a list of hashes with a strict content policy, and calls that a browser key has signed | The same two; the pages themselves are not written (FWA-08, HRD-17) |

- `kit/wire` holds what a program needs without a database: configuration, TLS, calls, health, a listener for outsiders
  with limits. `kit/program` is built on it. `kit/edge` holds what the edge programs share. `kit/declared` is generated:
  the operations of every module, without the module. `registers/parts/{api,callback,portal,business}.crates` list the
  libraries of each program, and a test and `reqcheck` keep code that speaks to a database out (`ARC-080`).
- **Found:** a sealed call had no place for the idempotency key, so the first changing call of the app would have been
  refused. Key and approval ID now stand inside the seal (platform §14). The runtime of the platform has to write the same
  form (CR-0010).
- **Found:** a part carries its error as text inside the error of `ConnectRPC`. The edge now takes it out and gives the app
  the one form of errors; what cannot be read counts as "outcome unknown", never as "refused".
- **Found:** codes of the delivered connectors with `_` counted as unreadable, so a refused SMS stayed "unknown".
- The folder of keys holds `tokens`, `lists` and `network` as in every program; `watch-originals` and `callbacks`
  for `callback`. Certificates, channel keys and the key set of the platform are kept current by an agent of the
  installation, which is not written yet (D-11).
- **Open in FWA-12:** several instances of `api` (shared store), reduced caps of the second address for the guard, the
  partner interface (`MKT-125`), the stream that resumes (`ARC-075`), the origin for files (`SCR-061`), the sign-in of
  partners (`SCR-004`).
- `webhook-generic` delivers a file as a notice. Its gate signs (`ARC-073`, CR-0019).

## The pack for a failed institution (FWA-18, 2027-01-01)

`books::Packs` keeps the pack of a daily proof in `pack.folder`, closed for the persons whose certificates lie in
`pack.persons`; the institution keeps its lists of contracts, agents, suppliers and persons in `pack.lists` as JSON. A
program that lacks one of them does not start. A folder gets its final name only when every file is on the disk. A named
person opens a part with `openssl cms -decrypt -inform DER -in <part> -inkey <key> -recip <certificate>`.

- **Waits:** the engine has to call it after each daily proof (addition to CR-0014); Q-13 confirms the form.
- **Not proven by the file itself:** who made it. A receiver compares the hash of `contents.csv` with the one that the
  institution tells him; a seal over the list follows with the document keys (K-27).
- **Open:** the yearly exercise and `safeguarding.packHours` as an alarm, the file for the insurer (`WAL-095`), fonts.

## Statements of the banks beside the books (FWA-21, 2027-01-01)

`walletctl cell compare <file>` reads `camt.053` and MT940 files as the banks sent them and compares each line with
`settlement.crossing` of any copy of a database, also a restored one. A line finds its payment only by a name that we or
the bank gave, never by an equal amount. The signed result names money that left or came without a movement, payments
that a statement should show and does not, other amounts, lines shown twice, balances that do not follow each other, and
outcomes that were open or final in another way. An account without a statement ends the comparison: silence is no
agreement. It ends with 0 (agrees), 2 (differs) or 1 (not carried out), and changes nothing.

**Open in FWA-21:** `cell.restore`, `cell.replay`, `cell.level`, `part.replace`, `part.rollback`.

## Calls that a service hands on (2027-01-01)

The app reaches `movement`, `wallets`, `pricing-limits` and `settlement` only through `accounts`, `merchants` or
`agents`, and the portal reaches some views through `trust` (`PASSED_ON` in `kit-request`). `kit_program::relay` is the
missing side in the service: it checks the pass as for an own operation, records the call, hands on the pass, the key and
what came beside them without a change, and gives back the answer. `parts/service` does it for every module behind it
whose address its file names (`movement.address`, `wallets.address`, `pricing.address`, `settlement.address`,
`risk.address`, `operations.address`). A pass counts once in the module that changes something, not in front (`PRF-016`).

**Open since A-15 (W-0037):** the module behind takes the person only when the service in front names itself and the
register lets that module relay this operation (`relays` in `kit-request`); the pass is checked a second time there.
`kit/program/tests/all/relay.rs` holds both sides: the way that is open and every one that stays shut.

## Faults of the catalogue with a test (HRD-14, 2027-01-01)

| Fault | Test |
|---|---|
| F-03 a machine gone in the middle of a step | `parts/service/tests/faults.rs`: the other instance ends it within 30 s, once |
| F-05 the database process dies; without the change to a second copy | `parts/service/tests/database_gone.rs` |
| F-06 second copy gone | `kit/program/tests/copies.rs` |
| F-08 full disk, of the tables and of the log | `modules/ledger/tests/full_disk.rs`; the alert at 80% belongs to the machine and is open |
| F-12 databases of one institution refuse connections | `kit/db/tests/server/faults.rs`; latency under load belongs to G1 |
| F-19 300 ms and lost pieces on the way to the database | `parts/service/tests/faults.rs`; a program did not even start there before, because its check had 10 s for all queries |
| F-23 callback before the answer, F-53 guard away or refusing | `modules/movement/tests/server/sending_window.rs` |
| F-34 clock that jumps, F-47 certificate not renewed | `kit/wire/src/sound.rs`, `kit/edge` |
| F-37 migration interrupted | `kit/db/tests/server/migrations.rs` |
| F-38 message provider silent | `modules/messages/tests/server/delivery.rs` |
| F-49 file cut off | `modules/business/tests/server/files.rs` |

**Without a test:** F-04 F-17 F-30 F-32 F-33 F-36 F-42 F-48 F-52 F-54 to F-60. Most need several
machines (G1) or the programs of other sessions.

## Money that may not leave (MOV-112 to MOV-114, 2027-01-01)

`0501_movement_send_window` keeps with every hold until when the money may leave. Nothing is sent after it, no permission
outlives it, and "could not be sent" is said only after it; the database holds all three for every role. A refusal of the
guard ends the movement with `WLT-1120`, the end of the time with `WLT-1113`; both free the money in the same transaction.
For the program of the engine (FWA-06): `Gate::permit` answers a `Ruling`, `Departure.until_ms` is the last moment for the
gate, and `SendRules.send_window_ms` takes `movement.sendWindow`.

`Route.cut_off` carries the position of the counterparty from `settlement` (`STL-041`): a quote and a new movement end
with `WLT-1262`, what is authorised before still leaves. **Open:** the engine fills it from
`settlement.positionChanged`, within 5 s; while it does not know the position it states `true`.

## Places that are served (CFG-064, 2027-01-01)

`onboarding` refuses an address, and the country of a company, that the institution does not list in `places` of its
document (`WLT-1570`). Without a list nobody is served. Shops of a merchant and agents state no place yet, so they ask
nothing.

## Connectors as programs (FWA-17, 2027-01-01)

`kit/partner` is the frame: a connector crate implements `Partner` and has a program. It takes calls of `wallet-connector`
alone over mutual TLS, checks the envelope, writes the message, hands it to `gate-<id>` and reads the answer; many calls at
once. `connector-sms-http` (`Send`, `GetStatus`) and `connector-screening-http` (`ScreenParty`, `ScreenPayment`,
`GetListEntry`) are such programs. `wallet-connector` holds several connectors of one release and asks with `GetOutcome`
after an unclear answer. Each was tested as a real process against a partner and a gate in the test, and the whole way
from `identity` over `wallet-connector` to the gate.

**Repaired on the way:** a connector was locked during every external answer; its memory of answered requests had no end;
an answer of the screening and a delivery without a receipt could never count as done, because their reference was empty.

`wallet-connector` follows the releases of `configuration`: breaker, retries, plan of enquiries, sizes, warnings and the
check of health are settings with their bounds (`parts/connector/src/chosen.rs`). Seven jobs run now: send what is stored,
settle attempts without an answer, enquire, hand callbacks over, probe a blocked operation, watch credentials, and tell of
results that no module has stored. Before, none of them ran: a breaker that had opened stayed open for ever. Its alarms
reach staff. Files (`fetch_due`, `process_files`, `send_files`) wait for the gate; `restored` and `stop` for their callers.

**Open:** connectors with money (the keys of the instructions are not handed over: FWA-06), the gate itself (CR-0019),
files (`webhook-generic`: the contract gives the gate no target and no stream), callbacks, reading foreign messages in a
process of their own (`CNX-057`).

## Settings and events that had no effect (2027-01-01)

**Found by comparing the registers with the programs.** Each was written and tested inside its module, and nothing in a
running program used it.

| What | Before | Now |
|---|---|---|
| Work of the connector program (send, ask again, probe, hand over) | Started never: a stored call was never sent, an open breaker stayed open | Seven jobs, each a line in `registers/parts/jobs.tsv` |
| Upkeep of `parties` | Started never: a change of number never ended, keys of erased persons stayed in memory | Job `upkeep` |
| Links to closed accounts, contents of old migration files | Never removed | Jobs `remove_closed`, `purge` |
| Alerts of operations and reporting | Only in a log, or refused | `Alerts`, each with a runbook |
| Retention of personal data (`CFG-115`) | No document could state it | Kind `retention`; `consent` takes the rules of the release |
| Calendar of returns, scheduled reports | No report was made or owed by itself | `scheduled` and `due` of a document `reports`; a duty of the pack without a report raises `reporting.CalendarOpen` |
| End of a movement | A failed or expired transfer left its request taken for ever | Free again at once |
| `movement.linked`, `movement.failed`, `support.dispute…`, `party.statusChanged` | `agents`, `lending`, `marketplace`, `merchants`, `savings`, `support` did not take them | Taken; what an event means for money is asked of its owner, and without an answer the event comes again |
| Comparison of all parties with a new list (`RSK-064`) | No time was watched | `risk.rescreenTime`, alert `risk.rescreenLate`, migration `0502` |

| A number or email address, or a change of number, that nobody proves (parties.md §3.3, §3.5) | Waited for ever, and a waiting main address refused its own proof | Ends after `party.contactProofLifetime`; an address stays; a proof takes the place of what waited (migration 0503) |
| A child that comes of age (`SAV-067`) | Its goals stayed with the guardian for ever | Handed over after the event, once `parties` names no guardian |
| Consent to compare an address book (`PTY-080`) | `parties` never heard of it: refused for everybody | `consent` tells `parties`, inside the program `people` without a connection to itself |
| Figures for operational reports (`RPT-005` to `RPT-007`) | No event reached `reporting`: every operational report was empty | `parties`, `support`, `trust`, `risk`, `operations`, `marketplace` fill eleven data sets and say each minute up to when they are whole |

**Still without a source:** `movements`, `payments`, `cash`, `agent_cash`, `merchant_payments` (W-ENGINE, as below);
`commissions`, `outlets`, `agent_quality`, `campaigns` and `tricked_refunds` lack an event that carries what the
data set needs.

**Waits for others.** `movement` names no receiver yet (`modules/movement/src/events_out.rs`, W-ENGINE): the pairs
`movement` to `lending`, `marketplace`, `merchants` and `savings` are now in `registers/parts/events.tsv`, where they were
missing. `card.disputeRaised` does not say the kind of the dispute, so that `support` cannot open one from it (`SUP-074`).
`business` cannot read the application of a company (A-09). `support` has no operation that tells it about a payment
(A-11): until then no dispute is opened by `movement.failed` or `payment.tokenMissing` (`SUP-071`, `SUP-072`), and its work on
an event needs a purpose once it may ask.

## Staff signatures, shared interfaces, wallets on a pass, helpers (2027-01-01)

**Two signatures of staff** are checked at every door (`kit/program/src/staffed`): the request, its content, two different
persons with the right, the reason. Operations §17 (raise, correct, hold, bulk) hands its work to the module that owns it, with both
signatures; the receiver checks them again. Open there:

- The ports `section`, `reveal`, `decide`, accounts, corrections, exceptions and files have no other side yet. Money is
  adjusted by nobody: the engine has no movement type for it (W-ENGINE).
- A bulk task of the steps from S2 on cannot name the digest that two persons signed for each target.
- Only `trust` may call `risk.KeepAmount`. Every other operation with four eyes outside §17 has nobody who prepares the
  change that both sign. Proposed: `staff` opens the change for a direct request.
- "The institution marks as protected" has no field; a search by wallet number or the last four digits waits for its index.

**Shared interfaces.** One program serves the same small interface for several modules (`kit/contract/src/shared.rs`): who
still has something open (`Closing`), what a wallet is used by (`WalletUse`), and the queue of staff. Not in the queue yet:
`lending`, the errands of `settlement`, `support` (`queue_callback`), `wallets`, `consent`, `risk`.

**Cards** ask the processor through a connector. In `people` their purposes need `party.Get cards <operation> <per minute>
data.contacts,data.names`.

**Savings goals** are wallets of their own (`pot`), and money goes only between a goal and a wallet of its owner, offered
only through `savings`. A standing order into a goal is refused still (no mandate for it).

**An adult helps another adult** (`PTY-120` to `PTY-127`): the relation `helper_of`, its closed list of operations
(`OF_HELPERS`), the offer, the payment and the sum of a month are built. The setting `party.helperMaxDays` is 0, so no
customer can begin one, until:

- the guard and the watch know that the approval of a helper with the relation of the payer is the word of the payer
  (W-GUARD; otherwise money that needs a permit would stop there; transfers inside need none);
- the engine program gives the engine its `Helpers` (`party.ListRelations` of the acting person and `party.CheckRight`
  with its terms), and `identity` asks `help.view` for a switch of role of a customer (W-ENGINE);
- `movement.completed` reaches `messages`, whose rules then need a condition on `actedBy` (`money_sent_for_you`).

**No offer over the network yet.** An offer needs the phone of the person (`DeviceId`), and the session token names none. A
module that hands on a pass therefore gets "device missing" from the engine. The request is in the letter box (W-ENGINE).

`parts/people/tests/released.rs` takes 79 s alone and has failed once beside seven other suites (it waits 90 s for a
release); it passes alone.

## Mutation test (HRD-17, 2027-01-01)

`make -C wallet wallet-mutation CRATE=<crate>` changes a crate in one place at a time, in a copy. Changes that cannot alter
the behaviour stand with a reason in `backend/.cargo/mutants.toml`.

| Crate | Changes | Found | Left |
|---|---|---|---|
| `kit-money` | 102 | 100 | One equal by nature (listed); one real gap: a time with a zone behind it, `…Z[UTC]`. It has a test now |
| `pin` (the interface) | 35 | about 15 | Codes that come back from the service had no strict test; they have one. Not run again yet |
| `ledger` | 368 | not finished | 16 tried in the first hour: a crate with a database takes a night |

`kit-request` (709 changes) runs; its first 90 showed no mistake in the code but five things that no test held: a letter
too many in base64, the count of calls over a whole window, a full counter that forgets a key, an end of a session that
later lists must not lift, and the exact edges of the times of a list. They have tests now.

`make -C wallet wallet-alone` runs each test alone, the last one first (`VER-003`): `kit-money`, `kit-ids`, `kit-flow`,
`kit-request`, `kit-db` and `kit-events` passed.

`pricing-limits` (1528 changes) and `movement` (1839) need the machine of the weekly run.

## Tests that end with the calendar

The ledger compares a hold with the clock of its server. `movement` tests place holds until 2027-04-14 and one until
2027-05-01; after these days they fail, as `a_guardianship_ends_on_the_birthday_of_majority` does from 2027-03-10.

## Answers of W-0037 that are not built yet (2027-01-01)

Built: A-01, A-02 (the right stands at `merchant.EndPayoutAccount`, whose pass alone opens the operation), A-09, A-11 to
A-16, Q-01, Q-02, Q-11, Q-13, Q-16, Q-18, Q-20, and Q-22 in the program of `parties`. Open, with the part that has to change:

| Answer | What is missing | Part |
|---|---|---|
| A-04 | Text packs are checked with ES256 | `messages`, `configuration` |
| A-06 | The segment of a borrower, tested over the network | `service` |
| A-07 | One content for everybody who signs a release; the same for `risk_rules` | `configuration`, `risk` |
| A-17 | The file for the insurer asks name and identity number, for this purpose alone | `books`, `people` |
| D-10 | An agent serves from the float | `agents`, `payments`, `transfers` |
| Q-03, Q-04 | The part of a request about own data, a recall that staff hold | `consent`, `support` |
| Q-05 to Q-09 | Joint accounts at a core, lifting a stop, cookie keys of the portals, vectors of RFC 9180 | `accounts`, `identity`, `portal`; letters |
| Q-10, Q-12 | Exact names, suppliers in the report (the read models of `reporting` hold codes only, so the texts need a place of their own) | `wallets`, `reporting` |
| Q-19, Q-21 | Signed reference movements, trust's stops | `pricing-limits`, `risk`, `identity` |

## Reports of deception, papers of shops, what a receiver owes (2027-01-02)

- A report of a deception in `trust` now opens a case in `support`: one over all payments of the report; a payment that does not
  fit gets a case of its own, and one whose outcome is unknown is asked again (`SUP-093`, `TRS-053`).
- `MER-100` is built in `merchants` (migration 0521): a receipt or credit note begins with the money, is registered once, and is
  held back as the pack says. The payer reads it with `merchant.GetPaper`. **Open:** the connector for `tax_documents`; until it
  exists, a shop in a place with such a rule shows no receipt code. `business` waits for the same connector (`BUS-086`).
- `TRF-083`: the engine has no movement that sends received money back to another institution (`returns_ref`). Without it a recall
  of a network can be held and refused, but not fulfilled. To be asked of `W-ENGINE`.
- `RSK-111` is built in `risk` (migration 0522): a block of an account that names an institution goes to the register of reported
  accounts after the second signature, and comes back from it when two persons end the block. **Open:** the connector of the type
  `registry` with `fraud_entries`; until then staff are alerted when the time of the country is over.

## Small agents, stops that hold up others, holds (2027-01-02)

Work of several short agents, each in a tree of its own, reviewed together before the merge. What the review and the new tests found
is worth more than the features:

- One wallet under a stop order undid every round of a sweep, so nobody else was swept. A round now passes by it (migration 0523).
- A payment that failed but was charged had its legal hours counted in business days. They are days of the calendar.
- The lender's answer was believed with sums below zero. It now counts only whole.
- Whoever left with a shop still open kept a shop that took money. It is suspended now; its money stays.
- `party.findableDefault` on would have shown children to whoever has their number. Only a known adult is found.
- A country pack without `ages.minorProductsAllowed` counted as "allowed". It now means the age of majority.

Built: nine settings are obeyed; the public mid rate for `accounts`; the loan as its lender states it; `consent.CheckHold`, and
holds that `parties` knows; `support` deletes what is older than its period, never under a hold and never without an answer; the
consent of a partner ends with the partner; a release alone adds fee, limit, biller and brand (`QLT-053`).

**Open, of others:** `books` runs in no program (CR-0031), so the sweeps of wallets run in tests only; baskets wait for CR-0030;
most ports of `lending`, `savings` and `merchants` about money wait for the engine, which takes no word of a module for the proof of
a person. **Open here:** between `CheckHold` and the deletion in `support` a hold can be placed: both lie in different databases.
The period has ended by then, and the window is the time of one call. A hold on a case is not known to `parties`.

**Lesson:** a test program started without cargo needs `RUSTUP_TOOLCHAIN`, else each one that builds another program tries to install
the default toolchain. Each tree needs its own target folder: two trees in one folder check the files of the other.
