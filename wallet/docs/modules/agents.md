# Agents (`AGT`)

The agent network: businesses and persons under contract who take and give cash, keep a float with the institution, help customers without a smartphone and earn commission. The module keeps agents, super-agents, outlets, assistants, the cash book, hand-overs of cash, rebalancing, commission records and the finder of outlets. Money moves only through `movement`; limits, fees and commission amounts come from pricing.

| | |
|---|---|
| Module | `agents` · prefix `AGT` · risk High |
| Depends on | `movement`, `wallets`, `parties`, `identity` (payer codes for actions without money), `onboarding`, `risk`, `settlement`, `messages`, `connectors` (through `movement`), `configuration` |
| Used by | `operations`, `reporting`, `support`, customers through the plugins `starter` and `home` |
| Package and schema | `wallet/backend/modules/agents`, package `agent`, schema `agent` in `core` |
| Errors | `WLT-2050` to `WLT-2099` |

## 1. Scope

**In:** application after identification, suitability, visits, contract, security deposit, training, devices and place of outlets, float and rebalancing, cash-in, cash-out, assisted services, assistants and shifts, cash book, commission statements and payout, receipts, outlet codes, finder, supervision, suspension and termination.
**Out:** identification of persons and businesses (`onboarding`), sign-in, PIN and payer codes (`identity`), relations and rights (`parties`), fees, commission rules and limits (pricing), journals and movement states (`movement`, `ledger`), float loans (`lending`), bills and airtime (`payments`), cards (`cards`), complaints and disputes as cases (`support`), emergency stop (`trust`), agent banking reports (`reporting`).

## 2. Data

Parties are referred to by `pty_` ID only. No field of this schema holds a name, phone number or identity number.

### 2.1 `agent`

| Field | Type | Notes |
|---|---|---|
| `id` | `pty_` ID | The person or business under contract |
| `application_id` | `app_` ID | Application of kind `agent` in `onboarding` |
| `class` | code | Agent class (§2.2) |
| `super_agent_id` | `pty_` ID or empty | Relation `super_agent_of` |
| `state`, `reason` | §3.1 | |
| `exclusive` | boolean | Copied from the country pack at approval |
| `contract` | document reference, version, accepted at, approved by two staff IDs | |
| `deposit_wallet_id`, `deposit_required` | `wal_` ID, `Money` | Empty where no deposit is required |
| `training_passed_at`, `training_due_at` | instants | |
| `commission_plan_payout` | `instant`, `daily`, `monthly` | From the class |
| `payout_account_ref` | `xac_` reference | External bank account for withdrawals, stored in the vault |
| `etag` | integer | |

### 2.2 `agent_class` (configuration document)

| Field | Type | Notes |
|---|---|---|
| `code` | text | |
| `services` | set | `cash_in`, `cash_out`, `registration`, `bills`, `airtime`, `claim_transfer`, `card_handout`, `balance_print`, `rebalance_provider` |
| `limit_profile`, `commission_plan` | codes | Referred to by pricing conditions |
| `mobile`, `area` | boolean, polygon | `area` only for mobile classes |
| `deposit` | `Money` or empty | |
| `payout` | `instant`, `daily`, `monthly` | |
| `max_outlets`, `max_assistants` | integers | |

### 2.3 `outlet`

| Field | Type | Notes |
|---|---|---|
| `id` | `agt_` ID | |
| `agent_id` | `pty_` ID | |
| `number` | 6 to 8 digits with a check digit | Typed by customers; unique in the institution, never reused |
| `public_name` | text | Checked by staff; a trading name, not a person's name |
| `address_text`, `location` | text, Location | Address of the business premises |
| `services` | set | Subset of the class |
| `hours` | list per weekday, exceptions | |
| `accessible`, `languages` | boolean, BCP 47 list | |
| `ussd_phone_ref` | reference | Number of the outlet, resolved through `parties` |
| `state`, `reason`, `state_until` | §3.2 | |
| `cash_class` | `yes`, `limited`, `no` | §5.11 |
| `reported_closed_at` | instant or empty | |

### 2.4 `outlet_device`

| Field | Type | Notes |
|---|---|---|
| `device_id` | `dev_` ID | |
| `outlet_id`, `bound_by`, `bound_at`, `unbound_at` | | One device is bound to one outlet at a time |

### 2.5 `assistant`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `outlet_id` | IDs | Relation `assistant_of` |
| `rights` | set | `cash`, `assist`, `float`, `view`, `manage` |
| `limit_per_service`, `limit_per_day` | `Money` | Not above the outlet's limits |
| `working_hours` | list per weekday | |
| `active` | boolean | |

### 2.6 `shift` and `cash_entry`

| Field | Type | Notes |
|---|---|---|
| `shift.id`, `outlet_id`, `party_id` | | |
| `opened_at`, `opening_count` | instant, `Money` per currency | |
| `closed_at`, `closing_count`, `expected`, `difference` | | |
| `difference_note_ref` | `nte_` reference | |
| `cash_entry.kind` | `service_in`, `service_out`, `float_in`, `float_out`, `bank_deposit`, `bank_withdrawal`, `owner_add`, `owner_take`, `correction` | |
| `cash_entry.amount`, `movement_id`, `shift_id`, `at` | | Entries are never changed; a correction is a new entry |

### 2.7 `cash_service`

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | |
| `movement_id`, `outlet_id`, `actor_party_id`, `customer_party_id` | IDs | |
| `kind` | `cash_in`, `cash_out`, `bill`, `airtime`, `claim_transfer` | |
| `amount`, `fee`, `commission` | `Money` | |
| `payer_ref` | `xac_` reference or empty | A person who pays in and is not the customer |
| `location` | Location | Of the outlet device at the request |
| `handover` | §3.3 | |
| `handover_due_at`, `handed_over_at` | instants | |

### 2.8 `rebalance_request`

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | |
| `outlet_id`, `kind` | ID, `need_float`, `excess_cash`, `need_cash` | |
| `amount`, `needed_by` | `Money`, instant | |
| `helper_id` | `pty_` or `agt_` or empty | |
| `state` | §3.4 | |
| `movement_id` | `mov_` or empty | |
| `requester_confirmed_at`, `helper_confirmed_at` | instants | |

### 2.9 Other entities

| Entity | Fields | Notes |
|---|---|---|
| `visit` | outlet, planned date, staff ID, kind (`approval`, `routine`, `complaint`, `move`), result, photograph references, location, note reference | Photographs in the object store of documents |
| `training_attempt` | agent or assistant party, course version, score, passed, at | |
| `outlet_code` | `qrc_` ID, outlet, issued at, voided at | |
| `commission_item` | movement or application, outlet, receiver party, gross, tax, net, state `accrued`, `paid`, `clawed_back`, payout movement | |
| `float_history` | outlet or agent, business date, hour, net flow | Used for the warning and the prediction |
| `deposit_preference` | party ID, `strangers_allowed` | Default true |
| `outlet_report` | outlet, reporting party or anonymous device key, reason code, at | |
| `receipt` | movement, outlet number, code, printed count | |

