# Cards (`CRD`)

The module manages the life of the cards of a customer: request, delivery, activation, freezing, replacement and cancellation, the controls that the customer sets, the decision on payments of prepaid cards, the approval of online payments, cards in the wallet of the phone, disputes, and top-up by an outside card. Card data itself stays with the certified card processor: this module holds references and states, never a full card number, security code or card PIN.

| | |
|---|---|
| Module | `cards` · prefix `CRD` · risk High |
| Depends on | `movement`, `wallets`, `connectors`, `parties`, `messages`, `risk` (through `movement`), `reach` (blocked categories), `configuration` |
| Used by | `support`, `trust`, `onboarding` (closing), `operations`, `settlement` |
| Package and schema | `wallet/backend/modules/cards`, package `card`, schema `card` in `core` |
| Errors | `WLT-1900` to `WLT-1949` |

## 1. Scope

**In:** debit, prepaid and credit cards, physical and virtual, single-use virtual cards, cards for children, controls and card limits, authorisation of prepaid card payments, clearing, online payment approval, phone wallet tokens, stored-card merchants, card disputes, top-up of a wallet by an outside card. The module works in connected and in native wallet mode, because every hold goes through `wallets` or `movement`.
**Out:** card production, storage of card data and the card network (processor); fees, general limits and exchange rates (`pricing-limits`); settlement with the processor and reconciliation (`settlement`); the dispute case and its handling by staff (`support`); the granting of card credit and its statement (issuer, shown only); risk rules (`risk`).

## 2. Data

No field of this module is personal. Names, addresses and notes stay with `parties`.

### 2.1 `card`

| Field | Type | Notes |
|---|---|---|
| `id` | `crd_` ID | |
| `holder_party_id` | `pty_` ID | Person who uses the card |
| `controller_party_id` | `pty_` ID or empty | Guardian who controls the card of a child |
| `processor_ref` | text | Reference of the card at the processor; secret |
| `last_four` | 4 digits | |
| `scheme` | code | Card scheme |
| `kind` | `debit`, `wallet`, `credit` | §4.1 |
| `form` | `physical`, `virtual`, `single_use` | |
| `product_code`, `design_code` | text | |
| `name_form` | code | Which permitted form of the verified name was printed; the text is not stored |
| `funding_ref` | `wal_` or `acc_` ID, or processor account reference | |
| `expiry_month` | `YYYY-MM` | |
| `state` | code | §3.1 |
| `block_reason` | `lost`, `stolen`, `risk`, `staff`, `issuer`, `not_me`, or empty | |
| `delivery` | `address_ref`, `branch_code`, `tracking_state`, `tracking_ref` | `address_ref` refers to an address held by `parties` |
| `replaces_id`, `replaced_by_id` | `crd_` ID or empty | |
| `activation_failures` | integer | |
| `etag`, `created_at`, `activated_at`, `closed_at` | | |

### 2.2 `control`

| Field | Type | Notes |
|---|---|---|
| `card_id` | `crd_` ID | |
| `online`, `abroad`, `contactless`, `cash_machine`, `magnetic_stripe` | boolean | |
| `limit_payment`, `limit_day`, `limit_month` | `Money` or empty | Empty means the maximum of the bank |
| `blocked_categories` | list of category codes | |
| `category_unlock` | list of code and `unlock_at` | Waiting switch-on |
| `regions` | list of country codes or empty | Empty means all |
| `temporary` | list of control, `ends_at` | Permission that ends by itself |
| `blocked_merchants` | list of merchant reference of the processor | |
| `processor_synced_at` | instant | Last confirmation by the processor |

### 2.3 `authorisation`

| Field | Type | Notes |
|---|---|---|
| `id` | ID of the module | |
| `card_id`, `processor_auth_ref` | | `processor_auth_ref` is unique per processor |
| `request_hash` | bytes | To detect a repeat with other content |
| `amount`, `billing_amount`, `rate`, `fee`, `margin` | `Money`, `Rate` | Original and card currency |
| `channel` | `chip`, `contactless`, `stripe`, `online`, `cash_machine` | |
| `merchant_ref`, `merchant_label`, `category`, `country` | text, code | Data of the shop, not of a person |
| `decision`, `reason` | `approved`, `refused`; code of §15 | |
| `movement_id`, `hold_id` | | |
| `state` | code | §3.2 |
| `hold_expires_at`, `decided_at` | instants | |
| `stand_in` | boolean | Decided by the processor |

### 2.4 `online_approval`

| Field | Type | Notes |
|---|---|---|
| `id`, `card_id`, `processor_ref` | | `processor_ref` unique |
| `amount`, `merchant_label`, `country` | | |
| `state`, `expires_at`, `answered_at` | | §3.3 |

### 2.5 `token`

| Field | Type | Notes |
|---|---|---|
| `card_id`, `processor_token_ref` | | Token of a card in a phone or other device wallet |
| `wallet_kind`, `device_label_code` | code | |
| `state` | `active`, `suspended`, `removed` | As the processor reports |

### 2.6 `dispute_request`

| Field | Type | Notes |
|---|---|---|
| `id`, `card_id`, `movement_id` | | |
| `reason` | code | |
| `answers` | list of question code and answer code | Free text is stored with `party.PutNote`; only `nte_` is kept |
| `evidence` | list of document references | |
| `support_dispute_id` | `dsp_` ID | |
| `state` | code | §3.4 |
| `provisional_movement_id` | `mov_` ID or empty | |
| `scheme_deadline` | date | |

### 2.7 `debt`

| Field | Type | Notes |
|---|---|---|
| `card_id`, `authorisation_id` | | |
| `amount`, `remaining` | `Money` | Booked to account `1320` |
| `state` | `open`, `repaid`, `written_off` | |

### 2.8 `cash_order`

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id`, `wallet` | | |
| `amount`, `total` | `Money` | The cash, and what leaves the wallet |
| `quote_id`, `movement_id` | | The movement is known when the code is shown |
| `number`, `code_hash` | 9 digits, hash | Of two orders whose code counts none have the same number; the code is stored nowhere |
| `ends_at`, `asked_at` | instant | |
| `state` | `quoted`, `ready`, `asked`, `given`, `not_given`, `cancelled`, `expired`, `locked` | The last five are final |
| `given` | `Money`? | At most the amount |

Beside it stand each question of the processor with its answer, and the counters of wrong codes.

## 3. States

### 3.1 Card

```mermaid
stateDiagram-v2
  [*] --> requested
  requested --> approved
  requested --> cancelled
  approved --> producing
  approved --> active
  approved --> cancelled
  producing --> sent
  producing --> cancelled
  sent --> active
  sent --> cancelled
  active --> frozen
  frozen --> active
  active --> blocked
  frozen --> blocked
  blocked --> active
  active --> replaced
  frozen --> replaced
  blocked --> replaced
  active --> cancelled
  frozen --> cancelled
  blocked --> cancelled
  active --> expired
  frozen --> expired
  blocked --> expired
  replaced --> [*]
  cancelled --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `requested` | `card.Request` is accepted |
