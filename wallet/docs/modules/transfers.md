# Transfers (`TRF`)

Everything a person does to send money to a person or an account, or to ask for it: payees, finding the receiver, the name check, transfers at home and abroad, schedules, money requests, splits, returns and recalls. The module prepares each payment and keeps the meaning around it; the movement engine carries the money.

| | |
|---|---|
| Module | `transfers` · prefix `TRF` · risk High |
| Depends on | `movement`, `parties`, `wallets`, `connectors` (payment network, remittance), `messages`, `configuration` |
| Used by | `business`; `support` and `messages` through events |
| Package and schema | `wallet/backend/modules/transfers`, package `transfer`, schema `transfer` in `core` |
| Errors | `WLT-1800` to `WLT-1849` |

## 1. Scope

**In:** payees, receiver look-up, name check, preparation of the types `own_transfer`, `p2p_transfer`, `claim_transfer`, `bank_transfer_out`, `instant_out`, `account_transfer`, `remit_out` and `fx_conversion`, the handling around `instant_in` and `remit_in`, schedules, money requests, splits, sending money back, blocking senders, who may find a customer, recalls, notes, the plugin `send`.
**Out:** states of payments, approval and journals (`movement`), fees, rates and limits (`pricing-limits`), decisions on fraud and screening (`risk`), cases about a disagreement (`support`), own accounts and history (`accounts`), company bulk payments (`business`), bills and merchants (`payments`).

## 2. Data

No field of this schema holds a name, a phone number, an account number or free text. Such values are stored in the vault by `parties`; this schema holds the reference (`xac_…` or `nte_…`), a masked display value and a keyed hash for comparison.

### 2.1 `payee`

| Field | Type | Notes |
|---|---|---|
| `id` | `pye_` ID | |
| `owner_party_id`, `acting_for` | `pty_` | Whose list it is |
| `kind` | `customer`, `wallet`, `bank_account`, `alias`, `abroad` | |
| `state` | `new`, `confirmed`, `removed`, `blocked` | §3.1 |
| `nickname_ref` | `nte_` or empty | The owner's own name for the payee |
| `target_party_id`, `target_wallet_id` | ID or empty | For `customer` and `wallet` |
| `external_ref` | `xac_` or empty | Receiver data for `bank_account`, `alias`, `abroad` |
| `masked`, `value_hash` | text, bytes | Unique per owner and hash among payees not `removed` |
| `bank_code`, `country` | text | Where known |
| `saved` | boolean | `false`: created by a payment and not shown in the saved list |
| `last_check_id` | UUID or empty | §2.2 |
| `first_paid_at`, `last_paid_at`, `payment_count` | instant, instant, integer | Changed only by completed movements |
| `created_at`, `etag` | instant, text | |

### 2.2 `name_check`

| Field | Type | Notes |
|---|---|---|
| `id`, `payee_id`, `party_id` | UUID, `pye_`, `pty_` | |
| `result` | `match`, `close_match`, `no_match`, `not_possible`, `timeout` | |
| `checked_name_ref`, `returned_name_ref` | `nte_` or empty | What was typed; what the other side returned |
| `target_hash` | bytes | Details the check was made for |
| `checked_at` | instant | |
| `accepted_at`, `accepted_choice`, `quote_id`, `movement_id` | | Evidence that the sender saw the result and chose to continue |

### 2.3 `claim`

| Field | Type | Notes |
|---|---|---|
| `movement_id`, `sender_party_id` | `mov_`, `pty_` | One per `claim_transfer` |
| `receiver_ref`, `receiver_hash` | `xac_`, bytes | Phone number in the vault and its keyed hash |
| `state` | `waiting`, `claimed`, `returned`, `cancelled` | Follows the movement |
| `expires_at` | instant | Submission plus `transfer.claimLifetime` |
| `claimant_party_id` | `pty_` or empty | Set when a registered customer is matched |

### 2.4 `schedule` and `schedule_run`

| Field | Type | Notes |
|---|---|---|
| `id` | `sch_` ID | |
| `party_id`, `acting_for` | `pty_` | |
| `source`, `payee_id` | endpoint, `pye_` | |
| `amount`, `amount_limit` | `Money` | `amount_limit` is the approved upper limit |
| `frequency` | `once`, `daily`, `weekly`, `monthly`, `yearly` | |
| `start_date`, `day_rule` | date; weekday, day 1–31 or `last` | |
| `end_rule` | `date`, `count`, `none` | With `end_date` or `count` |
| `non_business_day` | `before`, `after`, `same_day` | `same_day` only for instant routes |
| `note_ref` | `nte_` or empty | |
| `approval_id` | `apr_` | The approval of the set-up (`MOV-053`) |
| `state` | `active`, `paused`, `cancelled`, `finished` | §3.2 |
| `next_date`, `failures_in_row`, `pause_reason`, `etag` | | |
| `run.due_date`, `run.run_date` | date | `(schedule_id, due_date)` is unique |
| `run.state` | `due`, `submitted`, `waiting_retry`, `done`, `failed`, `skipped` | §3.3 |
| `run.attempt`, `run.movement_id`, `run.reason` | | |

### 2.5 `money_request`

| Field | Type | Notes |
|---|---|---|
| `id` | `req_` ID | |
| `requester_party_id`, `requester_wallet_id` | | Empty party for a request from the network |
| `origin` | `customer`, `link`, `split`, `network` | |
| `payer_party_id`, `payer_ref`, `network_request_ref` | ID, `xac_`, text | |
| `amount` | `Money` or empty | Empty: the payer chooses |
| `note_ref`, `due_date`, `expires_at` | | |
| `state` | `open`, `paid`, `declined`, `expired`, `cancelled` | §3.4 |
| `live_quote_id`, `live_quote_expires_at` | | At most one payment in preparation |
| `movement_id`, `split_id` | | |
| `reminders_sent`, `last_reminder_at` | integer, instant | |
| `link_hash` | bytes, `secret` | Hash of the code in the link |

### 2.6 `split` and `split_share`

| Field | Type | Notes |
|---|---|---|
| `id`, `owner_party_id` | UUID, `pty_` | |
| `source_movement_id` | `mov_` or empty | A past payment, or empty for a new amount |
| `total` | `Money` | |
| `mode` | `equal`, `individual` | |
| `state` | `open`, `closed` | |
| `share.position`, `share.party_id`, `share.amount` | | Position 1 takes the rounding difference |
| `share.request_id`, `share.state` | `req_`; `own`, `open`, `paid`, `declined`, `expired` | `own` is the owner's share |