## 3. States

### 3.1 Agent

```mermaid
stateDiagram-v2
  [*] --> applied
  applied --> checking
  checking --> approved
  checking --> terminated
  approved --> training
  training --> active
  active --> suspended
  suspended --> active
  approved --> terminating
  training --> terminating
  active --> terminating
  suspended --> terminating
  terminating --> terminated
  terminated --> [*]
```

`terminated` is final.

| From | To | When |
|---|---|---|
| — | `applied` | `agent.Apply` for an application of kind `agent` |
| `applied` | `checking` | `onboarding.completed` for the application |
| `applied`, `checking` | `terminated` | `onboarding.refused`, `onboarding.expired`, or staff refuse with a reason |
| `checking` | `approved` | Suitability passed, visit recorded, contract accepted and approved |
| `approved` | `training` | The deposit, if required, has arrived |
| `training` | `active` | Test passed and at least one outlet has a bound device and an open float |
| `active` | `suspended` | Staff, a `risk` case, lapsed training, or lost right |
| `suspended` | `active` | Two members of staff lift the suspension after the reason has ended |
| `approved`, `training`, `active`, `suspended` | `terminating` | Notice by the agent or a decision of staff |
| `terminating` | `terminated` | All amounts are settled and paid out |

### 3.2 Outlet

```mermaid
stateDiagram-v2
  [*] --> setup
  setup --> open
  open --> paused
  paused --> open
  open --> closed_temporarily
  paused --> closed_temporarily
  closed_temporarily --> open
  setup --> suspended
  open --> suspended
  paused --> suspended
  closed_temporarily --> suspended
  suspended --> open
  setup --> closed
  open --> closed
  paused --> closed
  closed_temporarily --> closed
  suspended --> closed
  closed --> [*]
```

`closed` is final.

| From | To | When |
|---|---|---|
| — | `setup` | `agent.AddOutlet` |
| `setup` | `open` | Agent `active`, device bound, code issued, place visited |
| `open` | `paused` | Agent or assistant pauses, for at most `agent.pauseMax` |
| `paused` | `open` | Resumed, or the pause ends |
| `open`, `paused` | `closed_temporarily` | Agent announces a closure with an end date |
| `closed_temporarily` | `open` | End date reached or agent reopens |
| any but `closed` | `suspended` | Staff, supervision, or suspension of the agent |
| `suspended` | `open` | Two members of staff lift it and the agent is `active` |
| any but `closed` | `closed` | Agent or staff close it, or the agent is `terminating` |

### 3.3 Hand-over of cash

```mermaid
stateDiagram-v2
  [*] --> not_due
  not_due --> awaiting
  awaiting --> handed_over
  awaiting --> disputed
  awaiting --> unconfirmed
  unconfirmed --> handed_over
  unconfirmed --> disputed
  handed_over --> [*]
  disputed --> resolved
  resolved --> [*]
```

`handed_over` and `resolved` are final.

| From | To | When |
|---|---|---|
| — | `not_due` | A cash-out is prepared |
| `not_due` | `awaiting` | `movement.completed` |
| `awaiting` | `handed_over` | The actor of the outlet confirms |
| `awaiting` | `disputed` | The customer reports that no cash was received |
| `awaiting` | `unconfirmed` | No confirmation after `agent.handoverTimeout` |
| `unconfirmed` | `handed_over` | Agent confirms and the customer does not object, or the customer answers that the cash was received |
| `unconfirmed` | `disputed` | The customer answers that no cash was received |
| `disputed` | `resolved` | Staff decide |

### 3.4 Rebalancing request

```mermaid
stateDiagram-v2
  [*] --> open
  open --> accepted
  accepted --> open
  accepted --> on_the_way
  accepted --> done
  on_the_way --> done
  open --> cancelled
  accepted --> cancelled
  open --> expired
  accepted --> expired
  on_the_way --> cancelled
  done --> [*]
  cancelled --> [*]
  expired --> [*]
```

`done`, `cancelled` and `expired` are final.

| From | To | When |
|---|---|---|
| — | `open` | `agent.RequestFloat` |
| `open` | `accepted` | One helper accepts |
| `accepted` | `open` | The helper withdraws |
| `accepted` | `on_the_way` | The helper or courier says so |
| `accepted`, `on_the_way` | `done` | The float movement completed and both confirmed |
| `open`, `accepted` | `cancelled` | The requester cancels |
| `on_the_way` | `cancelled` | Both agree to cancel and no money has moved |
| `open`, `accepted` | `expired` | `needed_by` or `agent.rebalanceLifetime` is reached |

## 4. How it works

```mermaid
sequenceDiagram
  participant A as Outlet device
  participant M as agents
  participant E as movement
  participant C as Customer
  A->>M: PrepareCashOut(number of customer, amount, location)
  M->>E: Quote(cash_out, outlet)
  E-->>M: quote with content
  C->>E: Submit with approval on own phone
  E-->>M: movement.completed
  M-->>A: paid request, sound
  A->>M: ConfirmHandover
```

The customer confirms in one of two ways:

| Way | Confirmation of the customer | Confirmation of the agent before the payment |
|---|---|---|
| Own phone, app or USSD | The exact amount, charges and outlet | None. The outlet learns the result |
| Payer code | A ceiling, made with `identity.CreatePayerCode` | The exact amount, with finger, face or PIN of the actor, with the act `cash_hand_over`. `movement.Submit` carries code and evidence |

In both ways the outlet device checks the permit of the guard before it shows "Hand over the cash" (`MOV-115`). An outlet on USSD gives the cash only when an SMS under the sender name for cash shows amount and reference of its page ([guard](guard.md) §4.6).

A cash service has two halves: the movement of money, which `movement` owns, and the passing of cash across the counter, which this module records. Cash is given only after the first half is `completed`. The structure is institution, optional super-agent, agent, outlet, assistants. A right comes from a relation held in `parties` and is checked at every action.

## 5. Requirements

### 5.1 Application and activation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-001` | When `agent.Apply` names an application of kind `agent`, the module **MUST** create one agent record in `applied` with class, wished outlets and payout account, and set `checking` on `onboarding.completed`. | I, E | High | WIP |
| `AGT-002` | If the party already has an agent record that is not `terminated`, or the country pack allows one institution only and the applicant declares or is found to serve another, then the module **MUST** refuse with `WLT-2050`. | I, S | High | WIP |
| `AGT-003` | Before approval the module **MUST** hold a suitability record with every check of the class, a `risk.Screen` result without an open hit, a recorded visit with photographs and coordinates, and the accepted contract; if one is missing, approval **MUST** be refused with `WLT-2051`. The contract **MUST** be accepted by the applicant with approval and approved by a second member of staff who did not prepare the application. | U, I, S, E | High | WIP |
| `AGT-005` | Where the class requires a security deposit, the module **MUST** open a wallet for it with `wallet.Open`, restrict it against debit with `wallet.SetRestriction`, and set `training` only when the balance reaches the required amount. | I | High | WIP |
| `AGT-006` | The module **MUST** offer the course in the languages of the institution and record each attempt; a test is passed at `agent.passMark` or above, and after `agent.testAttempts` failures the next attempt **MUST** wait `agent.testWait`. If training is older than `agent.trainingValidity`, then the module **MUST** remind `agent.trainingReminder` before, and after the due date refuse cash services with `WLT-2052` until the test is passed again. | U, E, F | Medium | WIP |
| `AGT-008` | The module **MUST** set `active` only when the test is passed, one outlet has a bound device and its float wallet of kind `agent_float` was opened with `wallet.Open`, and **MUST** then publish `agent.registered`. | I | High | WIP |
| `AGT-009` | If no step of the applicant arrives within `agent.activationDeadline` after `approved`, then the module **MUST** move the agent to `terminating` with the reason `not_activated` and return any deposit. | F, I | Medium | WIP |