| `requested` | `approved` | No fee is due, or the fee is reserved |
| `requested` | `cancelled` | Customer cancels, or `card.requestLifetime` passes without the fee |
| `approved` | `producing` | Physical card accepted by the processor |
| `approved` | `active` | Virtual or single-use card issued |
| `approved`, `producing`, `sent` | `cancelled` | Customer or staff cancels, or the processor refuses; `sent` also after `card.activationLifetime` |
| `producing` | `sent` | Processor reports dispatch |
| `sent` | `active` | Activation by the holder |
| `active` | `frozen` | Holder or controller freezes; "This was not me" |
| `frozen` | `active` | The same person, or the controller, lifts it |
| `active`, `frozen` | `blocked` | Issuer, risk or staff; report of loss or theft |
| `blocked` | `active` | Staff lift a block whose reason is not `lost`, `stolen` |
| `active`, `frozen`, `blocked` | `replaced` | Loss or theft: at once. Damage or renewal: when the new card is activated |
| `active`, `frozen`, `blocked` | `cancelled` | Customer, staff or closing |
| `active`, `frozen`, `blocked` | `expired` | The expiry month ends |

Final states: `replaced`, `cancelled`, `expired`.

### 3.2 Authorisation

```mermaid
stateDiagram-v2
  [*] --> refused
  [*] --> held
  held --> cleared
  held --> reversed
  held --> expired
  expired --> cleared
  refused --> [*]
  cleared --> [*]
  reversed --> [*]
```

| From | To | When |
|---|---|---|
| — | `refused` | A check refuses |
| — | `held` | Approved and the amount is reserved |
| `held` | `held` | Partial reversal or partial clearing with more to come |
| `held` | `cleared` | Final clearing is booked |
| `held` | `reversed` | The whole amount is reversed |
| `held` | `expired` | The lifetime of the hold passes |
| `expired` | `cleared` | A late clearing is booked |

Final states: `refused`, `cleared`, `reversed`.

### 3.3 Online approval

```mermaid
stateDiagram-v2
  [*] --> waiting
  waiting --> approved
  waiting --> declined
  waiting --> not_me
  waiting --> expired
  approved --> [*]
  declined --> [*]
  not_me --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `waiting` | `OnlineApprovalRequested` arrives |
| `waiting` | `approved` | Holder approves in time |
| `waiting` | `declined` | Holder declines |
| `waiting` | `not_me` | Holder chooses "This was not me" |
| `waiting` | `expired` | `card.onlineApprovalLifetime` passes |

All states except `waiting` are final.

### 3.4 Dispute request

```mermaid
stateDiagram-v2
  [*] --> raised
  raised --> with_processor
  raised --> withdrawn
  with_processor --> evidence_needed
  evidence_needed --> with_processor
  with_processor --> won
  with_processor --> lost
  with_processor --> withdrawn
  evidence_needed --> lost
  won --> [*]
  lost --> [*]
  withdrawn --> [*]
```

| From | To | When |
|---|---|---|
| — | `raised` | `card.RaiseDispute` is accepted |
| `raised` | `with_processor` | The processor accepts the dispute |
| `raised`, `with_processor` | `withdrawn` | Holder withdraws before a result |
| `with_processor` | `evidence_needed` | Processor or support asks for more |
| `evidence_needed` | `with_processor` | Evidence is added |
| `with_processor` | `won`, `lost` | Processor or `support.disputeDecided` gives the result |
| `evidence_needed` | `lost` | The deadline of the scheme passes without the evidence |

Final states: `won`, `lost`, `withdrawn`.

## 4. How it works

### 4.1 Kinds of card

| Kind | Funding | Who decides a payment | What this module shows |
|---|---|---|---|
| `debit` | Linked bank account | Core system or processor | Card, controls, payments reported by the processor |
| `wallet` | Wallet | This module | Card, controls, holds, payments |
| `credit` | Credit held by the issuer | Issuer | Limit, used amount, statement, minimum payment, due date as reported |

Repayment of a credit card is a movement of type `bill_payment` to the card account.

### 4.2 Authorisation of a prepaid card

```mermaid
sequenceDiagram
  participant P as Processor
  participant C as cards
  participant M as movement
  P->>C: AuthorisationRequested
  C->>C: repeat? state, controls, card limits
  C->>M: Quote and Submit card_payment (risk, limits, funds, hold)
  M-->>C: held or refused
  C-->>P: approve or refuse with reason
  P->>C: CardMovementCleared
  C->>M: ReportResult with the cleared amount
```

## 5. Requirements

### 5.1 Card data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-001` | The module **MUST NOT** receive, store, log, publish or return a full card number, a security code or a card PIN. Any input that contains a digit sequence of 13 to 19 digits, with or without spaces or hyphens, whose check digit is valid **MUST** be refused with `WLT-0002` and **MUST NOT** be logged. | S, P | High | WIP |
| `CRD-002` | A test **MUST** send generated card numbers to every operation, callback and log path and **MUST** fail if any of them appears in a table, log, trace, event or answer. | S | High | WIP |
| `CRD-003` | When a holder asks to see card details or to set or change the PIN, the module **MUST** require an approval, **MUST** obtain a session from `card_processor.StartDetailsView` or `card_processor.StartPinChange` that is usable once and lasts `card.secureSessionLifetime`, and **MUST** return only that session to a page marked secure; a used or ended session **MUST** be refused with `WLT-1909`. | S, E | High | WIP |