### 2.7 `remittance`

| Field | Type | Notes |
|---|---|---|
| `movement_id`, `payee_id` | | |
| `corridor`, `method` | text; `account`, `wallet`, `cash_pickup` | |
| `purpose_code`, `relation_code`, `source_of_funds_code` | code | |
| `partner_ref` | text | |
| `pickup_code` | text, `secret` | Encrypted; only for `cash_pickup` |
| `return_rate_rule` | `original`, `current` | As shown before sending |
| `state` | `sent`, `ready`, `paid_out`, `cancel_requested`, `returned` | §3.5 |

### 2.8 `recall`, `sender_block`, `preference`

| Field | Type | Notes |
|---|---|---|
| `recall.id`, `recall.movement_id`, `recall.direction` | UUID, `mov_`, `inside` or `outside` | One open recall per movement |
| `recall.state` | `asked`, `accepted`, `refused`, `no_answer`, `case` | §3.6 |
| `recall.reason_code`, `recall.note_ref`, `recall.answer_due_at` | | |
| `recall.return_movement_id` | `mov_` or empty | |
| `sender_block.party_id`, `sender_block.blocked_party_id` | `pty_` | Or `blocked_hash` for a sender outside |
| `preference.instant_out` | boolean | Instant payments to other institutions; on unless the customer switched them off |
| `preference.party_id`, `preference.findable_by` | `pty_`; `everyone`, `known`, `nobody` | `known`: people who were paid by or have paid the customer |

## 3. States

### 3.1 Payee

```mermaid
stateDiagram-v2
  [*] --> new
  new --> confirmed
  new --> removed
  confirmed --> new
  confirmed --> removed
  new --> blocked
  confirmed --> blocked
  blocked --> new
  removed --> [*]
```

| From | To | When |
|---|---|---|
| — | `new` | Added, or created by the first preparation of a payment |
| `new` | `confirmed` | The first movement to it completed |
| `confirmed` | `new` | Its receiver details changed |
| `new`, `confirmed` | `blocked` | Staff, or a confirmed fraud report, blocked the target |
| `blocked` | `new` | The block was lifted |
| `new`, `confirmed` | `removed` | Removed by the owner; final |

### 3.2 Schedule

```mermaid
stateDiagram-v2
  [*] --> active
  active --> paused
  paused --> active
  active --> cancelled
  paused --> cancelled
  active --> finished
  cancelled --> [*]
  finished --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | Created with an approval |
| `active` | `paused` | By the customer, after repeated failures, a changed name, or a removed or blocked payee |
| `paused` | `active` | By the customer |
| `active`, `paused` | `cancelled` | By the customer or at closing; final |
| `active` | `finished` | The end date or number is reached; final |

### 3.3 Schedule run

```mermaid
stateDiagram-v2
  [*] --> due
  due --> submitted
  due --> skipped
  submitted --> done
  submitted --> waiting_retry
  submitted --> failed
  waiting_retry --> submitted
  waiting_retry --> failed
  done --> [*]
  failed --> [*]
  skipped --> [*]
```

| From | To | When |
|---|---|---|
| — | `due` | The run date is reached |
| `due` | `submitted` | The attempt number is stored and the movement is submitted |
| `due` | `skipped` | The schedule was paused or cancelled before submission |
| `submitted` | `done` | The movement completed |
| `submitted` | `waiting_retry` | The movement was refused for missing funds and a retry time remains that day |
| `waiting_retry` | `submitted` | A retry time is reached |
| `submitted`, `waiting_retry` | `failed` | Refused or failed otherwise, or no retry time remains |

### 3.4 Money request

```mermaid
stateDiagram-v2
  [*] --> open
  open --> paid
  open --> declined
  open --> expired
  open --> cancelled
  paid --> [*]
  declined --> [*]
  expired --> [*]
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | Created, or received from the network |
| `open` | `paid` | A movement prepared for it completed |
| `open` | `declined` | The payer declined |
| `open` | `expired` | `expires_at` passed with no payment in progress |
| `open` | `cancelled` | The requester withdrew it |

`paid`, `declined`, `expired` and `cancelled` are final.

### 3.5 Remittance

```mermaid
stateDiagram-v2
  [*] --> sent
  sent --> ready
  sent --> paid_out
  ready --> paid_out
  sent --> cancel_requested
  ready --> cancel_requested
  cancel_requested --> returned
  cancel_requested --> paid_out
  sent --> returned
  ready --> returned
  paid_out --> [*]
  returned --> [*]
```

| From | To | When |
|---|---|---|
| — | `sent` | The partner accepted the order |
| `sent` | `ready` | The partner reports that cash can be collected |
| `sent`, `ready` | `paid_out` | The partner reports payment to the receiver; final |
| `sent`, `ready` | `cancel_requested` | The sender asked to cancel |
| `cancel_requested` | `returned` | The partner confirms the cancellation |
| `cancel_requested` | `paid_out` | The money was already paid out |
| `sent`, `ready` | `returned` | The partner sends the money back; final |

### 3.6 Recall

```mermaid
stateDiagram-v2
  [*] --> asked
  asked --> accepted
  asked --> refused
  asked --> no_answer
  refused --> case
  no_answer --> case
  no_answer --> accepted
  accepted --> [*]
  case --> [*]
```

| From | To | When |
|---|---|---|
| — | `asked` | The sender asked for the money back |
| `asked` | `accepted` | The receiver or the other bank agreed and the return completed |
| `asked` | `refused` | The receiver or the other bank refused |
| `asked` | `no_answer` | No answer until `answer_due_at` |
| `no_answer` | `accepted` | A later acceptance completed the return |
| `refused`, `no_answer` | `case` | The sender asked support to look at it; `support` owns the case from then |

`accepted` and `case` are final for this module; `refused` is final, and `no_answer` is final unless an acceptance arrives later, when the sender does not ask support.

## 4. How a transfer is made

```mermaid
sequenceDiagram
  participant P as Plugin send
  participant T as transfers
  participant N as payment network
  participant M as movement
  P->>T: transfer.ResolveReceiver
  T-->>P: receiver, masked
  P->>T: transfer.Prepare
  T->>N: CheckPayee (if due)
  T->>M: movement.Quote
  M-->>T: quote
  T-->>P: quote with content, name check, route, arrival
  P->>M: movement.Submit or movement.ApproveWithPin
  M-->>T: movement.completed, failed, pending, awaitingApproval
```