### 5.2 Structure and rights

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-011` | The module **MUST** create the relations `operates_outlet`, `assistant_of` and `super_agent_of` with `party.AddRelation` and end them with `party.EndRelation`. At every operation made for an outlet or agent the module **MUST** call `party.CheckRight` with the needed right; a refusal ends the operation and nothing is stored. | S, I | High | WIP |
| `AGT-012` | A super-agent **MUST** see the float level class, state, outlet and daily totals of its own agents and **MUST NOT** see their customers, movements of single customers or personal data. | S | High | WIP |
| `AGT-013` | The class **MUST** decide the services, limit profile, commission plan, deposit and payout rhythm; a change of class by staff takes effect on the next request and is shown to the agent `agent.classNotice` before it narrows services. | U, I | Medium | WIP |

### 5.3 Devices and place

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-020` | A money service from the app **MUST** be accepted only from a device bound to the outlet by the agent with approval; otherwise the module **MUST** refuse with `WLT-2053`. | S, E | High | WIP |
| `AGT-021` | Every money service **MUST** carry the location of the device with accuracy and time of measurement; if the distance to the outlet exceeds `agent.maxDistance` plus the reported accuracy, then the module **MUST** refuse with `WLT-2054`. | U, P, S | High | WIP |
| `AGT-022` | If the location is older than `agent.maxLocationAge`, its accuracy is above `agent.maxAccuracy`, it is absent, or the platform reports a simulated source, then the module **MUST** refuse with `WLT-2055` and say how to correct it. | U, S | High | WIP |
| `AGT-023` | For a mobile class, the module **MUST** replace the distance check with a check that the location lies inside the area of the class, and otherwise refuse with `WLT-2054`. | U | High | WIP |
| `AGT-024` | When the agent asks to move an outlet, the outlet **MUST** keep its old place until staff decide with a visit or evidence; on approval the module **MUST** publish `agent.outletMoved`. Services at the new place before that **MUST** be refused. | I, E | High | WIP |
| `AGT-025` | Where `agent.ussdCashServices` is allowed, a money service on USSD **MUST** be accepted only from the registered number of the outlet after the PIN check, under the limits of the channel `ussd`; no distance check is made. | S, E | High | WIP |
| `AGT-026` | When a device is removed, `identity.deviceRemoved` arrives, or staff unbind it, the module **MUST** refuse services from it at once and close its open shift as `unconfirmed` for counting. | I, F | High | WIP |

### 5.4 Float

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-030` | `agent.GetFloat` **MUST** return the balance of the float wallet from `wallet.GetBalance`, with the time it holds, the warning threshold and the prediction; a stale value **MUST** be marked. The prediction **MUST** show the time of day at which the float is expected to be empty, from the average flow of the remaining hours of the same weekday, or say that it will last the day. | I, U | Medium | WIP |
| `AGT-031` | The warning threshold **MUST** be the average daily net float spent over the last `agent.floatHistoryDays` days times `agent.floatLowDays`, and at least `agent.floatLowMinimum`; with less than 7 days of history the minimum applies. When the balance falls below the threshold, the module **MUST** publish `agent.floatLow` once, and again only after the balance has risen above the threshold by `agent.floatRearm` and fallen again. | U, P, I | Medium | WIP |
| `AGT-035` | `agent.PrepareFloatWithdrawal` **MUST** quote `float_withdrawal` only to the verified payout account of the agent, and only for the owner or an assistant with `manage`. | S, I | High | WIP |
| `AGT-036` | The module **MUST** offer the ways to add float: a bank transfer to the float reference (`float_topup`), a transfer from the super-agent or another agent (`float_transfer`), and a link to float loans where the institution offers them. If the float does not cover amount, fee and tax, then the module **MUST** refuse the preparation with `WLT-2056` and offer a rebalancing request; no negative float **MUST** ever arise. | P, I, E | High | WIP |

### 5.5 Rebalancing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-040` | When an outlet asks with `agent.RequestFloat`, the module **MUST** publish `agent.rebalanceRequested` and show it to the super-agent and to outlets within `agent.rebalanceRadius` whose class may provide, without customer data or balances. | I, S | Medium | WIP |
| `AGT-041` | If two helpers accept at the same time, then exactly one **MUST** win and the other receives `WLT-2057`. An outlet **MUST** have at most `agent.rebalanceOpenMax` open requests. If a request reaches its expiry or its requester is suspended, then the module **MUST** end it as `expired` or `cancelled`, tell the helper, and move no money. A movement already completed **MUST** keep the request out of these states. | P, I, F | Medium | WIP |
| `AGT-042` | The holder of the float **MUST** send it with `agent.PrepareFloatTransfer` and approval; for `need_float` and `excess_cash` this is the helper after receiving the cash, for `need_cash` the requester after receiving it. The request becomes `done` only when the movement completed and both parties confirmed the cash. | E, I | High | WIP |
| `AGT-043` | If the cash is confirmed by one side and no completed movement and second confirmation follow within `agent.handoverTimeout`, then the module **MUST** ask both and send an item to the queue `agent_review` after `agent.handoverAnswerLimit`. | F, I | High | WIP |