### 5.2 Request and delivery

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-010` | When a customer requests a card, the module **MUST** check the product, the level of the party, the funding source and the number of live cards against `card.maxPerPerson`, and **MUST** refuse with `WLT-1901` or `WLT-1902` as fits. | U, I | Medium | WIP |
| `CRD-011` | The name on a card **MUST** be formed from the verified name read with `party.Get`, in Latin letters, at most 21 characters. If the full name is longer or not Latin, then the module **MUST** offer the permitted shortened or transliterated forms; a free name **MUST** be refused with `WLT-1903`. | U, E | High | WIP |
| `CRD-012` | A physical card **MUST** be delivered to a verified address or a branch of the institution; another place **MUST** be refused with `WLT-1904`. The branches that give out cards stand in `card.branches`. | U, S | High | WIP |
| `CRD-013` | Where a fee applies, the module **MUST** quote it with `movement.Quote` as type `fee` with `service_step` and show it before approval. It **MUST** move the card to `approved` when the fee is reserved, have it booked when the processor has accepted the card, and end the reservation when the card is `cancelled` before that. | I, E | High | WIP |
| `CRD-014` | When a card request is repeated with the same key, the module **MUST** return the first card and **MUST NOT** issue a second one; the call to `card_processor.IssueCard` **MUST** carry the card ID as its unique key. | I, F | High | WIP |
| `CRD-015` | When a virtual card is `approved`, the module **MUST** make it `active` at once and publish `card.issued` and `card.activated`. | E | Medium | WIP |
| `CRD-016` | When the processor reports production or dispatch, the module **MUST** update the state and tracking, and a repeated or older report **MUST** change nothing. | C, P | Medium | WIP |
| `CRD-017` | A single-use virtual card **MUST** accept one approved authorisation only, **MUST** become `cancelled` when that authorisation is cleared, reversed or expired, and **MUST** expire unused after `card.singleUseLifetime`. | U, I | High | WIP |
| `CRD-018` | Where a card is for a child, the module **MUST** issue it only at the request of the guardian, checked with `party.CheckRight`, and **MUST** let only the guardian widen its controls; an attempt by the child **MUST** be refused with `WLT-1920`. | S, E | High | WIP |

### 5.3 Activation and life of a card

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-020` | A physical card **MUST** be activated only by its holder, with an approval and either the last four digits or the phone reading the card in the component of the processor. | S, E | High | WIP |
| `CRD-021` | If activation fails `card.activationAttempts` times, then the module **MUST** refuse further attempts with `WLT-1906` until staff release the card. | S | High | WIP |
| `CRD-022` | A card that is not activated `card.activationReminder` after dispatch **MUST** cause the event `card.activationDue`; after `card.activationLifetime` the module **MUST** cancel it at the processor and publish `card.cancelled`. | F, U | Medium | WIP |
| `CRD-023` | A holder or controller **MUST** be able to freeze an active card with a session only. The module **MUST** refuse all new authorisations from the moment of the answer, also while the processor is unreachable, and **MUST** repeat `card_processor.SetCardState` until confirmed. | I, F | High | WIP |
| `CRD-024` | Only the person who froze, or the controller, **MUST** be able to lift a freeze, with an approval. If the card is `blocked`, then the answer **MUST** be `WLT-1907`. | S | High | WIP |
| `CRD-025` | When a holder reports a card lost or stolen, the module **MUST** block it with reason `lost` or `stolen`, make it `replaced` when a new card is requested or `cancelled` otherwise, and **MUST NOT** return it to `active` for any person. | S, M | High | WIP |
| `CRD-026` | When a card is replaced for damage or renewal, the old card **MUST** stay usable until the new card is activated, and the controls **MUST** pass to the new card. | I | Medium | WIP |
| `CRD-027` | `card.renewalLead` before the end of the expiry month the module **MUST** request the renewal card for each active card, unless the holder cancelled renewal or the product ends it, and **MUST** publish `card.expiring`. | U, I | Medium | WIP |
| `CRD-028` | Every state change of a card **MUST** follow §3.1; a command for a state that does not allow it **MUST** be refused with `WLT-1900`, and a stale `etag` with `WLT-0006`. | M, I | High | WIP |
| `CRD-029` | When `card_processor.CardStateChanged` reports a state more restrictive than the own one, the module **MUST** adopt it. A less restrictive report **MUST** change nothing and **MUST** raise an alert. | C, F | High | WIP |

### 5.4 Controls and limits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-030` | A change of a control, limit, region or blocked shop **MUST** apply to authorisations decided 5 s after the answer at the latest, through `card_processor.SetControls` for `debit` and `credit` cards and in this module for `wallet` cards. | E, L | High | WIP |
| `CRD-031` | A change that restricts **MUST** need only a session; a change that widens **MUST** need an approval. | S | High | WIP |
| `CRD-032` | If the processor does not confirm a widening change, then the module **MUST** keep the old value and answer `WLT-1908`. If it does not confirm a restriction, the module **MUST** keep the restriction and retry. | F | High | WIP |
| `CRD-033` | A card limit **MUST NOT** exceed the maximum of the product or the country pack; a higher value **MUST** be refused with `WLT-1910` and name the maximum. The limits of `pricing` apply besides. | U | High | WIP |
| `CRD-034` | When a blocked category listed in `card.delayedCategories` is switched on, the module **MUST** apply it only after `card.categoryUnlockDelay`, show the time, and allow the holder to cancel the switch-on at once. | U, E | High | WIP |
| `CRD-035` | A temporary permission **MUST** end at its end time without any action, and **MUST NOT** last longer than `card.temporaryMaxDuration`. | U, F | Medium | WIP |