The module stores, for every quote it asked for, what the quote was for (payee, request, share, claim, remittance details). It connects a movement to that record by the quote ID carried by the movement events.

## 5. Requirements

### 5.1 Payees and finding the receiver

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-001` | When a payment is prepared for a receiver that is not in the list of the customer, the module **MUST** create a payee with `saved` false; it **MUST** appear in the saved list only after the customer chooses to save it. | I, E | Medium | WIP |
| `TRF-002` | If a payee is added whose kind and target equal those of a payee that is not `removed`, then the module **MUST** return the existing payee and create no second one, also when both requests arrive at the same moment. | I, P | Medium | WIP |
| `TRF-003` | The module **MUST** store receiver data only through `party.PutExternalAccount`; its schema, events and logs **MUST NOT** contain a name, phone number or account number in full. | S, I | High | WIP |
| `TRF-004` | If a principal uses a payee, request, schedule, split or recall of another party, then the module **MUST** answer `WLT-0004`; for another party's company or child it **MUST** first pass `party.CheckRight`. | S | High | WIP |
| `TRF-005` | A receiver **MUST** be findable by phone number, wallet number, bank and account number, QR code, contact of the phone, recent payee and saved payee. For a phone number the module **MUST** look first among own customers and then in the national alias service with `payment_network.ResolveAlias`. | U, C, E | Medium | SPEC |
| `TRF-006` | If an account number fails the check-digit rule of its country or its bank is not in the list of participants, then the module **MUST** refuse with `WLT-1801` before any name check or quote. | U, C | Medium | WIP |
| `TRF-007` | When a phone number cannot receive directly, the answer **MUST** be `WLT-1800` with the alternatives that the institution offers, and **MUST** be the same for an unknown number and for a customer who may not be found, in content and in response time within the tolerance of the security test. | S, E | High | WIP |
| `TRF-008` | If a party looks up more different phone numbers or aliases than `transfer.lookupLimit` allows, then the module **MUST** refuse with `WLT-1802` and publish `transfer.lookupLimitReached`. | S, I | High | WIP |
| `TRF-009` | Contacts of the phone **MUST** be matched only through `party.MatchContacts`; if the consent is missing, then the app **MUST** offer manual entry and ask for no contact data. | S, E | High | SPEC |
| `TRF-010` | If a scanned or stored QR picture is neither an own receive code nor the national format, or it holds a web address, then the module **MUST** refuse with `WLT-1803` and **MUST NOT** open the address. | U, S | High | WIP |

### 5.2 Name check

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-011` | Before the first payment to a payee, and when the last check is older than `transfer.checkMaxAge` or the details changed, the module **MUST** check the name with `payment_network.CheckPayee`, or with the registered name for an own customer, and store the result and time; where the network offers no check, the result **MUST** be `not_possible` and the review sheet **MUST** say so. | C, I | High | WIP |
| `TRF-012` | A result of `close_match` **MUST** show the correct name, and `close_match` and `no_match` **MUST** need a second, explicit confirmation on the review sheet; without it `transfer.Prepare` **MUST** answer `WLT-1804`. | E, S | High | WIP |
| `TRF-013` | The module **MUST** store the result, the returned name by reference, the choice of the sender, the time, the quote and the movement as evidence of who bears a loss; these records **MUST NOT** be changed afterwards. | I, S | High | WIP |
| `TRF-015` | If the check gets no answer within `transfer.checkTimeout`, then the module **MUST** follow `transfer.checkOnTimeout`: record `timeout` and warn, or refuse with `WLT-1805`. | F | High | WIP |

### 5.3 Preparing and the kinds of transfer

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-020` | `transfer.Prepare` **MUST** call `movement.Quote` and return the quote unchanged with its `content`, the route, the expected arrival, the name check and the warnings, and pass a limit refusal on with the amount still possible and the time of the reset. The module **MUST NOT** submit, change or approve a movement for a customer. | C, E | High | WIP |
| `TRF-021` | A customer **MUST** be able to switch instant payments to other institutions off and on, each change with `approve+`; where the country pack asks for this choice (`devices.instantOptOut`), the institution **MUST NOT** be able to remove it. While it is off, the module **MUST** offer only the other routes and refuse an instant one with `WLT-1808`. | S, E | High | WIP |
| `TRF-022` | Between wallets and accounts of the same customer the module **MUST** prepare `own_transfer`, and between two currencies `fx_conversion`, without a payee and without a name check. | U, E | Medium | WIP |
| `TRF-023` | For a phone number without a wallet the module **MUST** prepare `claim_transfer` and, when the movement waits for the claim, publish `transfer.claimWaiting` so that an SMS with the amount, the deadline and the way to claim is sent. | E, I | High | WIP |
| `TRF-024` | When a party with a verified phone number whose keyed hash equals that of a waiting claim reaches a level that may receive, the module **MUST** offer the claim, and acceptance **MUST** be `movement.DecideApproval` by that party. | I, S, E | High | WIP |
| `TRF-025` | If a claim is not accepted within `transfer.claimLifetime`, then the money **MUST** return to the sender through expiry of the movement, the fee following the fee rule shown in the quote, and the claim **MUST** become `returned`. | I, F | High | WIP |
| `TRF-026` | If the claim and the expiry, or a claim and a cancellation by the sender, happen at the same time, then exactly one **MUST** take effect; a later attempt **MUST** get `WLT-1807`. | P, F | High | WIP |
| `TRF-027` | To another bank the module **MUST** prepare `instant_out` when the receiver's bank is reachable on the instant network and the amount is within its range, and otherwise `bank_transfer_out` with the date of the next batch shown before approval. | C, E | Medium | WIP |
| `TRF-028` | From an account of the core the module **MUST** prepare `account_transfer` for a linked account that the customer may debit. | C, I | High | WIP |
| `TRF-029` | If the payee is `removed` or `blocked`, or the receiver is one that may not receive, then `transfer.Prepare` **MUST** refuse with `WLT-1806`. | U, S | High | WIP |

### 5.4 Transfers abroad

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-030` | The module **MUST** offer only corridors and methods that `remittance.ListCorridors` reports as open and the institution has enabled; a closed one **MUST** be refused with `WLT-1810`. | C, I | Medium | WIP |
| `TRF-031` | Preparing `remit_out` **MUST** require purpose, relation, source of funds and the full data of sender and receiver that the corridor lists; a missing item **MUST** be refused with `WLT-1811` naming the fields. | U, C, E | High | WIP |
| `TRF-032` | The review sheet **MUST** show the amount sent, every charge, the rate, the margin, the amount received, the arrival and the rule that applies to the rate if the money returns. | E | High | SPEC |
| `TRF-033` | The pick-up code **MUST** be encrypted at rest, shown only to the sender on a secure page after a fresh session check, and **MUST NOT** appear in events, logs or receipts. | S | High | SPEC |
| `TRF-034` | The sender **MUST** be able to cancel until the money is paid out, through `movement.Cancel` before sending and `remittance.CancelRemittance` afterwards; if the partner reports that it was paid out, then the module **MUST** answer `WLT-1812` and keep the movement. | C, E, F | High | WIP |
| `TRF-035` | When the partner returns a transfer, the module **MUST** set `returned` once, and the amount credited **MUST** follow the stored `return_rate_rule`, also when the report arrives twice. | C, P | High | WIP |
| `TRF-036` | If the partner gives no clear answer to a cancellation, then the module **MUST** keep `cancel_requested`, ask with `remittance.GetRemittance` and tell the sender that the outcome is not yet known. | F, C | High | WIP |