### 5.6 Cash-in

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-050` | `agent.PrepareCashIn` **MUST** accept a phone number or the scanned receive code of a customer and return the masked name, which the actor confirms with the customer before the amount is approved. | E, S | High | WIP |
| `AGT-051` | If the number has no wallet that can receive, or the wallet is closed or blocked, then the module **MUST** answer with `WLT-2058` with the same text and duration for every cause, and count the look-up; above `agent.lookupsPerHour` it refuses with `WLT-0009`. | S | High | WIP |
| `AGT-052` | Where the person paying in is not the customer and the amount is at or above `agent.payerIdThreshold`, the module **MUST** require name, identity document type and number, store them with `party.PutExternalAccount`, and keep only the reference. | U, S | High | WIP |
| `AGT-053` | If the customer has switched off deposits by others with `agent.SetStrangerDeposits` and the payer is not the customer, then the module **MUST** refuse with `WLT-2059`. | E | Medium | WIP |
| `AGT-054` | The cash-in **MUST** be one `cash_in` movement from the float to the wallet, quoted by `movement.Quote` and submitted with the actor's own approval after the actor confirms that the cash was counted. | E, I | High | WIP |
| `AGT-055` | When the cash-in completes, the module **MUST** send the customer with `message.Send` the amount, the fee, the outlet number and public name and the reference. | E | High | WIP |
| `AGT-056` | If an actor deposits into a wallet of the actor, or an agent into its own wallet, above `agent.selfDealingLimit`, then the module **MUST** refuse with `WLT-2060` and report it with `risk.OpenCase`. | S, I | High | WIP |
| `AGT-123` | A cash-in or cash-out whose amount is no multiple of `money.cashStep` of the currency **MUST** be refused with `WLT-2069`, which names the next smaller and the next larger amount. | U, E | Medium | WIP |

### 5.7 Cash-out

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-060` | A customer with the app **MUST** be able to scan the outlet code or enter the outlet number, state the amount, see fee and total, and approve on the own phone; the outlet device **MUST** then show the completed request with sound within 2 s. | E, L | High | WIP |
| `AGT-061` | For a customer without a smartphone, the actor **MUST** enter the phone number, the amount and the one-time payer code that the customer made with `identity.CreatePayerCode`; the code is the customer's approval up to its ceiling and is used once. Because the code does not name the amount, the actor **MUST** confirm the exact amount with the own approval. The module **MUST NOT** offer any field, page or message that asks a customer to type a PIN on a device of an outlet. | E, S, R | High | WIP |
| `AGT-064` | Where the amount is at or above `agent.cashOutIdThreshold`, the module **MUST** require the actor to confirm that an identity document was compared, before cash may be confirmed. Until the movement is `completed`, the screen of the outlet **MUST** show that no cash may be given; `agent.ConfirmHandover` in any other state **MUST** be refused with `WLT-2061`. | E, S | High | WIP |
| `AGT-065` | While the hand-over is `awaiting` or `unconfirmed`, the customer **MUST** be able to report that no cash was received; the hand-over becomes `disputed`, an item goes to `agent_review`, and the outlet sees the report. | E, I | High | WIP |
| `AGT-066` | If no confirmation arrives within `agent.handoverTimeout`, then the module **MUST** set `unconfirmed` and ask both sides; with no answer within `agent.handoverAnswerLimit` it **MUST** send an item to `agent_review` and publish `agent.cashHandoverQuestioned`. | F, E | High | WIP |
| `AGT-067` | A dispute **MUST** be decided with `agent.DecideHandOver` by two staff on evidence of location, times, shift counts, code use and messages. The decision **MUST NOT** move money itself; money goes back only by `movement.Reverse` with two people. The agent and an assistant **MUST NOT** reverse a movement. | S, I | High | WIP |
| `AGT-068` | If a cash service is refused or fails, then nothing **MUST** remain reserved for it, the customer and the outlet **MUST** be told the reason at once, and no cash record or commission arises. | F, I | High | WIP |

### 5.8 Fees, commission and limits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-070` | Before approval the actor **MUST** see fee, tax and commission of the service, and the customer **MUST** see fee and total but not the commission. | E, S | High | WIP |
| `AGT-071` | The module **MUST** pass outlet, agent, actor and customer in every quote so that pricing applies limits per movement, customer, outlet, agent, day and week; splitting to earn commission is handled by `PRL-013`. | I, C | High | WIP |
| `AGT-072` | The module **MUST** keep one commission item per movement and receiver from `movement.completed`, and totals per movement, day and month that equal the ledger account `2110` for the agent. If a movement is reversed, then the module **MUST** follow the plan's clawback: mark the item `clawed_back` and set any amount already paid against later items. | P, I | High | WIP |
| `AGT-073` | Where the rhythm is `instant`, `daily` or `monthly`, the module **MUST** pay the accrued commission with one `commission_payout` to the float per period, publish `agent.commissionPaid`, and never pay an item twice. | I, F, P | High | WIP |
| `AGT-075` | The statement **MUST** list per period each item with gross, tax withheld, net and payout reference, and be a signed PDF made in the part `worker` and shown through `message.GetDocument`. | I | Medium | WIP |

### 5.9 Assisted services

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-080` | Registration at an outlet **MUST** use `onboarding.StartAssisted`; the module **MUST** book registration commission with one `commission_credit` per application and only after `onboarding.firstUsed`, and not for a customer registered by the same actor's own numbers. | I, P, S | High | WIP |
| `AGT-081` | For bills and airtime paid in cash the outlet page **MUST** call the payment operations with the float as source, and the customer **MUST** receive a receipt with the outlet number. The outlet page **MUST** let the actor start an emergency stop for a customer through `trust.SetEmergencyStop`, under the proof rules of that operation, and show help texts for USSD. | E | High | WIP |
| `AGT-082` | A transfer for a sender without a wallet **MUST** be either a cash-in to the receiver's wallet or, for a receiver without one, a `claim_transfer` from the float; the sender **MUST** always be recorded as in `AGT-052`. | E, S | High | WIP |
| `AGT-083` | A card hand-out **MUST** record the envelope number and the customer's payer code and publish `agent.cardHandedOut`; the outlet **MUST NOT** activate the card. | E, S | High | WIP |
| `AGT-084` | A balance **MUST** be given only on a printed slip or SMS to the customer, after the customer's payer code; it **MUST NOT** appear on the outlet screen or be stored by this module. | S | High | WIP |

### 5.10 Assistants, shifts and cash book

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-090` | An assistant **MUST** sign in as the assistant's own person and act only with the rights, limits and working hours set by the agent; outside them the module **MUST** refuse with `WLT-2062`. The agent **MUST** see all shifts, entries and services of the own outlets; an assistant sees the own shift only. | S, U | High | WIP |
| `AGT-091` | A cash service **MUST** need an open shift of the actor at that outlet, opened with a count of cash; one person **MUST** have at most one open shift across all outlets, else `WLT-2063`. | I, P | High | WIP |
| `AGT-092` | The cash book **MUST** compute expected cash from the opening count, completed movements and recorded cash entries, and at closing store the counted cash and the difference; a difference above `agent.differenceAlert` **MUST** need a note and is shown to the agent. Where a shift is still open `agent.shiftMax` after opening, the module **MUST** close it without a count, mark it `not counted` and tell the agent. | P, I, F | High | WIP |
| `AGT-095` | The daily closing **MUST** give one receipt per outlet and business date with counts, totals per service, commission and differences, and **MUST** be repeatable with the same content. | P, I | Medium | WIP |