### 5.5 Authorisation and clearing of prepaid cards

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-040` | The module **MUST** answer `card_processor.AuthorisationRequested` within `card.authorisationDeadline`, after checking in this order: repeat, card state, controls, card limits, then risk, limits and funds by `movement`. An approval **MUST** reserve the money with a `card_payment` or `card_withdrawal` movement. | E, L, C | High | WIP |
| `CRD-041` | When an authorisation request with the same `processor_auth_ref` and content arrives again, the module **MUST** give the same answer and **MUST NOT** place a second hold, also after a crash. Other content under the same reference **MUST** be refused and alerted. | P, F | High | WIP |
| `CRD-042` | If the module cannot decide within the deadline, then it **MUST** refuse, or give no answer, and **MUST** release any hold it placed. A movement that risk would `hold` or that needs a second person counts as a refusal. A late approval **MUST NOT** be sent. | F | High | WIP |
| `CRD-043` | A refusal **MUST** carry a reason of §15, and the module **MUST** publish `card.paymentRefused` so that the app can show the reason and the action that removes it. | E | Medium | WIP |
| `CRD-044` | When the processor reverses an authorisation wholly or partly, the module **MUST** release that part of the hold once, however often it is reported. | P, C | High | WIP |
| `CRD-045` | When clearing arrives, the module **MUST** book the cleared amount and release the rest. A cleared amount above the reserved amount **MUST** be booked: the part up to `card.clearingTolerance` of the authorised amount by the same movement, a larger excess by a further linked `card_payment` movement with an alert. | I, P | High | WIP |
| `CRD-046` | A hold **MUST** end after `card.holdLifetime`, or `card.holdLifetimeLong` for the categories of `card.longHoldCategories`, releasing the money. | U, F | High | WIP |
| `CRD-047` | If clearing arrives without a matching authorisation, after its expiry, or above the available balance, then the module **MUST** book it, post the missing part to account `1320` as a `debt`, publish `card.debtBooked` and **MUST NOT** refuse it. | I, F | High | WIP |
| `CRD-048` | While a debt is `open`, the module **MUST** refuse new authorisations of that holder with reason `debt`, and **MUST** recover the debt from money arriving in the wallet, oldest debt first, never below zero and never twice, with movements of the type `debt_recovery`. | P, I | High | WIP |
| `CRD-049` | The processor **MUST** be given stand-in limits of `card.standInPaymentMax` and `card.standInDayMax`, which are 0 as delivered, so that it declines while this system gives no answer. If an institution raises them, then stand-in **MUST** never be used for a frozen or blocked card. | C | High | WIP |
| `CRD-050` | When stand-in reports arrive, the module **MUST** book them in the order of their decision time at the processor, mark them `stand_in`, and treat a shortfall as in `CRD-047`. | F, C | High | WIP |

### 5.6 Online payments, phone wallets, recurring payments

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-060` | When `card_processor.OnlineApprovalRequested` arrives, the module **MUST** publish `card.onlineApprovalRequested` with amount, shop, currency and deadline, and **MUST** send the answer with `card_processor.AnswerOnlineApproval` only after the holder approved that exact content. An approval **MUST** go through `movement.ApproveOnlineCard`, so that the gate sends it only with a permit; a decline needs none. | E, S | High | WIP |
| `CRD-061` | If no answer is given within `card.onlineApprovalLifetime`, or the answer comes twice or late, then the module **MUST** decline and answer the caller `WLT-1912`; the first final answer **MUST** win. | F, P | High | WIP |
| `CRD-062` | When the holder chooses "This was not me", the module **MUST** decline, freeze the card with reason `not_me`, and publish `card.fraudSuspected` for `trust` and `risk`. | E | High | WIP |
| `CRD-063` | If the holder has no usable app, then the module **MUST** use the method that `card.onlineFallback` allows; `sms_code` **MUST** be offered only where the country pack permits it. | U, S | High | WIP |
| `CRD-064` | To add a card to a phone wallet, the module **MUST** require an approval and an active card, then start `card_processor.StartWalletProvisioning`; otherwise `WLT-1916`. The holder **MUST** be able to list and remove tokens, and a removal **MUST** take effect at the processor (`card_processor.RemoveToken`). A token that the phone wallet, scheme or processor adds or removes **MUST** be taken over from `TokenChanged`. Every change **MUST** publish `card.tokenChanged`, and the holder **MUST** be told of every new one. | E, S | High | WIP |
| `CRD-065` | When a card is replaced, tokens **MUST** move to the new card where the scheme allows and be removed otherwise; on `cancelled`, `expired`, `lost` or `stolen` all tokens of the old card **MUST** be removed. | I, C | High | WIP |
| `CRD-066` | For a payment in another currency the module **MUST** show the original amount, the amount in the card currency, the rate, the fee and the margin, and **MUST** give a statement of exchange cost for any period. | E | Medium | WIP |
| `CRD-067` | The module **MUST** list the shops that store the card, with the next expected amount and date from earlier payments, and **MUST** let the holder block one shop; later authorisations of that shop are refused with reason `merchant_blocked`. | I, E | Medium | WIP |

### 5.7 Disputes, top-up, closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-070` | A dispute **MUST** be raised from a payment of the own card within `card.disputeWindow`, with at most 6 questions that depend on the reason, and evidence upload; outside the window or for a payment not `completed`, `WLT-1913`; a second open dispute for it, `WLT-1914`. | U, E | High | WIP |
| `CRD-071` | When a dispute is raised, the module **MUST** publish `card.disputeRaised`, send it with `card_processor.RaiseDispute` once, record the deadline of the scheme, and publish `card.disputeChanged` for each change. | I, F | High | WIP |
| `CRD-072` | If evidence asked for is missing when the deadline of the scheme passes, then the module **MUST** send what it has, set `lost` unless the processor reports otherwise, and inform the holder; a reminder is due `card.evidenceReminder` before. | F | Medium | WIP |
| `CRD-073` | Where `card.provisionalCredit` applies, the module **MUST** credit the amount with a `dispute_credit` movement within that time; if the dispute is `lost`, it **MUST** take it back with a `dispute_credit_back` movement after `card.provisionalDebitNotice`, a shortfall becoming a debt. | I, E | High | WIP |
| `CRD-074` | When a dispute is `won`, the module **MUST** book one `chargeback` movement, to the holder or, where a provisional credit was given, against that credit, however often the result is reported. | P | High | WIP |
| `CRD-075` | When a customer tops up a wallet with an outside card, the module **MUST** quote `card_topup`, take the card only in the component of the processor (`card_acceptance.StartPayment`), and credit the wallet only on `card_acceptance.PaymentFinished` or an enquiry that confirms success. | E, C, F | High | WIP |
| `CRD-076` | If the name of the outside card does not match the customer, the card is refused, or `card.topupDayMax`, `card.topupCardMax` or the waiting amount `card.newCardMax` during `card.newCardWaiting` would be exceeded, then the module **MUST** refuse with `WLT-1917` or `WLT-1918` before money moves. | S, I | High | WIP |
| `CRD-077` | As `ClosureParticipant`, the module **MUST** list as obligations: cards not in a final state, holds not cleared, open debts, open disputes and a used credit amount above zero. At closing it **MUST** cancel every card and remove every token. | I, E | High | WIP |

### 5.8 Cash without a card