### 5.5 Schedules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-040` | A schedule **MUST** be created only with an approval that fixes the source, payee, amount or upper limit, frequency and end; a change of amount, limit or payee **MUST** need a new approval, else `WLT-1820`. The module **MUST** hand it to the engine as a mandate with `movement.PutMandate`, start no run before it is `active`, and end it with `movement.EndMandate` when the schedule ends. | S, I | High | WIP |
| `TRF-041` | The module **MUST** support one future date and repetition daily, weekly, monthly on day 1 to 31 or the last day, and yearly, with an end by date, number or none, and **MUST** return the next `transfer.previewCount` dates. | U, P | Medium | WIP |
| `TRF-042` | A day that a month does not have **MUST** be taken as its last day, without changing the day of later months. | P | Medium | WIP |
| `TRF-043` | On a non-business day of `config.calendar` the run **MUST** be moved before or after as chosen, or kept for `same_day` on an instant route; a run moved across a month end **MUST** keep its `due_date`. | U, P | Medium | WIP |
| `TRF-044` | Run dates **MUST** be dates in the time zone of the institution, started at `transfer.scheduleRunTime`; a local time that does not exist **MUST** run at the next existing time and a repeated one only the first time. | P, F | High | WIP |
| `TRF-045` | For one schedule and due date at most one movement **MUST** complete, also with several tasks, a crash at any step and a change of the clock; each attempt **MUST** use an idempotency key derived from schedule, due date and attempt number stored before submission. | P, F | High | WIP |
| `TRF-046` | Every run **MUST** be a normal movement with the schedule's approval, fresh limits, risk decision and, where `transfer.checkMaxAge` has passed, a fresh name check. A result that is no longer `match` or `not_possible` **MUST** fail the run and pause the schedule. | I, S | High | WIP |
| `TRF-047` | If a run is refused for missing funds, then the module **MUST** try again at the times of `transfer.scheduleRetryTimes` on the same day and then fail it, publish `transfer.scheduleFailed` and keep the next date. | F, E | Medium | WIP |
| `TRF-048` | When `transfer.schedulePauseAfter` runs in a row have failed, the module **MUST** pause the schedule and publish `transfer.schedulePaused`; a completed run **MUST** reset the count. | I | Medium | WIP |
| `TRF-049` | If the outcome of a run is pending or unknown, then the module **MUST NOT** make another attempt for that due date. | F | High | WIP |
| `TRF-050` | The customer **MUST** be able to pause, resume, change and cancel. Cancelling **MUST** stop every run that is not yet submitted; a submitted one **MUST** be answered with `WLT-1821`. Dates that passed while paused **MUST NOT** be made up. | I, E, F | Medium | WIP |

### 5.6 Requests and splits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-060` | A request **MUST** go to a customer or be made as a link, with a fixed or open amount, a note, a due date and an expiry of `transfer.requestLifetime`; it **MUST NOT** ever be paid without the approval of the payer. | E, S | High | WIP |
| `TRF-061` | The payer **MUST** be able to pay, decline or decline and block the sender, and a request **MUST** show a warning when the requester was never paid by or paid the payer. | E | High | WIP |
| `TRF-062` | While one quote for a request is unexpired or its movement is not final, another preparation **MUST** be refused with `WLT-1831`, so that one request is paid once; a final request **MUST** be refused with `WLT-1830`. | P, F | High | WIP |
| `TRF-064` | If a requester creates more requests than `transfer.requestsPerDay`, or more for one receiver than `transfer.requestsPerReceiver`, then the module **MUST** refuse with `WLT-1832`. | S | Medium | WIP |
| `TRF-065` | A requester **MUST** be able to send at most one reminder per day and three in total for a request; more **MUST** be refused with `WLT-1833`. | U, E | Low | WIP |
| `TRF-066` | When `payment_network.RequestPayment` reports a request from the national network, the module **MUST** create one request per network reference and treat it like any other, paid by `instant_out` with that reference. | C, P | Medium | WIP |
| `TRF-067` | A split of a completed payment of the owner or of a new amount **MUST** have 2 to 30 people, equal or individual shares that add up to the total, with the rounding difference on position 1, else `WLT-1834`. | P, U | Medium | WIP |
| `TRF-068` | Each share of another person **MUST** be a money request; the split **MUST** show the state of each, allow reminders under `TRF-065`, and close when all are final or the owner closes it, which cancels open requests. | I, E | Low | WIP |