### 5.11 Finder, codes and receipts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-100` | `agent.FindOutlets` **MUST** return `open` outlets ordered by distance with services, hours, accessibility, languages and cash class, at most `agent.finderMax`, without sign-in; the searcher's location **MUST NOT** be stored. The cash class **MUST** be `yes`, `limited` or `no`, from the expected cash of the open shift against `agent.cashClassThresholds` or the agent's own switch; an amount **MUST NOT** appear. | E, S, U | High | WIP |
| `AGT-102` | `agent.CheckOutlet` **MUST** return for an entered or scanned number the public name, place and state, and answer `WLT-2064` for unknown, `setup` or `closed` outlets. Each outlet **MUST** have a printable sticker with number and code ([types](../contracts/types.md) §2.1); when staff or the agent replace it with `agent.ReplaceOutletCode`, the old code **MUST** be refused with `WLT-2065`. | E, S | High | WIP |
| `AGT-103` | A report that an outlet is closed **MUST** be limited per person and day; `agent.closedReports` distinct reports within 24 h **MUST** mark it in the finder and send an item to `agent_review`. | S, I | Medium | WIP |
| `AGT-105` | Every completed service **MUST** give the customer an SMS or inbox receipt, and on request a printed one through a paired Bluetooth printer, always with reference and outlet number; a print failure **MUST NOT** change the movement. | E, F | Medium | WIP |

### 5.12 Supervision, suspension and closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-110` | The module **MUST** report with `risk.OpenCase` when inactivity, share of failed codes, complaints, distance refusals, services outside hours or float round trips exceed `agent.supervisionThresholds`. | I, U | High | WIP |
| `AGT-111` | Staff **MUST** be able to plan and record visits; an outlet without a visit for `agent.visitInterval` **MUST** appear in the work list. The score and ranking for a super-agent **MUST** use only activity, availability, complaints and compliance figures of outlets, never data of customers. | I, S | Medium | WIP |
| `AGT-113` | When an agent or outlet is `suspended`, the module **MUST** refuse new services at once with `WLT-2066`, restrict the float against debit and credit with `wallet.SetRestriction`, keep the balance and commission, publish `agent.statusChanged` and tell the agent the reason code and deadline. | I, E, F | High | WIP |
| `AGT-114` | If a suspension arrives while a service is in progress, then a movement already `authorised` or later **MUST** finish and its cash hand-over stays due; a quote not yet submitted **MUST** fail. | F, P | High | WIP |
| `AGT-115` | While `terminating`, the module **MUST** wait for open movements, disputes and settlement exceptions (`settlement.ListExceptions`), then pay commission to the float, pay float and deposit to the payout account with two-person approval, close wallets with `wallet.Close` and set `terminated`. If the payout of a terminating agent fails, then the money **MUST** stay in the float, the state stays `terminating` and staff are alerted; after `wallet.unclaimedAfter` the rules of wallets apply. | I, E, F | High | WIP |
| `AGT-117` | As a `ClosureParticipant` the module **MUST** list as obligations a float, commission or deposit that is not zero, an open hand-over, rebalancing request or dispute, and an agent or assistant role; at closing it ends assistant relations and removes preferences. | I | High | WIP |

### 5.13 Lost connections and USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `AGT-120` | The module **MUST NOT** accept a money service that was stored while offline. A service exists only when the server has answered. | S, E | High | WIP |
| `AGT-121` | If the connection fails after a request was sent, then the outlet page **MUST** show "Do not give cash yet", ask with the same key until a state is known and only then show the result. | F, E | High | WIP |
| `AGT-122` | USSD **MUST** offer agents cash-in, cash-out with code, float, commission and the last `agent.ussdHistory` transactions; every service **MUST** be followed by an SMS with state and reference (`MSG-034`), and the page of a cash-out **MUST** say that cash is given only when this SMS shows the same. | E, F | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `agent.Apply`, `GetAgent` | `customer`, `agent`, `staff` | Start and read the agent record | `session`, `permission` |
| `agent.DecideApplication`, `ApproveContract` | `staff` | Suitability and contract | `four-eyes+reason` |
| `agent.AcceptContract` | `customer`, `agent` | Accept the contract | `approve` |
| `agent.GetTraining`, `SubmitTest` | `customer`, `agent` | Course and test | `session` |
| `agent.AddOutlet`, `UpdateOutlet`, `RequestOutletMove` | `agent`, `staff` | Outlets | `approve`, `permission+reason` |
| `agent.DecideOutletMove`, `RecordVisit` | `staff` | Move and visits | `permission+reason` |
| `agent.BindDevice`, `ReplaceOutletCode` | `agent`, `staff` | Devices and sticker | `approve`, `permission+reason` |
| `agent.SetOutletStatus` | `agent`, `staff` | Pause, close, suspend; lift a suspension | `session`, `permission+reason`, `four-eyes+reason` to lift |
| `agent.SetAgentStatus` | `staff` | Suspend at once; lift | `permission+reason`, `four-eyes+reason` to lift |
| `agent.Terminate` | `staff`, `agent` | End the contract | `approve`, `four-eyes+reason` |
| `agent.AddAssistant`, `UpdateAssistant`, `RemoveAssistant` | `agent` | Assistants | `approve` |
| `agent.OpenShift`, `CloseShift`, `RecordCashEntry`, `CloseDay` | `agent` | Shifts and cash | `session` |
| `agent.GetCashBook` | `agent`, `staff` | Cash book of an outlet with shifts and differences | `session`, `permission` |
| `agent.PrepareCashIn` | `agent` | Quote a deposit | `session` |
| `agent.PrepareCashOut` | `customer`, `agent` | Quote a withdrawal | `session` |
| `agent.ConfirmHandover` | `agent` | Cash was given | `session` |
| `agent.ReportNoCash`, `SetStrangerDeposits` | `customer` | Protect the customer | `session` |
| `agent.PrepareFloatTransfer`, `PrepareFloatWithdrawal` | `agent` | Move float | `session` |
| `agent.GetFloat`, `GetCommission`, `GetStatement` | `agent`, `staff` | Figures | `session`, `permission` |
| `agent.ListAgents`, `ListOutlets`, `ListVisits` | `staff` | Lists by state, class, place, end of training and next visit | `permission` |
| `agent.GetHandOver` | `staff` | Evidence of a hand-over: location, times, shift counts, code, messages, answers of both sides | `permission+reason` |
| `agent.DecideHandOver` | `staff` | Decide a disputed or unanswered hand-over: cash was given, or was not | `four-eyes+reason` |
| `agent.RequestFloat`, `AcceptRequest`, `UpdateRequest`, `ConfirmCash`, `CancelRequest` | `agent` | Rebalancing | `session` |
| `agent.PrintBalance`, `RecordCardHandout` | `agent` | Assisted services with the customer's code | `approve` |
| `agent.FindOutlets`, `CheckOutlet` | `customer`, `system` | Finder and genuine check | `none` |
| `agent.ReportOutlet` | `customer` | Report a closed outlet | `none` |
| `agent.EndPayoutAccount` | `agent` | End the payout account, with the right of the owner; no PIN and no second person (W-0021, `GRD-014`) | `session` |
| `agent.ServeFromFloat` | `agent`, `system` (`payments`, `transfers`) | With the pass of an agent or assistant, and for a module only: check whether an outlet may serve somebody who pays in cash for a bill, airtime or a transfer, and record the quoted service (W-0037, `AGT-081`, `AGT-082`) | `session`; `session` of `payment.PrepareBill`, `payment.PrepareAirtime`, `transfer.Prepare` for `system` |

