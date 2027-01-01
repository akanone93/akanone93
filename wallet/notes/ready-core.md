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

- `wallet.Open` believes only an approval that the call itself carries. The programs that open wallets for a person
  bring none, so every such opening is refused over the network (`WLT-1055`). What they have to bring is question A-01.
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