### 5.7 Sending back, blocking, being found, recalls and notes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-070` | For a received transfer the customer **MUST** be offered one action that prepares a transfer of the received amount back to the sender; it **MUST** be approved like any payment, and the sum sent back **MUST NOT** exceed the amount received, else `WLT-1840`. | P, E | High | WIP |
| `TRF-071` | A blocked sender **MUST NOT** be able to send requests or find the customer, and the answers to the sender **MUST** be those of `TRF-007`. | S | Medium | WIP |
| `TRF-072` | A customer **MUST** be able to choose who may find them by phone number: everyone, only known parties, or nobody; the choice **MUST** apply within 5 s. | I, S | High | WIP |
| `TRF-073` | A recall of a completed transfer **MUST** be possible within `transfer.recallWindow`: inside as a request to the receiver, outside with `payment_network.RequestReturn`; a second open recall for one movement, or one outside the window, **MUST** be refused with `WLT-1841`. | I, C | High | WIP |
| `TRF-074` | The module **MUST** state before a recall is sent that a return is not certain, and **MUST NOT** take or reserve money of a receiver without the receiver's approval, a decision made outside this module, or the rule of the country under `TRF-083`. | S, E | High | WIP |
| `TRF-075` | When a recall is not answered within `transfer.recallAnswerTime`, the module **MUST** set `no_answer`, publish `transfer.recallChanged` and offer a case in support; a later acceptance **MUST** still complete the return. | F, E | Medium | WIP |
| `TRF-076` | A note **MUST** have at most 140 characters, else `WLT-1842`, be stored only through `party.PutNote`, and **MUST NOT** be given to `risk` as text. | U, S | High | WIP |
| `TRF-077` | When a note from a sender who is not known to the receiver holds a link or a phone number, the app **MUST** show it as plain text that cannot be activated, with a warning. | U, E | High | SPEC |
| `TRF-083` | When a network reports a received payment as fraud and asks for the money, the module **MUST** have what is still there held for at most `recalls.holdDays`, tell the customer with the reason, and send back all or a part after the decision. When the hold ends without a decision, the money **MUST** be free again without an act of staff. | F, E | High | SPEC |
| `TRF-084` | Where `networks.fraudRegister` names a register of reported accounts, the receiving account **MUST** be looked up there before the confirmation. A confirmed entry **MUST** stop the payment, a suspected one **MUST** go to the rules of `risk`, and no answer **MUST** count as unknown, never as clean. | E, C, F | High | WIP |
| `TRF-085` | The fields of payer and payee that `transfers.partyData` names for the kind, amount and way of a transfer **MUST** be complete before the confirmation and **MUST** travel with the payment; otherwise the module **MUST** refuse with `WLT-1811` and name them. Town and country **MUST** be fields of their own. | E, C | High | WIP |
| `TRF-086` | If a received payment lacks such a field, then it **MUST** be treated as `transfers.partyDataMissing` says: booked with a question to the sending institution, held until the answer, or returned. An institution that leaves them out again and again **MUST** be named to compliance. | I, C | High | SPEC |