Money is moved by `movement.Submit` or `movement.ApproveWithPin` with the quote of a `Prepare…` operation. For `agent.PrintBalance` and `agent.RecordCardHandout` the approval is the customer's payer code.

## 7. Events

| Event | When | Content |
|---|---|---|
| `agent.registered` | An agent became `active` | Agent party ID, class, outlet IDs |
| `agent.statusChanged` | State of an agent or outlet changed | ID, old and new state, reason code, agent ID |
| `agent.floatLow` | Float below the threshold | Agent party ID, outlet ID, balance, threshold |
| `agent.rebalanceRequested` | A request was opened | Request ID, outlet ID, kind, amount, agent ID, super agent ID |
| `agent.commissionPaid` | A payout completed | Agent party ID, period, amount, movement ID |
| `agent.outletMoved` | A move was approved | Outlet ID, old and new location |
| `agent.cashHandoverQuestioned` | No answer about a hand-over | Movement ID, outlet ID, party ID of the customer, agent ID |
| `agent.cardHandedOut` | A card was handed out | Party ID, outlet ID |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2050` | `AGENT_ALREADY_BOUND` | Second record, or bound to another institution | An agent registration cannot be made |
| `WLT-2051` | `APPROVAL_INCOMPLETE` | A check, visit or contract is missing | — (staff) |
| `WLT-2052` | `TRAINING_REQUIRED` | Test not passed or out of date | Complete the training to continue |
| `WLT-2053` | `DEVICE_NOT_BOUND` | Device not bound to the outlet | This phone is not registered for this outlet |
| `WLT-2054` | `OUTSIDE_PREMISES` | Too far from the outlet or outside the area | This service works only at the registered place |
| `WLT-2055` | `LOCATION_NOT_USABLE` | Old, inaccurate, absent or simulated | Turn on precise location, wait a moment and try again |
| `WLT-2056` | `FLOAT_TOO_LOW` | Float does not cover the service | Not enough float. Add float first |
| `WLT-2057` | `REQUEST_TAKEN` | Another helper accepted | Someone else has taken this request |
| `WLT-2058` | `CUSTOMER_CANNOT_RECEIVE` | No usable wallet | A deposit to this number is not possible |
| `WLT-2059` | `DEPOSIT_BY_OTHERS_OFF` | Customer refuses deposits by others | Only the account holder can deposit here |
| `WLT-2060` | `SELF_DEALING` | Deposit to the actor's own wallet | This deposit is not allowed at this outlet |
| `WLT-2061` | `CASH_NOT_DUE` | Movement not completed | Do not give cash. The payment is not complete |
| `WLT-2062` | `ASSISTANT_LIMIT` | Right, limit or hour of an assistant | This action is not allowed now. Ask the agent |
| `WLT-2063` | `SHIFT_REQUIRED` | No open shift, or one already open elsewhere | Open a shift at this outlet |
| `WLT-2064` | `OUTLET_UNKNOWN` | No active outlet with this number | This is not a registered outlet. Do not hand over cash |
| `WLT-2065` | `OUTLET_CODE_VOID` | Replaced sticker | This code is no longer valid. Ask for the outlet number |
| `WLT-2066` | `OUTLET_NOT_AVAILABLE` | Suspended, paused, closed | This outlet cannot serve now |
| `WLT-2067` | `SERVICE_NOT_IN_CLASS` | Service not allowed for the class or outlet | This outlet does not offer this service |
| `WLT-2068` | `REBALANCE_LIMIT` | Too many open requests | Finish or cancel the open request first |
| `WLT-2069` | `NOT_PAYABLE_IN_CASH` | The amount is no multiple of the smallest amount in cash | This amount cannot be paid in cash. The next possible amounts are shown |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `agent.classes` | delivered examples | country pack rules | Institution | Dated |
| `agent.oneInstitution` | country value | on, off | Country | Dated |
| `agent.passMark` | 80% | 50–100% | Institution | Four-eyes |
| `agent.testAttempts`, `agent.testWait` | 3, 24 h | 1–10; 0–7 d | Institution | Live |
| `agent.trainingValidity` | 365 d | 90–730 d | Country, Institution | Dated |
| `agent.trainingReminder` | 30 d | 7–90 d | Institution | Live |
| `agent.activationDeadline` | 60 d | 7–180 d | Institution | Four-eyes |
| `agent.classNotice` | 7 d | 0–60 d | Institution | Live |
| `agent.maxDistance` | 50 m | 10–500 m | Country, Institution | Four-eyes |
| `agent.maxLocationAge` | 5 min | 30 s–15 min | Country, Institution | Four-eyes |
| `agent.maxAccuracy` | 100 m | 10–500 m | Institution | Four-eyes |
| `agent.ussdCashServices` | off | on, off | Country, Institution | Four-eyes |
| `agent.pauseMax` | 4 h | 15 min–24 h | Institution | Live |
| `agent.floatHistoryDays`, `agent.floatLowDays` | 14, 0.5 | 7–60; 0.1–5 | Institution | Live |
| `agent.floatLowMinimum` | country value | 0 upwards | Institution | Live |
| `agent.floatRearm` | 20% | 5–100% | Institution | Live |
| `agent.rebalanceRadius` | 3 km | 0.5–50 km | Institution | Live |
| `agent.rebalanceLifetime` | 4 h | 30 min–48 h | Institution | Live |
| `agent.rebalanceOpenMax` | 2 | 1–10 | Institution | Live |
| `agent.handoverTimeout` | 10 min | 2–60 min | Country, Institution | Four-eyes |
| `agent.handoverAnswerLimit` | 24 h | 1–72 h | Institution | Four-eyes |
| `agent.payerIdThreshold`, `agent.cashOutIdThreshold` | country values | 0 upwards | Country, Institution | Dated |
| `agent.lookupsPerHour` | 60 | 10–600 | Institution | Live |
| `agent.selfDealingLimit` | 0 | 0 upwards | Country, Institution | Four-eyes |
| `agent.differenceAlert` | country value | 0 upwards | Institution | Live |
| `agent.shiftMax` | 18 h | 8–24 h | Institution | Live |
| `agent.finderMax` | 50 | 10–100 | Institution | Live |
| `agent.cashClassThresholds` | country values | two ascending amounts | Institution | Live |
| `agent.closedReports` | 3 | 2–20 | Institution | Live |
| `agent.supervisionThresholds` | delivered values | any | Institution | Four-eyes |
| `agent.visitInterval` | 180 d | 30–730 d | Institution | Live |
| `agent.ussdHistory` | 5 | 3–10 | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.agent.view` | Read agents, outlets, float figures, cash books, visits | `agent.ListAgents`, `GetAgent`, `ListOutlets`, `ListVisits`, `GetCashBook`, `GetFloat`, `GetCommission`, `GetStatement`, `GetHandOver` |
| `wallet.agent.review` | Prepare decisions on applications and moves | `agent.Apply`, `DecideApplication`, `ApproveContract`, `AddOutlet`, `UpdateOutlet`, `RequestOutletMove`, `DecideOutletMove`, `BindDevice`, `ReplaceOutletCode` |
| `wallet.agent.approve` | Approve contracts and applications as the second person | Signs `agent.DecideApplication`, `ApproveContract` |
| `wallet.agent.suspend` | Suspend and lift agents and outlets | `agent.SetOutletStatus`, `SetAgentStatus` |
| `wallet.agent.terminate` | Prepare or approve a termination and its payout | `agent.Terminate` |
| `wallet.agent.visit` | Plan and record visits | `agent.RecordVisit` |
| `wallet.agent.disputes` | Decide disputes of cash hand-over | `agent.DecideHandOver` |
| `wallet.agent.configure` | Edit classes and supervision thresholds | Drafts of `agent_classes` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `agent_tools` / `home` | Float, shift, services, alerts | agent role, outlet chosen | Suspended, float low, training due |
| `agent_tools` / `cash_in` | Deposit | right `cash`, open shift | Do not give cash yet |
| `agent_tools` / `cash_out` | Withdrawal and hand-over | right `cash`, open shift | Waiting for customer, unconfirmed, disputed |
| `agent_tools` / `assist` | Registration, bills, airtime, transfer, card, balance, stop | right `assist` | Service not in class |
| `agent_tools` / `float` | Float, top-up, rebalancing | right `float` | Request open |
| `agent_tools` / `commission` | Figures and statements | right `view` | — |
| `agent_tools` / `shift` | Counts, cash book, closing | open or closing shift | Difference |
| `agent_tools` / `team` | Assistants, devices, outlet, hours | right `manage` | — |
| `agent_tools` / `apply` | Application, contract, training | signed in | State of the application |
| `home` / `agents` | Finder list and map | signed in | Location refused: search by place |
| `starter` / `agents` | Finder and genuine check before sign-in | none | — |
| `home` / `cash_out` | Scan or enter outlet, approve, report no cash | signed in | Waiting for cash |