The customer orders cash in the app and gets it from a cash machine with a code. The function is off by default ([W-0035](../adr/w-0035-answers-and-four-products.md)).

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CRD-080` | When a customer orders cash, the module **MUST** ask for an approval of amount, charges, total and end, and **MUST** have the total reserved before it shows the code. | E, F | High | WIP |
| `CRD-081` | The code **MUST** hold for one withdrawal of exactly the ordered amount until the end of the order. It **MUST** be shown once, be stored as a keyed hash only, and **MUST NOT** appear in an event, log, message or receipt. | S | High | WIP |
| `CRD-082` | Wrong codes **MUST** be counted for the customer and for the machine. When the number set by the institution is reached, the order **MUST** end and the customer **MUST** be told; the answer to the machine **MUST** be the same for an unknown customer, a wrong code and an ended order. | S | High | WIP |
| `CRD-083` | When the processor asks whether cash may be given, the module **MUST** say yes at most once for each order, only while it is open and only for its amount and currency. The answer **MUST** be stored before it is sent, and a repeat **MUST** get the same answer. | P, F, S | High | WIP |
| `CRD-084` | The money **MUST** be booked only when the processor has reported that the cash was given. If the report is missing or unclear, then the module **MUST** enquire, and the reservation **MUST** stay until the outcome is known. | F, C | High | WIP |
| `CRD-085` | The customer **MUST** be able to cancel an order until the machine has asked for it. A cancelled or ended order **MUST** free its reservation exactly once. | F, E | High | WIP |
| `CRD-086` | An order **MUST** count in the limits for cash of the customer and **MUST** be decided by `risk` like a withdrawal with a card. | I | High | WIP |

**How it works.** An order is `quoted` by `card.PrepareCash`, confirmed by the person with the act `cash_out` in `movement.Submit`, `ready` when its code was shown, `asked` when a machine got its yes, and then `given` or `not_given`. Before a machine has asked it can be `cancelled`, `expired` or `locked`. A person has one open order at a time.

| Decision | Why | Open |
|---|---|---|
| The machine asks with the number of the order, 9 random digits, and the code, 6 digits. No telephone number is typed | The processor learns nothing about the person, and nobody who knows a telephone number can lock out its owner. "An unknown customer" in `CRD-082` is an unknown number | — |
| The code is made when the movement is `authorised`. The same request shows it again, because its answer may have been lost; every other request is refused | `CRD-081` | — |
| Kept is an HMAC-SHA-256 over order and code with a key of its own | Six digits behind a plain hash are guessed in a moment | — |
| Wrong codes of a person count across their orders within `card.cashAttemptWindow`; every no counts for the machine. A machine above its number gets a no to everything | A new order gives no new attempts | — |
| A question of the processor is kept with a keyed hash of its content and its answer. A yes needs an order that the same transaction moves to `asked`; the database holds one yes for each order | `CRD-083` | — |
| `movement` hears once how the order ended: what was given is captured and the rest freed, or all is freed. The word is repeated until it is taken, with the same key and content | `CRD-084`, `CRD-085` | — |
| A report that says something else than an earlier one, or more than was reserved, changes nothing and raises `card.cashContradiction` | Nobody's money moves on a contradiction | — |
| Limits and the decision of `risk` are those of `card_withdrawal` in `movement`, taken when the person submits the quote | `CRD-086` | — |
| The function is off until `card.cashPartner` names the processor of the machines. The yes also needs the permit `card` of the guard, which rests on the confirmation of the order | Deny by default | The guard takes this confirmation as the ground of the permit |

## 6. Operations

Staff operations carry the permission of §10.

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `card.List`, `card.Get` | `customer`, `staff` | Cards, state, controls, payments | `session`, `permission` |
| `card.GetMasked` | `system` (`messages`) | Kind and last four digits of one card by its ID, nothing else | `none` |
| `card.Request` | `customer` | Ask for a card | `approve` |
| `card.Activate` | `customer` | Activate a physical card | `approve` |
| `card.Freeze` | `customer`, `system` (`trust`) | Freeze | `session` |
| `card.Unfreeze` | `customer` | Lift a freeze | `approve` |
| `card.Replace` | `customer`, `staff` | Loss, theft, damage | `approve`, `session` for loss and theft, `permission+reason` |
| `card.Cancel` | `customer`, `staff` | End a card | `approve`, `permission+reason` |
| `card.SetControls`, `card.SetLimits` | `customer` | Controls, shops, limits | `session`, `approve` to widen |
| `card.StartPinChange`, `card.StartDetailsView` | `customer` | Session of the processor component | `approve` |
| `card.StartWalletProvisioning` | `customer` | Add to the phone wallet | `approve` |
| `card.ListTokens` | `customer`, `staff` | Tokens of a card | `session`, `permission` |
| `card.ListAuthorisations` | `staff` | Authorisations of a card with decision, reason, hold and state; open debts | `permission` |
| `card.RemoveToken` | `customer`, `staff` | Remove a token | `session`, `permission+reason` |
| `card.ListRecurring`, `card.BlockMerchant` | `customer` | Stored-card shops | `session` |
| `card.AnswerOnlineApproval` | `customer` | Approve, decline, "not me" | `session`, `approve` to approve |
| `card.RaiseDispute`, `card.AddDisputeEvidence`, `card.WithdrawDispute` | `customer` | Disputes | `session` |
| `card.PrepareTopUp` | `customer` | Quote a top-up by an outside card | `session` |
| `card.PrepareCash` | `customer` | Quote an order of cash for a code; the person submits the quote | `session` |
| `card.ShowCashCode` | `customer` | The code of the confirmed order, once | `session` |
| `card.ListCashOrders` | `customer` | Own orders of cash | `session` |
| `card.ListForeignPayments` | `customer` | Own payments in another currency with both amounts, rate, fee and margin, and their cost in a period (`CRD-066`) | `session` |
| `card.CancelCash` | `customer` | End an order until a machine has asked for it | `session` |
| `card.Block`, `card.ReleaseActivation` | `staff` | Block; reset attempts | `permission+reason` |
| `card.Unblock` | `staff` | Lift | `four-eyes+reason` |
| `card.HandleAuthorisation`, `card.HandleReversal`, `card.HandleClearing` | `connector` | Authorisation traffic, including stand-in reports | `none` |
| `card.HandleCashRequest`, `card.HandleCashReport` | `connector` | A machine asks for cash with a code; what it gave | `none` |
| `card.HandleOnlineApprovalRequest`, `card.HandleStateChange`, `card.HandleTokenChange`, `card.HandleDisputeChange` | `connector` | Other callbacks | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `card.issued` | A card was issued | Card ID, holder, kind, form |
| `card.activated` | Activated | Card ID, holder |
| `card.frozen`, `card.unfrozen` | Freeze set or lifted | Card ID, holder, reason |
| `card.blocked` | Blocked or unblocked | Card ID, holder, reason, state |
| `card.replaced`, `card.cancelled` | Old card ended | Card ID, holder, new card ID, reason |
| `card.deliveryChanged` | Tracking changed | Card ID, holder, tracking state |
| `card.activationDue` | Reminder before cancelling | Card ID, holder, last date |
| `card.expiring` | Renewal started | Card ID, holder, month |
| `card.controlsChanged` | Controls or limits changed | Card ID, holder, control codes, who |
| `card.tokenChanged` | A phone wallet or shop has got or lost its own number for the card | Card ID, holder, kind of holder, name of the wallet or shop, state |
| `card.paymentRefused` | Authorisation refused | Card ID, holder, amount, reason code |
| `card.debtBooked` | Missing part booked to `1320` | Card ID, holder, amount |
| `card.onlineApprovalRequested` | Online approval needed | Approval ID, card ID, holder, amount, deadline |
| `card.fraudSuspected` | "This was not me" | Card ID, holder, approval ID |
| `card.cashGiven` | A machine gave the cash of an order | Order ID, holder, amount |
| `card.cashEnded` | An order with reserved money ended without cash | Order ID, holder, amount, reason |
| `card.disputeRaised`, `card.disputeChanged` | Dispute raised or changed | Request ID, movement ID, holder, amount, state |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1900` | `CARD_STATE` | The state does not allow the action | This is not possible for this card now |
| `WLT-1901` | `CARD_COUNT` | Too many live cards | The largest number of cards, with the list |
| `WLT-1902` | `CARD_NOT_OFFERED` | Product, level or funding does not allow it | This card is not available, with how to qualify |
| `WLT-1903` | `NAME_ON_CARD` | Name not one of the permitted forms | Choose one of the names shown |
| `WLT-1904` | `DELIVERY_PLACE` | Address not verified or branch unknown | Choose a verified address or a branch |
| `WLT-1905` | `ACTIVATION_FAILED` | Digits or card read do not match | The card could not be activated, with attempts left |
| `WLT-1906` | `ACTIVATION_LOCKED` | Too many failures | Contact the bank to activate the card |
| `WLT-1907` | `CARD_BLOCKED` | Freeze lifted on a blocked card | The bank blocked this card, with contact |
| `WLT-1908` | `PROCESSOR_UNAVAILABLE` | No confirmation from the processor | The change was not made. Try again later |
| `WLT-1909` | `SESSION_ENDED` | Secure session used or expired | Open the details again |
| `WLT-1910` | `CARD_LIMIT_MAX` | Limit above the maximum | The largest limit |
| `WLT-1911` | `SWITCH_ON_WAITING` | A switch-on is waiting | The time from which it applies, with cancel |
| `WLT-1912` | `APPROVAL_CLOSED` | Online approval expired or answered | The payment was not confirmed. Start it again in the shop |
| `WLT-1913` | `DISPUTE_NOT_ALLOWED` | Too late or payment not completed | This payment cannot be disputed, with contact |
| `WLT-1914` | `DISPUTE_EXISTS` | A dispute is open | A dispute exists, with its state |
| `WLT-1915` | `EVIDENCE_INVALID` | File type, size or count not accepted | The accepted files |
| `WLT-1916` | `WALLET_PROVISIONING` | Card or phone cannot take the token | The card cannot be added on this phone |
| `WLT-1917` | `OUTSIDE_CARD_REFUSED` | Name mismatch or card refused | This card cannot be used. A card in the own name is needed |
| `WLT-1918` | `TOPUP_LIMIT` | A top-up limit would be exceeded | What is still possible, and from when more |
| `WLT-1919` | `CARD_DEBT` | A new card or widening while a debt is open | The amount owed, with pay action |
| `WLT-1920` | `GUARDIAN_ONLY` | A child widens a control | A parent or guardian must change this |
| `WLT-1921` | `CASH_NOT_OFFERED` | Cash with a code is switched off | This is not available |
| `WLT-1922` | `CASH_AMOUNT` | The amount is no multiple of the smallest note | The machine cannot give this amount. Choose another one |
| `WLT-1923` | `CASH_ORDER_CLOSED` | The order has ended, its code was shown, a machine has asked for it, or another order is open | This order has ended or its code was shown |
| `WLT-1924` | `CASH_NOT_RESERVED` | The code is asked for before the money is reserved | Confirm the order first |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `card.maxPerPerson` | 5 | 1–20 | Institution, Product | Four-eyes |
| `card.requestLifetime` | 24 h | 1 h–7 d | Institution | Live |
| `card.activationReminder` | 30 d | 7–59 d | Institution | Live |
| `card.activationLifetime` | 60 d | 30–180 d | Institution | Four-eyes |
| `card.activationAttempts` | 3 | 1–5 | Institution | Four-eyes |
| `card.renewalLead` | 45 d | 14–90 d | Institution, Product | Live |
| `card.secureSessionLifetime` | 60 s | 30–120 s | Installation | Restart |
| `card.singleUseLifetime` | 24 h | 1 h–7 d | Product | Four-eyes |
| `card.limitDefaults` | per product | not above the country pack | Product, Customer | Four-eyes |
| `card.branches` | none | codes of branches, up to 1,000 | Institution | Four-eyes |
| `card.delayedCategories` | gambling | any list, not less than the country pack | Country, Institution | Four-eyes |
| `card.categoryUnlockDelay` | 24 h | country minimum – 72 h | Country, Institution | Four-eyes |
| `card.temporaryMaxDuration` | 30 d | 1–90 d | Institution | Live |
| `card.authorisationDeadline` | 800 ms | 300–2,000 ms | Installation | Restart |
| `card.holdLifetime` | 7 d | 1–30 d | Institution, Product | Four-eyes |
| `card.holdLifetimeLong` | 30 d | 7–30 d, not above `ledger.holdMaxLifetime` | Institution | Four-eyes |
| `card.longHoldCategories` | hotels, car hire | any list | Institution | Four-eyes |
| `card.clearingTolerance` | 20% | 0–100% | Institution, Product | Four-eyes |
| `card.standInPaymentMax`, `card.standInDayMax` | 0 | not above the card limits | Institution, Product | Four-eyes |
| `card.onlineApprovalLifetime` | 5 min | 1–10 min | Institution | Live |
| `card.onlineFallback` | `refuse` | `refuse`, `device_of_processor`, `sms_code` | Country, Institution | Four-eyes |
| `card.disputeWindow` | 120 d | 30–540 d, not below the country value | Country, Institution | Four-eyes |
| `card.evidenceReminder` | 3 d | 1–10 d | Institution | Live |
| `card.provisionalCredit` | off | off, or 0–30 bd after raising | Country, Institution | Four-eyes |
| `card.provisionalDebitNotice` | 10 d | 1–30 d, not below the country value | Country, Institution | Four-eyes |
| `card.topupDayMax`, `card.topupCardMax` | product value | not above the country pack | Country, Institution | Four-eyes |
| `card.newCardWaiting` | 48 h | 0–7 d | Institution | Four-eyes |
| `card.cashPartner` | none | ID of a partner | Institution | Four-eyes |
| `card.cashLifetime` | 24 h | 10 min–72 h | Institution | Four-eyes |
| `card.cashStep` | 50 in the main unit | 1 in the main unit up to the largest amount in cash | Institution | Live |
| `card.cashAttempts` | 3 | 1–5 | Institution | Four-eyes |
| `card.cashMachineAttempts` | 10 | 3–100 | Institution | Four-eyes |
| `card.cashAttemptWindow` | 1 h | 10 min–24 h | Institution | Four-eyes |
| `card.cashReportTime` | 5 min | 1–60 min | Installation | Live |
| `card.newCardMax` | product value | 0 to `card.topupCardMax` | Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.card.view` | Read cards, controls, authorisations and debts | `card.List`, `Get`, `ListTokens`, `ListAuthorisations` |
| `wallet.card.block` | Block a card, remove a token | `card.Block`, `RemoveToken` |
| `wallet.card.unblock` | Prepare or approve lifting a block | `card.Unblock` |
| `wallet.card.manage` | Replace or cancel a card, release activation | `card.Replace`, `Cancel`, `ReleaseActivation` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `cards` / `list` | All cards with state | signed in, feature `cards` | No card: offer to request |
| `cards` / `card` | One card and its actions | signed in, holder or controller | Frozen, blocked, waiting for activation, debt |
| `cards` / `controls` | Switches, limits, regions, categories, shops | signed in | Switch-on waiting with time and cancel; processor unreachable |
| `cards` / `request` | Choose kind, design, name, place, fee | signed in | Not offered |
| `cards` / `activate` | Activate | signed in | Attempts used up |
| `cards` / `details` | Details and PIN in the processor component | secure page | Session ended |
| `cards` / `online_approval` | Approve an online payment | signed in | Expired, already answered |
| `cards` / `dispute` | Questions, evidence, progress | signed in | Window passed |
| `cards` / `topup` | Amount and outside card | signed in | Card refused |

**`card`.** Top to bottom: card picture with design, last four digits and state badge (`MaskedText`); buttons freeze or unfreeze, details, PIN, add to phone wallet; for credit cards limit, used, minimum payment and due date (`MoneyText`) with "repay"; delivery `StatusTimeline` for physical cards; payments as `InfiniteList` of `TransactionListItem`, a refused one with its reason and fix button ("abroad is switched off — switch on for 24 hours?"); replace and cancel.

**`controls`.** `SettingsList` of switches; three limits with `AmountInput` and the maximum shown; categories; shops that store the card; temporary permission with `DualCalendarDatePicker`. A widening change opens the approval screen.

**`online_approval`.** Shop, amount with currency, rate and country, countdown; buttons approve (approval screen), decline, "This was not me". Text states that approving pays.

**`dispute`.** `WizardForm` with at most 6 questions, `FileUploader`, then `StatusTimeline` with the deadline.

**USSD:** menu "Block a card": choose by last four digits. The module calls `card.Freeze` at once, without a PIN, because a thief gains nothing from it. Unfreezing and a new card after loss or theft (`card.Replace`) are asked for in the app, at a branch or through the help line.

## 12. Portal pages

Card search and detail with block and release, authorisations and debts, processor health: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `CRD-001/a` | A dispute answer holding a 16-digit number with a valid check digit | It is sent | `WLT-0002`; the number is in no table and no log |
| `CRD-003/a` | A details session opened 61 s ago | The component is opened | `WLT-1909` |
| `CRD-010/a` | A person with 5 live cards and `card.maxPerPerson` 5 | A sixth is requested | `WLT-1901`; no call to the processor |
| `CRD-014/a` | A request whose answer was lost | It is sent again with the same key | One card; `IssueCard` carried one unique key |
| `CRD-021/a` | A card in `sent` with 2 failed attempts | Wrong digits are given | `WLT-1906`; the right digits are then also refused |
| `CRD-022/a` | A card dispatched on 1 March, never activated | 61 days pass | It is `cancelled` at the processor |
| `CRD-025/a` | A card reported stolen, later found | The holder tries to unfreeze it | `WLT-1907`; it stays `blocked`, then `replaced` |
| `CRD-032/a` | The processor is down | Abroad is switched on | `WLT-1908`; abroad stays off. Switching off would be kept |
| `CRD-034/a` | Gambling blocked | The holder switches it on at 10:00 and pays at 12:00 | Refused with reason `category`; from 10:00 the next day it is approved |
| `CRD-041/a` | Balance 100.00, an authorisation of 60.00 approved | The same request arrives again | Approved again; one hold of 60.00 |
| `CRD-040/a` | Balance 100.00 | Two authorisations of 60.00 arrive at the same moment | One is approved, one refused with `funds` |
| `CRD-045/a` | A hold of 50.00, tolerance 20% | 58.00 is cleared | One movement of 58.00; no alert |
| `CRD-045/b` | A hold of 50.00 | 40.00 is cleared | 40.00 is booked, 10.00 released, authorisation `cleared` |
| `CRD-047/a` | Balance 20.00 and no authorisation | A clearing of 35.00 arrives | 20.00 is taken, 15.00 booked to `1320`, `card.debtBooked` |
| `CRD-048/a` | A debt of 15.00 | 100.00 arrives in the wallet twice reported | 15.00 is recovered once; the debt is `repaid` |
| `CRD-050/a` | Two stand-in payments decided at 09:00 and 09:05 | The later report arrives first | They are booked in the order 09:00, 09:05 |
| `CRD-061/a` | An online approval of 200.00 | It is approved after 5 min 1 s | `WLT-1912`; the processor received a decline |
| `CRD-062/a` | A waiting approval | The holder chooses "This was not me" | Declined, card `frozen`, `card.fraudSuspected` |
| `CRD-070/a` | An open dispute on a payment | A second is raised | `WLT-1914` |
| `CRD-074/a` | A dispute `won` | The result is reported twice | One `chargeback` movement |
| `CRD-075/a` | A top-up whose callback is lost | The enquiry shows success | The wallet is credited once |
| `CRD-077/a` | One active card and a debt of 15.00 | Closing is requested | Both are listed as obligations |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Card data stays with the processor | Keeps the system outside the scope of card data rules | New decision record |
| Card limits of the holder live in this module, bank limits in `pricing` | Card controls must be decided per card and also given to the processor | Change `pricing-limits` to scope limits by card |
| Freezing and restricting need only a session; widening needs an approval | A person in danger must act at once; an intruder must not widen | `CRD-031` |
| A single-use card is cancelled even when its payment is reversed | A card number seen once must not live on | `CRD-017` |
| A late clearing is always booked and becomes a debt | The scheme obliges the issuer to pay | — |
| Provisional credit is taken back by an ordinary `card_payment` movement | Only delivered movement types are used | New movement type in `movement` |
| SMS alone is never a default for online approval | SIM takeover | `card.onlineFallback` with the country pack |
| The documents of a dispute do not travel with it: staff are told (`card.evidenceByHand`) and hand them in at the processor | The documents lie in the store of files, which `service` does not read | `CRD-072` |
| What is set at the processor is sent under a new key each time; only what makes something new (a card, a dispute, an answer to an approval) keeps its key | The first answer to an old key would stand for a state that was changed since | `CRD-014` |
| The processor knows a holder by a keyed hash of the party, made for it alone | No other system outside can join what two of them know | — |
| A repeat of a request or replacement goes on with the same card; its answer is kept after the steps at the processor | A repeat never makes a second card, also after a stop | `CRD-014` |
| A yes that is not written in time is reversed and never sent, unless a repeat of the call was already told yes | A late approval must not exist on one side only | `CRD-042` |
| A reversal of an unknown authorisation is refused, so that the processor sends it again | Nothing is released on a guess | `CRD-044` |
| A child reports a loss at once and gets no new card; widening and lifting by a controller need the guardian right of today | A former guardian has no say | `CRD-018` |
| Listing a category as blocked cancels its waiting switch-on | Cancelling restricts, so a session is enough | `CRD-034` |
| The fee in the request is exactly the fee of the product | What is approved is what was shown | `CRD-013` |
| A freeze by the processor is a block of the issuer | The holder cannot lift it | `CRD-029` |
| An activation attempt counts before the processor is asked, also without an answer | Guesses at once or lost answers gain nothing | `CRD-021` |
| Cash, by kind or by channel, needs the cash switch; abroad is every other country than that of the institution | Stricter reading | `CRD-030` |
| Day and month of a card limit are those of the calendar of the institution, in the zone of its configuration port; an unknown zone refuses | The request never says when it is | `CRD-030` |
| The hold of a yes that was told to a repeat stays when the first call is late; every other late hold is released | The processor has a yes and counts on the money | `CRD-042` |
| A renewal that was cancelled is not asked for again | The holder has said no | `CRD-027` |
| Numbers as well as texts are read for card numbers; a large amount with a valid check digit is refused | `CRD-001` says any input | `CRD-001` |
| A clearing in another currency than the card, of zero or less, for a card that is not prepaid, or with a known reference and other content is refused and alerted | Money is not booked on a guess | `CRD-047` |
| A clearing for a reversed, refused or cleared authorisation is booked anew and alerted; one above the tolerance is booked and alerted | The scheme obliges the issuer to pay; staff look | `CRD-045` |
| A stand-in report is recorded and booked by the next run, oldest decision first; a run stops at the first without an answer. It carries `decided_at` | Order of decisions | `CRD-050` |
| A stand-in report outside the limits or on a stopped card is booked and alerted | `CRD-050` obliges to book | `CRD-049` |
| A stand-in that cannot be held is booked at once, what is missing as a debt; its reversal is left to staff, with an alert | Nothing is given back on a guess | `CRD-050` |
| `card.onlineApprovalRequested` names no shop yet: the table of §7 gives the event no such content | The generator refuses content that the table does not name; `CRD-060` asks for the shop, so it stays `WIP` | Add the shop to the table of §7 |
| Approving an online payment repeats the amount and the shop that were shown; both must match | The approval covers exactly them | `CRD-060` |
| A fallback method that does not confirm, or one that is not permitted, declines | No silent yes | `CRD-063` |
| Only shops with two or more online payments are listed, the next amount and date from the last two | A shop is not guessed to store a card from one payment | `CRD-067` |
| A token that is removed never returns; a lost or replaced phone removes all tokens of the holder | A token is bound to one device | `CRD-064` |
| The cost of a payment in another currency is written when it is cleared: both amounts and the fee come from the processor, and the rate follows from them. The margin is what was paid above the mid rate that `pricing.GetRates` publishes when the job compares it, at most 48 hours later; without that rate the margin is shown as unknown and never as zero | The usual measure for the cost of card payments in another currency is the distance to a published reference rate (Regulation (EU) 2021/1230, Article 4) | `CRD-066` |
| A dispute that was decided, or gave money, is not raised again; one for a movement that is not a cleared payment of the card is refused | Nothing is refunded twice | `CRD-070` |
| A withdrawn dispute takes a provisional credit back like a lost one | No money for a claim that was dropped | `CRD-073` |
| `card.topupCardMax` counts for one outside card and day; both top-up maxima are 0 until set; the day begins up to a quarter hour early | Stricter reading | `CRD-076` |
| A top-up is credited only after an enquiry confirms it; a payment that the processor takes back later is not handled | No requirement or movement type names it | `CRD-075` |
| Closing and obligations are methods of the module; an unknown used credit is listed as an obligation | Unknown stays unknown | `CRD-077` |
| `card.GetMasked` is a read beside the calls of the [module map](../module-map.md), not a call: `cards` reaches `messages` through `movement` and `identity`, so a call would close a cycle (`ARC-004`). It answers kind and last four digits, the digits absent while the card has none | No cycle, and no other operation is opened | Module map and §6 |
| The card pages offer no phone wallet, no file for a dispute and no activity list; details and PIN only start the sealed session | The platform function or the answer in the module's shape is missing; a page says so and does nothing | Build the element from the platform's widget and test it on a device |
| Each product is a document `card_products` of its own name with kind, forms, lowest level, fee, largest limits and switches; every switch is stated | A switch that is left out must not be open by accident | `CRD-012`, §2 |

## 15. Refusal reasons of an authorisation

| Reason | Text to the customer, with the action offered |
|---|---|
| `card_state` | The card is frozen or not active. Unfreeze or activate |
| `online`, `abroad`, `contactless`, `cash_machine`, `magnetic_stripe` | The use is switched off. Switch on, for 24 hours or for good |
| `category`, `merchant_blocked` | The shop or its kind is blocked. Change the controls |
| `region` | Not allowed in this country. Add a temporary permission |
| `limit_payment`, `limit_day`, `limit_month` | A card limit is reached. Change the limit |
| `bank_limit` | A limit of the bank is reached. See the limits |
| `funds` | Not enough money. Add money |
| `debt` | An amount is owed. Pay it |
| `risk` | The payment could not be made. Contact the bank |
| `system` | The payment could not be made. Try again |