### 5.8 Channels and closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRF-080` | USSD **MUST** offer: send to phone number, wallet number and own accounts, the last five payees, claiming a transfer and confirming a request, with the same name check, confirmations and refusals. | E | Medium | WIP |
| `TRF-081` | If a USSD session ends before approval, then nothing **MUST** be sent; if it ends after submission, then the result **MUST** be sent by message. | F | High | WIP |
| `TRF-082` | As a `ClosureParticipant`, the module **MUST** list as obligations: waiting claim transfers sent, transfers abroad not paid out or returned, and recalls `asked` against the customer. At closing it **MUST** cancel schedules, open requests and splits and remove payees. | I | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `transfer.ResolveReceiver` | `customer`, `merchant`, `business`, `system` | Find a receiver from a number, account, alias or code | `session` |
| `transfer.ListPayees` | `customer`, `business`, `staff` | Payee list, masked | `session`, `permission` |
| `transfer.AddPayee`, `RemovePayee` | `customer`, `business` | Change the list | `session` |
| `transfer.CheckPayee` | `customer`, `business` | Name check | `session` |
| `transfer.Prepare` | `customer`, `agent`, `merchant`, `business`, `system` | Quote of a transfer, request payment, return; for an agent only a claim transfer that the float pays (`AGT-082`) | `session` |
| `transfer.ListCorridors` | `customer` | Corridors, methods and required fields | `session` |
| `transfer.GetRemittance` | `customer`, `staff` | State and pick-up code | `session`, `permission` |
| `transfer.CancelRemittance` | `customer`, `staff` | Ask the partner to cancel | `session`, `permission+reason` |
| `transfer.CreateSchedule`, `ChangeSchedule` | `customer`, `business` | Set up or change | `approve` |
| `transfer.ListSchedules`, `PauseSchedule`, `ResumeSchedule`, `CancelSchedule` | `customer`, `business`, `staff` | Manage; next dates | `session`, `permission+reason` |
| `transfer.CreateRequest`, `ListRequests`, `AnswerRequest`, `RemindRequest`, `CancelRequest` | `customer`, `business` | Money requests | `session` |
| `transfer.CreateSplit`, `CloseSplit` | `customer` | Splits | `session` |
| `transfer.BlockSender`, `UnblockSender`, `SetFindable` | `customer` | Protection | `session` |
| `transfer.SetInstantPayments` | `customer` | Switch instant payments off or on | `approve+` |
| `transfer.RequestRecall` | `customer`, `business`, `system` (`trust`) | Ask for money back; `trust` with the reason `fraud` and the pass of the person who reports | `session` |
| `transfer.AnswerRecall`, `EscalateRecall` | `customer`, `business` | Answer of the receiver; acceptance inside returns a quote for the return. Hand a refused recall to staff | `session` |
| `transfer.ListEvidence` | `staff` | Name checks and choices of a movement | `permission+reason` |
| `transfer.ListRecalls` | `customer`, `business`, `staff` | Recalls of a person or a movement with their state | `session`, `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `transfer.payeeAdded` | A payee was created | Payee ID, party ID, kind, receiver as `risk` knows it: party or account outside |
| `transfer.payeeChecked` | A name check ended | Payee ID, result, check ID |
| `transfer.requestReceived` | A request reached a payer | Request ID, payer ID, origin, amount |
| `transfer.requestAnswered` | Paid, declined, expired or cancelled | Request ID, answer, movement ID, party ID of who asked, absent for a request from the network |
| `transfer.scheduleCreated` | A schedule started | Schedule ID, party ID, next date |
| `transfer.scheduleFailed` | A run failed | Schedule ID, due date, amount, reason code, party ID |
| `transfer.schedulePaused` | The module paused a schedule | Schedule ID, reason code, party ID |
| `transfer.claimWaiting` | A transfer waits for a claim | Movement ID, receiver reference, amount, deadline |
| `transfer.recallChanged` | A recall changed state | Recall ID, movement ID, state, party ID of who asked |
| `transfer.lookupLimitReached` | A look-up limit refused | Party ID, count |

The reason `stopped` of `transfer.scheduleFailed` says that a stop order held the run back; such a run counts as no failure and pauses nothing (`TRS-020`).

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1800` | `RECEIVER_NOT_REACHABLE` | Unknown, hidden or blocking receiver | This number cannot be reached in this way, with the other ways |
| `WLT-1801` | `ACCOUNT_NUMBER_INVALID` | Check digits or bank wrong | The account number is not correct |
| `WLT-1802` | `TOO_MANY_LOOKUPS` | Look-up limit reached | Too many searches. Try again later |
| `WLT-1803` | `CODE_NOT_SUPPORTED` | QR code of another kind or with a web address | This code cannot be used to send money |
| `WLT-1804` | `NAME_CONFIRMATION_NEEDED` | Close match or no match not confirmed | The name does not match, with the question to continue |
| `WLT-1805` | `NAME_CHECK_UNAVAILABLE` | Time-out with setting `stop` | The name cannot be checked now. Nothing was sent |
| `WLT-1806` | `PAYEE_NOT_USABLE` | Removed or blocked | This payee cannot be used |
| `WLT-1807` | `CLAIM_NOT_OPEN` | Claimed, returned or cancelled already | This money is no longer waiting |
| `WLT-1808` | `INSTANT_SWITCHED_OFF` | The customer has switched instant payments off | Instant payments are switched off, with the way to switch them on |
| `WLT-1810` | `CORRIDOR_NOT_AVAILABLE` | Closed or switched off | Sending to this country is not possible now |
| `WLT-1811` | `SENDER_RECEIVER_DATA_MISSING` | Required data absent | The fields are marked |
| `WLT-1812` | `ALREADY_PAID_OUT` | Cancel after payment | The money has already been collected |
| `WLT-1820` | `SCHEDULE_APPROVAL_NEEDED` | Missing approval or outside it | Please approve the schedule again |
| `WLT-1821` | `RUN_ALREADY_SENT` | Cancel after submission | This payment has already been sent; later ones are stopped |
| `WLT-1822` | `SCHEDULE_INVALID` | Past date, bad rule or end before start | The field is marked |
| `WLT-1830` | `REQUEST_NOT_OPEN` | Final request | This request is no longer open |
| `WLT-1831` | `REQUEST_BEING_PAID` | Payment in preparation or running | A payment for this request is already in progress |
| `WLT-1832` | `REQUEST_LIMIT` | Too many requests | No more requests can be sent today |
| `WLT-1833` | `REMINDER_LIMIT` | Reminder too soon or too many | A reminder cannot be sent now |
| `WLT-1834` | `SPLIT_INVALID` | People or sum wrong | The shares must add up to the total |
| `WLT-1840` | `RETURN_EXCEEDS_RECEIVED` | More than received | The largest amount that can be sent back |
| `WLT-1841` | `RECALL_NOT_POSSIBLE` | Too late, not completed or already open | A return can no longer be asked for this payment |
| `WLT-1842` | `NOTE_TOO_LONG` | More than 140 characters | The note is too long |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `transfer.checkMaxAge` | 180 d | 1–730 d | Country, Institution | Four-eyes |
| `transfer.checkTimeout` | 5 s | 1–15 s | Institution | Live |
| `transfer.checkOnTimeout` | `continue_with_warning` | `continue_with_warning`, `stop` | Country, Institution | Four-eyes |
| `transfer.lookupLimit` | 10 per hour, 50 per day | 3–100, 10–500 | Institution | Live |
| `transfer.claimLifetime` | 7 d | 1–30 d | Country, Institution | Four-eyes |
| `transfer.scheduleRunTime` | 06:00 | 00:00–23:59 | Institution | Four-eyes |
| `transfer.scheduleRetryTimes` | 12:00, 18:00 | none to 5 times after the run time | Institution | Live |
| `transfer.schedulePauseAfter` | 3 | 1–10 | Institution | Live |
| `transfer.previewCount` | 6 | 1–24 | Institution | Live |
| `transfer.requestLifetime` | 7 d | 1–30 d | Institution | Live |
| `transfer.requestsPerDay` | 20 | 1–200 | Institution | Live |
| `transfer.requestsPerReceiver` | 3 per day | 1–20 | Institution | Live |
| `transfer.recallWindow` | 30 d | 1–400 d | Country, Institution | Four-eyes |
| `transfer.recallAnswerTime` | 7 d | 1–30 d | Country, Institution | Four-eyes |
| `transfer.remitReturnRate` | `current` | `original`, `current` | Country, Institution | Four-eyes |
| `transfer.findableDefault` | `everyone` | `everyone`, `known`, `nobody` | Country, Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.transfer.view` | Read schedules, requests, transfers abroad and recalls of a customer, masked | `transfer.ListPayees`, `GetRemittance`, `ListSchedules`, `ListRecalls` |
| `wallet.transfer.evidence` | Read name checks and the choices of the sender | `transfer.ListEvidence` |
| `wallet.transfer.manage` | Pause or cancel a schedule, ask a partner to cancel, with a reason | `transfer.PauseSchedule`, `ResumeSchedule`, `CancelSchedule`, `CancelRemittance` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `send` / `home` | Recent and saved payees, ways to send, waiting claims and requests | signed in | No payee yet; claim waiting |
| `send` / `receiver` | Find a receiver | signed in | Not reachable; consent for contacts missing; camera refused |
| `send` / `amount` | Source, amount, note, date | signed in | Balance too low; limit reached |
| `send` / `review` | Name check, charges, rate, arrival, approve | signed in, `approve` | Close match; no match; quote expired; duplicate |
| `send` / `result` | State and receipt | signed in | Pending; held |
| `send` / `abroad` | Corridor, method, receiver, purpose | signed in, feature | Corridor closed |
| `send` / `schedules` | List, create, change, next dates | signed in, `approve` to create | Paused with reason |
| `send` / `requests` | Ask, answer, remind, splits | signed in | Warning for unknown sender |
| `send` / `recall` | Ask for money back and follow | signed in | Refused; no answer |

**`send` / `review`.** From top to bottom: receiver with masked number or account (`MaskedText`, cards); the name check result, green for a match, and for a close match or no match both names and a `ConsentCheckbox` that must be set; amount, charges and total (`MoneyText`); rate and received amount where currencies differ; route and arrival date; warnings; the button that opens the confirmation of the platform. States: quote expired shows the new price before approval; limit reached shows the amount still possible.

**`send` / `receiver`.** `SearchField`; `PhoneInput`; `IbanInput` or account and bank fields; `QrScanner` with torch and reading of a stored picture; contacts after consent; recent and saved payees (`InfiniteList`). Unreachable numbers show the other ways, including the claim transfer.

**`send` / `schedules`.** List with next date, amount and state; a `WizardForm` with `DualCalendarDatePicker`, frequency, end and rule for non-business days; the next dates; pause and cancel; a failed run shows its reason.

**`send` / `requests`.** Tabs for received and sent; each with amount, note shown as plain text, due date and state (`StatusTimeline`); actions pay, decline, block; split editor with people and shares that shows the difference to the total.

**USSD:** as `TRF-080`; menus show the masked name and the check result in one screen before the PIN.

## 12. Portal pages

Payees and schedules of a customer, name-check evidence, transfers abroad and recalls: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `TRF-002/a` | No payee for wallet W | Two adds arrive at once | One payee exists and both answers carry its ID |
| `TRF-007/a` | One number is unknown, another belongs to a customer set to `nobody` | Both are resolved | Both answer `WLT-1800` with the same alternatives |
| `TRF-008/a` | 10 different numbers looked up in an hour | An eleventh is looked up | `WLT-1802` and `transfer.lookupLimitReached` |
| `TRF-012/a` | The network returns `close_match` | The sender prepares ETB 500.00 without confirming | `WLT-1804`; after confirming, a quote; the evidence holds `close_match` and the choice |
| `TRF-015/a` | `transfer.checkOnTimeout` is `stop` and the network does not answer in 5 s | A first payment is prepared | `WLT-1805`, no quote and no movement |
| `TRF-021/a` | A customer in Nigeria switches instant payments off | NGN 10,000 to another bank is prepared | The next batch is offered with its date; the instant route answers `WLT-1808` |
| `TRF-025/a` | A claim transfer of ETB 300.00 with fee ETB 5.00 returned with fee | Day 7 passes | The movement is `expired`, ETB 305.00 is free again, claim `returned` |
| `TRF-026/a` | A claim in its last second | The claimant accepts while expiry runs | Exactly one succeeds; the other path gets `WLT-1807` or does nothing |
| `TRF-035/a` | A transfer abroad with `return_rate_rule` `original` | The partner reports the return twice | One credit of the original amount; state `returned` |
| `TRF-042/a` | A monthly schedule on day 31 | Run dates for January to March 2027 are listed | 31 January, 28 February, 31 March |
| `TRF-045/a` | A task submits the run of 1 April and dies before storing the answer | Another task takes over | The same key is used; one movement exists |
| `TRF-047/a` | Balance ETB 10.00, run of ETB 100.00 | 06:00, 12:00 and 18:00 are refused | Run `failed`, one `transfer.scheduleFailed`, next month kept |
| `TRF-048/a` | Two failed runs in a row | The third fails | Schedule `paused`, `transfer.schedulePaused` |
| `TRF-050/a` | A run is `submitted` | The customer cancels the schedule | `WLT-1821` for this run, state `cancelled`, no later run |
| `TRF-062/a` | An open request for ETB 80.00 and a payer with two phones | Both prepare payment at once | One quote; the other gets `WLT-1831` |
| `TRF-067/a` | A total of 100.00 and three people, equal | The split is created | 33.34, 33.33, 33.33 |
| `TRF-070/a` | ETB 200.00 received and ETB 150.00 already sent back | ETB 100.00 is prepared | `WLT-1840` with 50.00 possible |
| `TRF-073/a` | A recall `asked` on a movement | A second recall is requested | `WLT-1841` |
| `TRF-075/a` | A recall to another bank, unanswered for 7 d | The deadline passes and an acceptance arrives on day 9 | `no_answer`, then `accepted` with the money credited once |
| `TRF-085/a` | A transfer abroad; the pack asks for the town of the payee | The customer leaves it empty | `WLT-1811` names `payee.town`; nothing is prepared |
| `TRF-086/a` | A payment of XUS 700.00 arrives without the name of the payer; the pack says `hold` | It is received | The receiver cannot use it; the question goes to the sending institution |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A rule of `transfers.partyData` has the form `way:amount:item+item`. The way is `cross_border`, `domestic`, `any` or a movement type; the amount is `any` or the smallest amount in minor units of the main currency, and an amount in another currency always counts as above it. A rule that cannot be read stops the module | `TRF-085`; the pack names no form for the amount; a payment must not leave because of a slip of the pack | [Country pack](../countries/README.md) §6 |
| To a bank, account and name of the payee are known, and nothing else of the payee is asked for: another item that the pack names for such a payment is refused with `WLT-1811`. A schedule whose data became incomplete pauses with the reason `data_missing` | `TRF-085`; `transfer.Prepare` has fields for more only abroad | Add the fields to the operation |
| A look-up counts for every typed value: phone, wallet number, account number and code; the same value within an hour counts once | A guess through any of them tells who holds it | `transfer.lookupLimit` |
| Who acts for a company or a shop needs a right of the tables of `business` §10.2 or `merchants` §10.2 that names the operation; then `party.CheckRight` is asked for `view` where the operation only reads, `operate` where a right to create or sell opens it, `manage` otherwise. For a child it is `view` or `operate`. Its refusal is passed on unchanged, and no answer refuses | The tables say who; the relation says for whom, at every call | The tables of rights |
| Schedules of a company or a child are listed, paused, resumed and cancelled, but not created or changed (`WLT-0013`) | A standing order of a company is an order of `business` with approvers (`BUS-023`), and no approval of a guardian names a child | `BUS-023` |
| Blocking, being found, instant payments, splits and transfers abroad are the customer's own; whoever acts for another is refused | Their operations name the customer alone | §6 |
| A name check with no name to compare is `no_match`; the right name is shown for `close_match` only | A missing name must never count as a yes | — |
| A saved payee whose phone number went to another person is refused with `WLT-1806` and its check is void | The customer chose a person, not a number | — |
| No answer to a repeated name check keeps an earlier `close_match` or `no_match` of the same details | Silence must not remove a warning | — |
| Sending money back is a new transfer approved by the receiver, not a reversal | No money leaves a wallet without its owner or a decision | Specify a new movement definition |
| A hidden customer and an unknown number give the same answer, and a claim transfer may be made to either | The answer must not reveal who is a customer | — |
| The rate of a transfer abroad is that of the movement quote; the partner's quote gives availability, fields and arrival | One place calculates rates (`PRL-020`) | Change `pricing-limits` to take partner rates |
| The default on a name-check time-out is to continue with a warning | A network outage would otherwise stop all first payments | `transfer.checkOnTimeout` |
| A request and a share of another person go only to a saved payee; a typed phone or alias is refused | A refused request would undo the count of a look-up, and requests must not find or flood people | Count look-ups of requests apart |
| Paying a request checks no typed name: a standing mismatch refuses, otherwise the check is `not_possible` | The payer typed no name; the warning of an unknown requester stands | Ask the payer for the name |
| A declined, cancelled or expired request is told by no event, and a quote that ran out is held again only after `movement` told nothing about it | A late movement must not be paid twice | — |
| A payment movement is split once | Its amount must not be asked for twice | Sum of splits up to the amount |
| A payment is recalled once, ever; after a refusal or no answer it is only handed to staff (state `case`) | A second recall would press the receiver again for the same money | Allow a new recall after a refusal |
| A recall is `accepted` only when the approved return has completed; it cannot be refused while that return can still arrive | The state must not say that money went back when it did not | — |
| Returns and recalls exist only for a completed payment to a customer that this module prepared; others are not found, and `system` (`trust`) and staff are refused | Nothing else can be checked against what was received | Ports to `movement`, `trust` and permissions |
| A run is paid on its run date only; a date that passed, also for an outage, is skipped and told as `missed` | Money must not leave days later than the customer expects, nor several payments at once | Allow a catch-up time as a setting |
| A schedule needs a payee whose current name check is `match` or `not_possible`; later runs pause on every other result, `timeout` included | No confirmation field exists for a schedule | Add `accepted_check_id` to `CreateSchedule` |
| A schedule may pay a saved account at a bank: the approval names the account, every run goes to that account alone, by the instant network where it is offered, fits the amount and is switched on, else with the next batch. Persons abroad get no schedule | The person has confirmed payee, highest amount, rhythm and end; the engine holds them as a mandate | A confirmation of each payment to a bank |
| `same_day` needs an instant route when the schedule is made or changed; if a run on a closed day has none any more, the schedule pauses with the reason `not_instant` | A day may only be kept where money arrives on it (`TRF-043`) | Send with the next batch |
| A task holds a run for a lease of 30 s to 1 h before another may take it over | Two tasks must not work on one attempt | A setting of the module |
| Schedules keep dates, not instants | Daylight-saving changes and calendars then cannot create or lose a run | — |
| Changing the frequency or end of a schedule needs a new approval as well | The approval fixes them | — |
| A return names only the payment; a named receiver or route is refused, and it goes into the sender's wallet that receives now, in the currency of the payment | Nobody has to name whom the payment already names | — |
| `movement`'s mandate names no source: the schedule binds it to the mandate and never changes it; payee, limit, rhythm and end that `movement` holds must be those sent | What the approval content cannot name is still fixed | Add a source row to the act `mandate` |
| A claim is offered only to who holds the number now; the sender, a blocked sender and a stranger get `WLT-0004`; the offer shows nothing of the sender; a claim transfer starts from a wallet | An offer or a refusal must not tell who sent what to whom | — |
| A transfer abroad has no payee and no name check; the data of the receiver stands in the vault; no pick-up code leaves the module | No check exists abroad, and a fresh session cannot be told here | Name how the module learns that a session is fresh |
| A closed party gets no new payee, schedule, request or split; a request with a payment in progress stays until it is decided | A late payment must still be counted | — |
| A link cannot be declined or reminded; its code is 256 bits and only its keyed hash is stored; a blocked holder is answered like a wrong code | One holder must not end the link of others | — |
| Requests of the network for one payer are capped at `transfer.requestsPerDay` in a day | The network must not be a way to flood | A setting of its own |
| `movement` has no event of a new movement: the first event of a movement that carries an own quote connects the two; failed, refused, cancelled and expired end what waited | The evidence needs the movement; no event type is invented | Add the event to `movement` |
| The refusal `WLT-1811` names every missing item at once by the names of `transfers.partyData`, such as `payee.town`; an item that only the partner knows is named `fields`. Items of the sender (`payer.…`) come from the verified data of the party and are neither asked for nor taken from the request | W-0027 no. 14: names of the register, never free text; a sender who types who they are could send in the name of another | — |
| The answer `WLT-1800` names the other ways from the features of the institution (`config.features`): `wallet_number`, `bank_account`, `code`, `claim_transfer`. They depend on nothing about the number asked for. An answer about a request or a split names none | The features say what the institution offers; an answer that knows the person would tell of them | — |
| The credit of a returned transfer is asked of `movement` once per original movement; at `current` the amount that `movement` books is taken when it is positive and in the currency sent | Only `movement` books money and states rates | — |
| A request of the network is paid only by `instant_out` from a wallet to the very account that it named, with its reference; where instant payments are off or the bank or amount do not allow them, it is refused | No other rail carries the reference | — |
| A recall outside the institution is for `instant_out` and `bank_transfer_out`; it is stored, then asked of `payment_network` until it takes it; with no answer it lapses like any recall | The network reports no answer to this module yet | Add the report of the network |
| `TRF-084`: an account that the register only suspects stops the payment like a confirmed one until `risk` takes the fact, and a register that gives no answer is told to the payer as the warning `account_not_looked_up`. It is asked once for each prepared payment and again before each run of a standing order; a run without an answer is tried again | Unknown is never clean; a look-up can cost money | The fact in `risk.Decide` |
| The list of banks of `payment_network` is kept for 10 minutes. A bank that is not open there is not offered. Check digits are checked for international account numbers only, because no country pack states a rule for its own; a receive code is not read, because no document names the institution as a code does | `TRF-006`; a guess would send money to nobody | A rule in the country pack |
| A receiver is found by the number of a wallet through `wallet.List`, which only a module may ask by number | A person could try numbers | — |