**`agent_tools` / `cash_in`** (top to bottom): `PhoneInput` and `QrScanner`; masked name card with "Confirm with customer"; `AmountInput` with `MoneyText` fee and commission; depositor switch with document fields when needed; checkbox "Cash counted"; confirmation; result with reference, sound and print action. A lost connection shows the banner of `AGT-121`.

**`agent_tools` / `cash_out`**: tabs "Request from customer" and "Code"; list of paid requests as cards with `MoneyText`, masked name and state badge; large text "Give cash now" only when `completed`; button "Cash given"; identity reminder above the threshold.

**`agent_tools` / `home`**: card with float (`MoneyText`, time of value, prediction), warning with "Request float", shift card with "Open shift" and counting, four large service buttons, last services as `TransactionListItem`.

**`home` / `agents`**: `SearchField`, `MapView` with list, filters for service, cash class, hours, accessibility, language; outlet card with number, hours, "Check outlet" and "Report closed".

On USSD: customers check an outlet number, find nearby outlets by area name, make a payer code (in `identity`), and approve a cash-out with the PIN; agents have the functions of `AGT-122`.

## 12. Portal pages

Agent applications, review queue `agent_review`, agents and outlets, visits, classes, moves, suspensions, terminations, disputes of hand-over: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `AGT-002/a` | A country with one institution per agent and an applicant already bound elsewhere | `agent.Apply` is called | `WLT-2050`; no record is made |
| `AGT-006/a` | Pass mark 80% and three failed attempts | A fourth attempt starts 2 h later | Refused until 24 h have passed |
| `AGT-021/a` | `agent.maxDistance` 50 m and a fix with accuracy 20 m at 75 m | A cash-in is prepared | `WLT-2054`; at 65 m it is accepted |
| `AGT-022/a` | A fix measured 6 min ago | A cash-out is prepared | `WLT-2055` with the hint; a new fix works |
| `AGT-031/a` | Average net float spent ETB 8,000 a day, `floatLowDays` 0.5, minimum ETB 1,000 | The balance is read | Threshold ETB 4,000 |
| `AGT-036/a` | Float ETB 500 | A cash-in of ETB 600 is prepared | `WLT-2056`; float stays ETB 500 |
| `AGT-041/a` | An open request | Two outlets accept in the same millisecond | One becomes helper; the other gets `WLT-2057` |
| `AGT-043/a` | The helper confirmed cash of ETB 5,000 and sends no float | 10 min pass | Both are asked; after 24 h an item is in `agent_review` |
| `AGT-051/a` | A number without a wallet and a blocked number | Each is looked up | The same text `WLT-2058` after the same time |
| `AGT-052/a` | Threshold ETB 10,000 and a payer who is not the customer | ETB 12,000 is prepared without a document | Refused with `WLT-0002` naming the field |
| `AGT-060/a` | A customer approves a cash-out of ETB 300, fee ETB 3.00 | The movement completes | The outlet shows ETB 300 within 2 s with sound; ETB 303.00 is debited |
| `AGT-061/a` | A payer code already used once | The agent enters it again | Refused; no movement |
| `AGT-061/b` | A code with a ceiling of ETB 1,000.00; the agent has confirmed ETB 600.00 | A taken-over engine asks the guard for the permit over ETB 1,000.00 | The confirmation of the agent names ETB 600.00: refused, the outlet shows that no cash may be given |
| `AGT-064/a` | A cash-out still `checking` | The actor presses "Cash given" | `WLT-2061` |
| `AGT-065/a` | A completed cash-out, not confirmed | The customer reports no cash | Hand-over `disputed`, item in `agent_review` |
| `AGT-067/a` | Shift count, location and the customer's messages show that no cash was given for ETB 2,000.00 | Two staff decide with `agent.DecideHandOver` | Hand-over `resolved`, both sides are told; the money returns only when `movement.Reverse` is signed as well |
| `AGT-073/a` | Daily rhythm, ETB 45.00 accrued, the payout job runs twice after a crash | Both runs finish | One `commission_payout` of ETB 45.00 |
| `AGT-091/a` | An assistant with an open shift at outlet one | Opens a shift at outlet two | `WLT-2063` |
| `AGT-092/a` | Opening 2,000, cash-in 500, cash-out 800 | The shift closes with count 1,650 | Expected 1,700, difference -50 |
| `AGT-102/a` | A sticker was replaced | A customer scans the old one | `WLT-2065` |
| `AGT-113/a` | An agent with float ETB 9,000 | Staff suspend it | New services give `WLT-2066`; the float stays ETB 9,000 |
| `AGT-114/a` | A cash-out `completed` and one quote open | The agent is suspended | The hand-over stays due; submitting the quote fails |
| `AGT-121/a` | The connection drops after submit | The device reconnects and asks with the same key | One movement; the screen showed "Do not give cash yet" until `completed` |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Cash hand-over is a state of its own beside the movement | A completed movement does not prove that cash changed hands | — |
| A third request kind `need_cash` stands beside `need_float` and `excess_cash` | An outlet also runs out of cash for withdrawals; without it the float cannot be turned into cash | Remove it from the request kinds |
| Money services on USSD are off by default and have no distance check | An operator menu gives no usable location; the registered number and lower limits replace it | `agent.ussdCashServices` |
| The customer's payer code is the approval of an assisted service | The customer never types a PIN on another person's device | — |
| The deposit is a separate restricted wallet | It stays visible, is not spent by services, and is returned by an ordinary movement | Class setting `deposit` |
| Registration commission is booked with `commission_credit` and paid out with all other commission | It belongs to no movement that could accrue it | — |
| A suspension restricts the float in both directions | Nothing can move while the facts are checked, and nothing is lost | Lift the restriction |
| Whoever of the staff applied for a party, changed its outlets or devices before approval, recorded a visit or signed `agent.DecideApplication` is neither of the two signers of `agent.ApproveContract` | `AGT-003`, taken strictly: both signatures approve | The check and the guard of `agents.agent` |
| Every outlet has its own float wallet | `wallets` gives `agent_float` to an `agt_` owner | — |
| Only the agent adds assistants, outlets and devices; an assistant never closes an outlet for good, and nobody but the staff closes a suspended one | The stricter reading of the rights of §2.5 | — |
| A location without the word that it comes from the device, or with accuracy 0, is not usable | `AGT-022`: what is not known is refused | — |
| A class narrows for an agent from the date of the change and only `agent.classNotice` after the agent was told | `AGT-013`: shown before it narrows | `agent.classNotice`; the configuration gives the class as before and the dated narrowing |
| The daily totals of `GetAgent` are what came into and left the float on the UTC day; absent where nothing is recorded | `AGT-012`: unknown stays unknown | — |
| The float reference is `float:` and the outlet ID | A bare ID with many digits is not a valid code | — |
| The identity thresholds (`AGT-052`, `AGT-064`) and the limits of own deals and assistants count the sum of the day, unfinished quotes included | Splitting must not stay below a limit | Count completed services only |
| A deal with an own wallet earns no commission, also within `agent.selfDealingLimit` | Nobody earns on the own wallet | Change `agents.accrue` |
| An assistant without working hours is never on duty | Outside the set hours is refused | Set the hours |
| A closed day takes no new shift; entries of services are never recorded by hand | A closed day must not change | — |
| A deposit that completes after the shift ended is an entry without a shift | A closed shift stays | — |
| A request that reaches its expiry becomes `expired` also after one side confirmed cash or with a transfer prepared; who confirmed what goes to `agent_review`, also where a transfer completes after the end | `AGT-041` as written; the trace of cash that moved stays | — |
| Cash-in says who pays in (`payer`); the customer comes with no payer data, another person with all of it at any amount | Nothing rests on a field left out; `AGT-082` asks for the sender always and no request tells a sender from another depositor, so `agent.payerIdThreshold` decides nothing on cash-in | Add a third value to `payer` for a sender and use the threshold for the others |
| A bill, airtime or a transfer paid in cash is offered by `payments` or `transfers`, never by this module. They ask `agent.ServeFromFloat` twice: before the quote, whether this outlet may serve and which float pays, and with the quote, to record the service. A quote that no outlet has recorded is not shown | `AGT-081`, `AGT-082`, W-0037: the rules of an outlet stand in one place, and the drawer counts only what was recorded | An operation of its own for each service |
| The drawer counts amount and charges of such a service when it is completed; of a transfer as soon as it waits for its receiver, because the sender has paid by then. If nobody claims it, the float has the money again and the cash stays in the drawer until the sender fetches it: `agent_review` gets an item | The count of a shift must match what lies in the drawer | Book the cash out when the sender has it |
| The receipt goes as a message to the number that whoever pays names, where it has a wallet. Otherwise the outlet shows or prints it, and the answer never says which of the two it was | `AGT-081`; an outlet must not learn who has a wallet (`AGT-051`) | Messages to numbers without a party |
| What is bought in advance, such as units of electricity, is not sold at an outlet yet | Its code would go to the outlet and not to whoever has paid | A message with the code to the number of the receipt |
| A commission for bills, airtime and transfers is zero until a plan of commission can be released for them | `movement` refuses a rule with commission (`AGT-070`) | Release a plan |
| Staff decide an unanswered hand-over once it went to review, through `disputed` | The state diagram has no other way to `resolved` | — |
| A customer's payer code is used at `identity` once and never kept; a card hand-out records that it was used, the envelope and the time | A code is a secret; its hash is as good as the code | — |
| The balance slip or SMS is made by `messages`; this module never learns the figure | `AGT-084` | Port `send_balance` |
| A registration earns once for each application and each customer; a customer who is the agent or an assistant, a relative, or has a number of one of them, earns nothing | `AGT-080`, the stricter reading of "own numbers" | — |
| Money services on USSD, the hand-over included, ask for the registered number; they still need a shift, which is opened in the app | `AGT-025`, `AGT-091` | A shift without a device |
| The finder's class of cash is renewed at most every 15 minutes and is the worse of the level of the expected cash and the agent's own switch; with no open shift it is `no` | `AGT-100`: asking again and again must not follow the cash | The interval in `agents.refresh_levels` |
| The finder reaches one degree of latitude around the searcher | Every filter has an index; farther is not nearby | `agents.find_outlets` |
| A person, or a signed-out device, counts one report for an outlet and three in all a day; a reported outlet is shown in the finder as closed for the time being with cash `no` | `AGT-103`; the interface has no field for the mark | A field `reported` in `AgentPublicOutlet` |
| Supervision thresholds count the last 30 days; each outlet, measure and month opens one case. A failed payer code is one refused by `movement` or by the check of the code | `AGT-110` | `agent.supervisionThresholds` |
| An outlet never visited enters the work list only when `agent.visitInterval` has passed since the approval of the agent. A score or ranking is not built: no interface carries it | `AGT-111` | `agent.visitInterval` |
| The end of a contract pays only to the payout account noted when the end began, while it still is that account and verified. A failed payment, a changed account or money that arrives afterwards alerts staff; only a new approval pays again | `AGT-115`: never to a new account | Staff approve again |
| The deposit restriction is lifted only as part of the end: with nothing owed and either an approved payment to a checked account or empty wallets. An activation deadline alone releases nothing | `AGT-009`, `AGT-115`: money moves only with two persons | The port `owes`, `agents.termination` |
| A quote may be submitted only while `quote_stands` says so; a quote that is not known does not stand | `AGT-114` | `AgentModule::quote_stands` |
| The operator menu reads `AgentModule::recent_services`: completed and failed cash services, from the registered number only; an assistant sees own ones. Every deposit also sends the actor an SMS with the reference | `AGT-122`: no operation carries the list | `agent.ussdHistory` |
| Of `AGT-120` to `AGT-122` the module holds: a position too old is refused, one key gives one service, nothing exists without an answer. The page texts of `AGT-121` and `AGT-122` belong to the pages | A service is never taken from a store | The outlet page and the menu program |
| The document `agent_classes` has one file `default`: version of the contract, classes, dated narrowings, supervision thresholds. A class needs at least one check and one service; one fault refuses the whole document | A class without a check would approve anybody | `AGT-003`, `AGT-013`, `AGT-110` |
