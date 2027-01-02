# Payments (`PMT`)

Everything a customer pays for: bills, prepaid services, airtime and data, government and school fees, and purchases at merchants by code, till number or link. The module knows the billers, checks what is to be paid, prepares the payment and delivers what was bought; the movement engine carries the money.

| | |
|---|---|
| Module | `payments` · prefix `PMT` · risk High |
| Depends on | `movement`, `merchants`, `connectors` (biller), `wallets`, `parties`, `messages`, `reach` (blocked categories), `configuration` |
| Used by | `business`; `support`, `insights` and `messages` through events |
| Package and schema | `wallet/backend/modules/payments`, package `payment`, schema `payment` in `core` |
| Errors | `WLT-1850` to `WLT-1899` |

## 1. Scope

**In:** biller catalogue, reference and bill checks, preparation of the types `bill_payment`, `prepaid_purchase`, `airtime_purchase` and, for the paying customer, `merchant_payment`, tokens and official receipt numbers, saved billers, reminders, automatic payment, favourites, service level of billers, the plugin `pay`.
**Out:** states of payments and approval (`movement`), merchants, tills, codes, links and refunds (`merchants`), fees and limits (`pricing-limits`), the code shown by the customer (`identity`), card and contactless payment (`cards`), settlement with billers (`settlement`), disputes (`support`), transfers to persons (`transfers`).

## 2. Data

No field of this schema holds a name, a phone number, a customer reference or free text in full. Such values are stored in the vault by `parties`; this schema holds the reference (`xac_…` or `nte_…`), a masked value and a keyed hash.

### 2.1 `biller`

| Field | Type | Notes |
|---|---|---|
| `id` | `bil_` ID | |
| `source` | `connector`, `institution` | |
| `external_code`, `catalogue_version` | text | Version of the import or of the configuration document |
| `ussd_code` | digits | Unique in the institution |
| `name`, `region`, `opening_hours` | per language; codes; hours | |
| `logo`, `category` | file reference, code | Categories include government, tax and school |
| `kind` | `bill`, `prepaid`, `airtime`, `data` | |
| `fields` | list | §2.2 |
| `amount_rule` | `fixed`, `range`, with `minimum`, `maximum`, `partial_allowed`, `overpay_allowed` | |
| `fee_rule_ref` | code | Read by `pricing` |
| `reads_bill`, `returns_token`, `returns_official_receipt`, `name_check` | boolean | |
| `state` | `active`, `disturbed`, `stopped` | §3.1 |
| `state_reason`, `state_set_by` | code; `staff`, `measurement`, `catalogue` | |

### 2.2 `biller_field` and `product`

| Field | Type | Notes |
|---|---|---|
| `field.key`, `field.label` | text; per language | |
| `field.type`, `field.length` | `digits`, `text`, `period`, `choice`; minimum and maximum | |
| `field.check_rule` | `none`, `luhn`, `mod97`, `mod11`, `prefix`, `choices` | Fixed list |
| `field.example_picture` | file reference | Where the value stands on a paper bill |
| `field.identifies` | boolean | Part of the customer reference |
| `product.id`, `product.biller_id`, `product.name`, `product.price`, `product.validity` | | Bundle or fixed item |
| `product.state` | `offered`, `withdrawn` | |

### 2.3 `bill_lookup`

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id`, `biller_id` | | |
| `reference_ref`, `reference_hash`, `reference_masked` | `xac_`, bytes, text | |
| `customer_name_masked` | text | Already masked by the module before storing |
| `bill_no`, `amount_due`, `due_date` | text, `Money`, date | Empty where the biller cannot read bills |
| `checked_at`, `expires_at` | instant | |

### 2.4 `purchase`

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id`, `acting_for` | UUID, `pty_` | One per prepared payment |
| `asked_by` | `pty_` | Who served at the outlet whose float pays; the check of the bill is theirs |
| `kind` | `bill`, `prepaid`, `airtime`, `data`, `merchant` | |
| `biller_id`, `product_id`, `lookup_id` | | For all but merchant |
| `merchant_id`, `shop_id`, `till_id`, `code_id` | `mer_`, `sto_`, `til_`, `qrc_` or `lnk_` | For merchant |
| `target_ref`, `target_hash`, `target_masked` | | Number credited or customer reference |
| `bill_key` | bytes | Hash of biller, reference and bill number; without a number, of biller, reference, due date and amount |
| `amount`, `tip`, `note_ref` | `Money`, `Money`, `nte_` | |
| `quote_id`, `quote_expires_at`, `movement_id` | | |
| `state` | `prepared`, `submitted`, `succeeded`, `failed`, `abandoned` | §3.2 |
| `official_receipt_no`, `biller_ref` | text | |

### 2.5 `token`

| Field | Type | Notes |
|---|---|---|
| `purchase_id` | UUID | |
| `state` | `awaited`, `ready`, `missing` | §3.3 |
| `token` | text, `secret` | Encrypted |
| `units`, `deductions` | number with unit; list of code and `Money` | Deductions for debts and tax |
| `attempts`, `next_attempt_at`, `ready_at`, `delete_after` | | |

### 2.6 `saved_biller`, `auto_pay`, `auto_pay_run`, `favourite`

| Field | Type | Notes |
|---|---|---|
| `saved.id` | `sbl_` ID | Unique per party, biller and reference hash |
| `saved.nickname_ref`, `saved.reference_ref`, `saved.reminders` | `nte_`, `xac_`, boolean | |
| `auto.saved_id`, `auto.source`, `auto.amount_limit`, `auto.approval_id` | | The approval of the set-up (`MOV-053`) |
| `auto.state`, `auto.failures_in_row` | `active`, `paused`, `cancelled` | §3.4 |
| `run.auto_id`, `run.bill_key` | | Unique together |
| `run.state` | `noticed`, `skipped`, `submitted`, `paid`, `failed` | §3.5 |
| `run.pay_date`, `run.amount`, `run.attempt`, `run.movement_id`, `run.reason` | | |
| `favourite.party_id`, `favourite.number_ref`, `favourite.hash`, `favourite.nickname_ref`, `favourite.operator_code` | | Airtime and data |

### 2.7 `debit_payee`, `debit`

| Field | Type | Notes |
|---|---|---|
| `debit_payee.party_id`, `payee_id_hash`, `name`, `mandate_id`, `state` | ID, hash, text, `mnd_` ID or empty, `asked`, `allowed`, `blocked` | One row for each payee of a customer |
| `debit_choice.party_id`, `mode` | ID, `all`, `named_only`, `off` | Own choice of the customer (`PMT-083`) |
| `debit.id`, `external_ref`, `payee_id_hash`, `mandate_ref`, `amount`, `day` | UUID, text, hash, text, `Money`, date | `external_ref` is unique for the network |
| `debit.state` | `announced`, `executed`, `refused`, `given_back` | Final: `refused`, `given_back`. `executed` becomes final when it can no longer be taken back |
| `debit.movement_id`, `return_movement_id`, `reclaim_until` | `mov_` ID, `mov_` ID or empty, date | |

### 2.8 `program`, `program_payment`

`program` is keyed by its mandate and keeps the party, the name, the public key, the source, the amounts, the period, the merchants, the last day, the approval and the state `active` or `ended`; its bounds never change. `program_payment` keeps the order as the program has signed it, one row for each number of an order, with its state: `waiting` (for the person), `accepted`, `sending`, `paid` or `refused` with a reason (`declined`, `no_answer`, `not_approved`, `no_funds`, `refused`, `failed`, `cancelled`, `expired`, `ended`). `paid` and `refused` are final.

## 3. States

### 3.1 Biller

```mermaid
stateDiagram-v2
  [*] --> active
  active --> disturbed
  disturbed --> active
  active --> stopped
  disturbed --> stopped
  stopped --> active
```

| From | To | When |
|---|---|---|
| — | `active` | Imported or published |
| `active` | `disturbed` | Measurement passed the threshold, or staff set it |
| `disturbed` | `active` | Measurement recovered (only if set by measurement), or staff set it |
| `active`, `disturbed` | `stopped` | Staff, or the biller left the catalogue |
| `stopped` | `active` | Staff, or the biller returned to the catalogue (only if stopped by the catalogue) |

No state is final; a biller is never deleted.

### 3.2 Purchase

```mermaid
stateDiagram-v2
  [*] --> prepared
  prepared --> submitted
  prepared --> abandoned
  submitted --> succeeded
  submitted --> failed
  succeeded --> [*]
  failed --> [*]
  abandoned --> [*]
```

| From | To | When |
|---|---|---|
| — | `prepared` | A quote was returned |
| `prepared` | `submitted` | The first event of a movement with this quote arrives |
| `prepared` | `abandoned` | The quote expired and no movement exists for it |
| `submitted` | `succeeded` | `movement.completed` |
| `submitted` | `failed` | `movement.failed`, `refused`, `cancelled` or `expired` |

`succeeded`, `failed` and `abandoned` are final. A pending movement leaves the purchase `submitted`.

### 3.3 Token

```mermaid
stateDiagram-v2
  [*] --> awaited
  awaited --> ready
  awaited --> missing
  missing --> ready
  ready --> [*]
```

| From | To | When |
|---|---|---|
| — | `awaited` | The payment of a biller that returns a token completed |
| `awaited` | `ready` | The token was received |
| `awaited` | `missing` | Not received within `payment.tokenAlertAge` |
| `missing` | `ready` | Received later; `ready` is final until deletion |

### 3.4 Automatic payment

```mermaid
stateDiagram-v2
  [*] --> active
  active --> paused
  paused --> active
  active --> cancelled
  paused --> cancelled
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | Set up with an approval |
| `active` | `paused` | By the customer, repeated failures, or a stopped biller |
| `paused` | `active` | By the customer |
| `active`, `paused` | `cancelled` | By the customer, removal of the saved biller, or closing of the party; final |

### 3.5 Automatic payment run

```mermaid
stateDiagram-v2
  [*] --> noticed
  noticed --> skipped
  noticed --> submitted
  noticed --> failed
  submitted --> paid
  submitted --> noticed
  submitted --> failed
  skipped --> [*]
  paid --> [*]
  failed --> [*]
```

| From | To | When |
|---|---|---|
| — | `noticed` | A bill within the limit was found and the notice sent |
| `noticed` | `skipped` | By the customer, or the bill was paid otherwise |
| `noticed` | `submitted` | The pay date is reached |
| `noticed` | `failed` | The amount is now above the limit or the biller is stopped |
| `submitted` | `paid` | The movement completed |
| `submitted` | `noticed` | Refused for missing funds with a retry time left |
| `submitted` | `failed` | Any other refusal or failure, or no retry time left |

## 4. How a bill is paid

```mermaid
sequenceDiagram
  participant P as Plugin pay
  participant Y as payments
  participant B as biller connector
  participant M as movement
  P->>Y: payment.GetBill
  Y->>B: ValidateReference, GetBill
  Y-->>P: masked name, amount, due date
  P->>Y: payment.PrepareBill
  Y->>M: movement.Quote
  P->>M: movement.Submit or movement.ApproveWithPin
  M->>B: PayBill
  M-->>Y: movement.completed, failed or pending
  Y->>B: GetPayment (token, receipt number)
```

The engine sends the payment to the biller. The module connects the movement to its purchase by the quote ID carried by the movement events, and reads the token and receipt number with `biller.GetPayment`.

## 5. Requirements

### 5.1 Catalogue

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-001` | The module **MUST** import billers and products with `biller.ListBillers` and `biller.ListProducts` every `payment.catalogueRefresh` as a new catalogue version; prepared payments keep the version they were made with. | C, I | Medium | WIP |
| `PMT-002` | If an import fails, is empty, or would stop more than `payment.catalogueMaxRemoval` of the billers, then the module **MUST** keep the previous version and alert staff. | F, C | High | WIP |
| `PMT-003` | The billers of the institution **MUST** be documents of `configuration` with all fields of §2.1 and §2.2; a document with a check rule outside the list, a missing language or a duplicate `ussd_code` **MUST** be refused. A new biller **MUST** need no change of code. | U, E | Medium | WIP |
| `PMT-004` | `payment.ListBillers` **MUST** search by name, category and region and find a name with one wrong, missing or swapped letter per word of five letters or more. | U, E | Low | WIP |
| `PMT-005` | A `disturbed` biller **MUST** be marked in the list and on the entry page before anything is entered; a `stopped` or unknown one **MUST** be refused with `WLT-1850`. | E | Medium | WIP |
| `PMT-006` | The module **MUST** measure for each biller the share of confirmed payments, the time to confirm and the missing tokens. When failures pass `payment.billerFailureShare` with at least `payment.billerMinimumSample` payments in `payment.billerWindow`, it **MUST** set `disturbed` and publish `payment.billerFlagged`. | I, F | Medium | WIP |

### 5.2 Checking a bill

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-010` | If an entered value breaks the type, length or check rule of its field, then the module **MUST** refuse with `WLT-1851` naming the field, without calling the biller. | U | Medium | WIP |
| `PMT-011` | Before approval the module **MUST** check the reference with `biller.ValidateReference` and, where the biller can, read the bill with `biller.GetBill`, and return the masked name, amount and due date. | C, E | High | WIP |
| `PMT-012` | If the biller does not know the reference, then the module **MUST** answer `WLT-1852`; if nothing is due, `WLT-1853`; no payment **MUST** be prepared. | C | Medium | WIP |
| `PMT-013` | If the biller does not answer within `payment.lookupTimeout`, then the module **MUST** answer `WLT-1854` and prepare nothing. | F | High | WIP |
| `PMT-014` | A look-up result **MUST** be valid for `payment.billLifetime` and be bound to the party and the quote; a preparation with an older or foreign result **MUST** be refused with `WLT-1855`. | S, I | High | WIP |
| `PMT-015` | If a party makes more reference checks than `payment.lookupLimit`, then the module **MUST** refuse with `WLT-1856`, so that references cannot be searched by trial. | S | High | WIP |
| `PMT-016` | A customer **MUST** be able to report that the name or amount shown is wrong; the module **MUST** store the report with the look-up, publish `payment.billMismatchReported` and not count it as a payment. | E | Low | WIP |

### 5.3 Paying and outcome

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-020` | `payment.PrepareBill` **MUST** call `movement.Quote` and return the quote unchanged with its `content`; the module **MUST NOT** submit a movement for a customer. | C | High | WIP |
| `PMT-021` | If the amount breaks the amount rule, then the module **MUST** refuse with `WLT-1857` and the allowed range; part and over payment only where the biller allows. | U, P | High | WIP |
| `PMT-022` | While a purchase with the same `bill_key` of any party has an unexpired quote or a movement that is not final, another preparation **MUST** be refused with `WLT-1858`; for a biller without bill numbers this applies to the same party only. | P, F | High | WIP |
| `PMT-023` | While the movement is pending, the customer **MUST** see "Pending" with the expected time and the text that nothing must be paid twice. | E, F | High | WIP |
| `PMT-024` | If the biller refuses finally, then the purchase **MUST** become `failed`; the money is free through the failed movement, which also causes the message, and the bill can be paid again. | I, C | High | WIP |
| `PMT-025` | The module **MUST** treat a repeated or late movement event and a repeated answer of `biller.GetPayment` without a second effect. | P, C | High | WIP |
| `PMT-026` | When a payment completes, the module **MUST** publish `payment.billPaid`, store the biller's reference and, where given, the official receipt number of the authority, and show both on the receipt. | E, C | Medium | WIP |

### 5.4 Tokens

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-030` | When a payment to a biller that returns a token completes, the module **MUST** read it with `biller.GetPayment`, store it encrypted, publish `payment.tokenReady` and send it in the inbox and by SMS with `message.Send`. | I, E | High | WIP |
| `PMT-031` | If the biller confirmed but the token is missing, then the module **MUST** ask again after each interval of `payment.tokenRetrySchedule`, show that the token is coming, and never pay again. | F, C | High | WIP |
| `PMT-032` | If the token is still missing after `payment.tokenAlertAge`, then the module **MUST** set `missing`, publish `payment.tokenMissing`, tell the customer and keep asking daily. A dispute is opened from this event without the customer (`SUP-072`). | F | High | WIP |
| `PMT-033` | A token **MUST** be kept for `payment.tokenRetention`, shown large in groups with copy and share, together with units and every deduction. | E, A | Medium | WIP |
| `PMT-034` | `payment.SendToken` **MUST** send the token again by SMS free of charge to the verified number of the owner only; more than `payment.tokenResendLimit` in a day **MUST** be refused with `WLT-1859`, and a token not yet there with `WLT-1860`. | S, I | High | WIP |
| `PMT-035` | Where the biller returns a meter or account holder name, it **MUST** be shown masked and confirmed before approval; a preparation without the confirmation **MUST** be refused with `WLT-1861`. | E, S | High | WIP |
| `PMT-036` | A token **MUST NOT** appear in events, logs or traces. | S | High | WIP |

### 5.5 Saved billers and automatic payment

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-040` | A customer **MUST** be able to save a biller with reference and nickname; saving the same biller and reference again **MUST** return the existing entry. | I, P | Low | DONE |
| `PMT-041` | With reminders on, the module **MUST** publish `payment.billDue` once `payment.reminderLead` before the due date and once on the day, and none for a bill already paid through the module. | F, I | Medium | WIP |
| `PMT-042` | Automatic payment **MUST** be set up only for a biller that reads bills, with an approval of source, biller, reference and upper limit; otherwise `WLT-1862` or `WLT-1863`. Raising the limit or changing the source **MUST** need a new approval. The set-up **MUST** be a mandate (`movement.PutMandate`) and end with `movement.EndMandate`. | S, I | High | WIP |
| `PMT-043` | The module **MUST** announce each automatic payment `payment.autoPayNotice` before the pay date with `payment.autoPayUpcoming`; the customer **MUST** be able to skip it until submission, after which a skip is refused with `WLT-1864`. | E, F | High | WIP |
| `PMT-044` | If a bill is above the limit, when noticed or on the pay date, then the module **MUST NOT** pay any part and **MUST** publish `payment.autoPayFailed`. | U, I | High | WIP |
| `PMT-045` | One bill **MUST** be paid at most once by automatic payment, with a manual payment at the same time, several workers or a crash: the run is unique by `bill_key`, the idempotency key derives from run and attempt, and the bill is read again before submission. | P, F | High | WIP |
| `PMT-046` | If a run is refused for missing funds, then the module **MUST** try again at `payment.autoPayRetryTimes` of that day, then fail it; after `payment.autoPayPauseAfter` failed runs in a row it **MUST** pause the set-up. | F, I | Medium | WIP |
| `PMT-047` | If the outcome of a run is pending, then the module **MUST NOT** make another attempt for that bill. | F | High | WIP |
| `PMT-048` | When `party.statusChanged` to a state other than `active` arrives for the party, the module **MUST** stop all automatic payments and reminders. | I | High | WIP |
| `PMT-049` | As a `ClosureParticipant`, the module **MUST** list as obligations: payments that are not final and prepaid purchases whose token is missing. At closing it **MUST** end automatic payments and reminders and remove saved billers. | I | High | WIP |

### 5.6 Airtime and data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-050` | `payment.PrepareAirtime` **MUST** accept the own or another number, with the operator named by `biller.ValidateReference` and never guessed from the prefix; if none is found, then `WLT-1865`. | C, U | Medium | WIP |
| `PMT-051` | Amounts and bundles **MUST** show price and validity from the catalogue; a withdrawn bundle or changed price **MUST** be refused with `WLT-1866` and the current offer. | C, E | Medium | WIP |
| `PMT-052` | For a number other than the verified number of the customer, the review **MUST** show the number in full and state that the purchase cannot be undone, and preparation without this confirmation **MUST** be refused with `WLT-1867`. | E, S | High | WIP |
| `PMT-053` | If the operator refuses, then the money **MUST** be free at once through the failed movement. An unknown outcome follows `PMT-023` and no second top-up is sent. | C, F | High | WIP |
| `PMT-054` | A customer **MUST** be able to keep up to `payment.favouritesMax` favourite numbers, stored in the vault. | I | Low | DONE |

### 5.7 Merchants, codes and links

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-060` | A scanned code, stored picture, till number or payment link **MUST** be resolved only with `merchant.ResolveCode`, which gives name, category, shop, verified mark and amount; the name shown **MUST** be that answer, never the text inside the code. | C, S | High | WIP |
| `PMT-061` | The shop name **MUST** be shown large and confirmed before approval; a preparation without the confirmation **MUST** be refused with `WLT-1861`. | E | High | WIP |
| `PMT-062` | The review **MUST** warn when the merchant is younger than `payment.newMerchantAge` or unverified, when the name inside the code differs from the registered name, or when it differs from the name the customer entered. | U, E | High | WIP |
| `PMT-063` | If the code is a receive code of a person, then the module **MUST NOT** prepare a merchant payment, **MUST** answer `WLT-1868` and offer a transfer with a warning that this is not a shop. | E, S | High | WIP |
| `PMT-064` | If a code or link is expired, already paid, unknown, or its merchant or shop is not active, then the module **MUST** refuse with `WLT-1869`; a code of an unsupported scheme or one with a web address **MUST** be refused with `WLT-1870` and the address never opened. | U, S, C | High | WIP |
| `PMT-065` | Where the code fixes the amount, a different amount **MUST** be refused with `WLT-1857`; a single-use code **MUST** be paid at most once, also when two customers prepare it together. | P, F | High | WIP |
| `PMT-066` | A tip **MUST** be offered only where the merchant accepts tips, be shown apart from the price in the summary and be at most `payment.tipMax` of it, else `WLT-1871`; a note follows the rule for notes of `party.PutNote`. | U, E | Medium | WIP |
| `PMT-067` | A payment link opened from a message **MUST** open the app, ask for sign-in first where needed, and never a web form that asks for data. | E, S | High | SPEC |
| `PMT-068` | The code shown by the customer **MUST** be made online with `identity.CreatePayerCode` after approval of a ceiling, shown only while the phone is unlocked, removed when its lifetime ends and never stored for offline use. | S, E | High | SPEC |
| `PMT-069` | Where the device, the card feature and the scheme allow contactless payment, the page **MUST** open the card part; this module **MUST NOT** handle card data. | E, S | High | SPEC |

### 5.8 Channels

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-070` | USSD **MUST** offer: bill by biller code, saved billers, airtime, data, merchant by till number and the last token again, with the same checks and confirmations. | E | Medium | WIP |
| `PMT-071` | If a USSD session ends before approval, then nothing **MUST** be paid; if after submission, then result and token **MUST** be sent by message. | F | High | WIP |

### 5.9 Direct debits

A payee charges the account of a customer through a network. The function exists only where `debits.allowed` of the pack and the feature `direct_debit` are on.

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-080` | When a network announces a debit of a payee without a mandate of the customer, the module **MUST** ask the customer to confirm a mandate with payee, largest amount and rhythm (act `mandate`). Without it the debit **MUST** be refused at the network on its day, and the customer **MUST** be told. | E, F | High | WIP |
| `PMT-081` | A debit **MUST** be executed as one `network_debit` movement that names the mandate, and **MUST** be refused if payee, amount, rhythm, number or end do not fit (`WLT-1121`). The same debit of the network **MUST** be executed at most once, however often it arrives. | P, F, S | High | WIP |
| `PMT-082` | Only where `debits.withoutConfirmation` is on, a debit without a mandate of the customer **MUST** be executed in the proof class `debit`, within `payment.debitMax` for each debit and day, and the customer **MUST** receive a message with payee, amount and the ways to block it and to take it back. | E, S | High | WIP |
| `PMT-083` | A customer **MUST** be able to block a payee, to allow only named payees, and to switch debits off completely, at once and with a session only. Allowing again **MUST** need an approval. | E, S | High | WIP |
| `PMT-084` | `payment.ReclaimDebit` **MUST** give back an executed debit completely and without a question within `debits.refundDays`, and an unauthorised one within `debits.unauthorisedMonths`; later it **MUST** be refused with `WLT-1872` and a dispute offered. The payee gets nothing twice: a debit that was given back by the network **MUST NOT** be given back again. | P, F, E | High | WIP |
| `PMT-085` | If the money is missing on the day, then the debit **MUST** be refused at the network with its code, and the customer **MUST** be told before the time of the network, `payment.debitNotice` earlier, when the announced sum is above the balance. | F, E | Medium | WIP |

### 5.10 One payment for several sellers

A shop system that sells for several sellers asks for one payment. The function is off by default ([W-0035](../adr/w-0035-answers-and-four-products.md)).

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-090` | A customer **MUST** be able to pay all sellers of one basket with one confirmation, which **MUST** show each seller by its registered name, the amount of each, the charges and the total. | E, S | High | SPEC |
| `PMT-091` | The parts **MUST** add up to the total in whole minor units. A part, seller or amount that changes after the quote **MUST** need a new confirmation. | P, S | High | SPEC |
| `PMT-092` | The total **MUST** be reserved first; then each part **MUST** be a movement of its own to its seller, with its own receipt, paid at most once, also after a crash. | P, F | High | SPEC |
| `PMT-093` | If a part is refused, then its money **MUST** be freed exactly once, the other parts **MUST** stay, and the customer **MUST** be told which seller was not paid. | F, E | High | SPEC |
| `PMT-094` | A refund **MUST** be started only by the seller of the part and **MUST NOT** exceed what this part has paid. | P, S | High | SPEC |
| `PMT-095` | A seller **MUST** see its own part only, and neither the total nor the other sellers. | S | High | SPEC |
| `PMT-096` | The module **MUST** take a basket only from a shop system that has an agreement for it, and only with sellers that are active and that this agreement names. | S | High | SPEC |

### 5.11 A program that pays for a person

A customer allows a program, for example an assistant, to pay within bounds. The function is off by default ([W-0035](../adr/w-0035-answers-and-four-products.md)).

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PMT-100` | A customer **MUST** be able to allow a program to pay by a mandate with the largest amount of one payment, the largest sum of a period, an end and a list of shops. The mandate **MUST** need `approve+` and **MUST** show all of these. | E, S | High | WIP |
| `PMT-101` | The program **MUST** have a key of its own that the mandate names and **MUST** sign every payment with it. It **MUST NOT** receive or use a PIN, a session or an approval of the person. | S | High | WIP |
| `PMT-102` | A payment outside amount, sum, shop or end of the mandate **MUST** be refused before money moves, also when several arrive at the same moment. | P, S | High | WIP |
| `PMT-103` | Each payment **MUST** name its mandate and **MUST** be decided by `risk` as started by a program; limits of the person **MUST** count it. | I, S | High | WIP |
| `PMT-104` | The person **MUST** be told of each payment, **MUST** see all of them with the program that made them, and **MUST** be able to end the mandate at once with a session only. | E | High | WIP |
| `PMT-105` | Above an amount that the person chooses, a payment **MUST** wait for the approval of the person; without an answer in time it **MUST** be refused. | E, F | High | WIP |
| `PMT-106` | A mandate of a program **MUST NOT** allow a transfer to a person, cash, an exchange, a change of data or a further mandate. | S | High | WIP |

**How it works.** The app shows the terms and the person confirms the mandate with `approve+`: its content holds the name, the key, all amounts, the period, the end and a hash over the sorted list of merchants. The program signs one statement for each payment: mandate, merchant, amount, the number of the order and the end of the signature, at most a day ahead. This module and `movement` check signature and bounds, each for itself; `movement` counts the sum of a period, counted back from the payment, and each order once under the lock of the mandate. One order is one payment: the same order again tells how it stands.

A payment above the amount from which the person decides uses no right of the program. It waits `payment.programAnswerTime`; the person who accepts it gets one quote and approves it like every payment of its own, so the quote does not name the mandate, and the list of the program shows it. One question waits at a time. A mandate that is unknown, a signature that is wrong and a payment outside of the bounds get the same answer, `WLT-1873`.

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `payment.ListBillers`, `ListProducts` | `customer`, `agent`, `business`, `system`, `staff` | Catalogue and search | `session`, `permission` |
| `payment.GetBill`, `ReportBillMismatch` | `customer`, `agent`, `business` | Check reference and bill; report | `session` |
| `payment.PrepareBill`, `PrepareAirtime` | `customer`, `agent`, `business`, `system` | Quote | `session` |
| `payment.PrepareMerchant` | `customer`, `business` | Resolve and quote | `session` |
| `payment.GetToken` | `customer`, `staff` | Token, units, deductions | `session`, `permission+reason` |
| `payment.SendToken` | `customer`, `staff` | Send again by SMS | `session`, `permission+reason` |
| `payment.ListPurchases` | `customer`, `staff` | Own purchases and receipt numbers | `session`, `permission` |
| `payment.SaveBiller`, `ListSavedBillers`, `RemoveBiller`, `SaveFavourite`, `RemoveFavourite` | `customer`, `business` | Saved entries; the list names reminder, automatic payment with its limit, next run and last result | `session` |
| `payment.SetAutoPay` | `customer`, `business` | Set up or change | `approve` |
| `payment.SkipAutoPay`, `PauseAutoPay`, `ResumeAutoPay`, `CancelAutoPay` | `customer`, `business`, `staff` | Manage | `session`, `permission+reason` |
| `payment.ListDebits` | `customer`, `business`, `staff` | Mandates and payees with their state, coming and executed debits | `session`, `permission` |
| `payment.AnswerDebitMandate` | `customer`, `business` | Confirm or decline the mandate of a payee | `approve`, `session` to decline |
| `payment.BlockDebits` | `customer`, `business` | Block a payee, allow only named ones, or switch debits off | `session` |
| `payment.AllowDebits` | `customer`, `business` | Lift a block | `approve` |
| `payment.ReclaimDebit` | `customer`, `business` | Take an executed debit back | `session` |
| `payment.AllowProgram` | `customer` | Let a program pay within bounds | `approve+` |
| `payment.ListPrograms`, `ListProgramPayments` | `customer` | Programs that may pay, and what each has paid or asked for | `session` |
| `payment.AnswerProgramPayment` | `customer` | Accept a payment above the own amount, which gives the quote to approve, or decline it | `session` |
| `payment.EndProgram` | `customer` | End the mandate of a program at once | `session` |
| `payment.PayByProgram` | `public` | A payment that a program has signed; the same order again tells how it stands | `none` |
| `payment.SetBillerState` | `staff` | Mark disturbed, stop, restore | `permission+reason` |
| `payment.GetBillerStatistics` | `staff` | Service level | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `payment.billPaid` | A payment to a biller completed | Purchase ID, biller ID, movement ID, amount |
| `payment.tokenReady` | A token was received | Purchase ID, movement ID, party ID |
| `payment.tokenMissing` | No token after the alert age | Purchase ID, biller ID, movement ID, party ID |
| `payment.billDue` | A reminder is due | Saved biller ID, amount, due date, party ID |
| `payment.autoPayUpcoming` | A payment is announced | Run ID, saved biller ID, amount, pay date, party ID |
| `payment.autoPayFailed` | A run did not pay | Run ID, saved biller ID, reason code, party ID |
| `payment.billerFlagged` | A biller became disturbed by measurement | Biller ID, measure, value |
| `payment.billMismatchReported` | A customer reported a wrong bill | Look-up ID, biller ID |
| `payment.debitAnnounced`, `payment.debitExecuted`, `payment.debitRefused` | A debit was announced, executed or refused | Debit ID, party ID, payee name, amount, day, mandate ID where there is one, reason |
| `payment.programAsked` | A program asks for a payment on which the person decides | Payment ID, mandate ID, party ID, merchant ID, amount, end of the time to decide |
| `payment.programPaid` | A program has paid | Payment ID, mandate ID, party ID, merchant ID, amount |
| `payment.programRefused` | A payment of a program was refused | Payment ID, mandate ID, party ID, merchant ID, amount, reason |

The reason `stopped` of `payment.autoPayFailed` says that a stop order held the run back; such a run counts as no failure and pauses nothing (`TRS-020`).

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1850` | `BILLER_NOT_AVAILABLE` | Stopped or unknown biller | This biller cannot be paid at the moment |
| `WLT-1851` | `REFERENCE_FORMAT` | Field rule broken | The field is marked with its rule |
| `WLT-1852` | `REFERENCE_UNKNOWN` | Biller does not know it | This number was not found |
| `WLT-1853` | `NOTHING_TO_PAY` | No open bill | There is nothing to pay |
| `WLT-1854` | `BILLER_NO_ANSWER` | Check timed out | The biller does not answer. Nothing was charged |
| `WLT-1855` | `BILL_CHECK_EXPIRED` | Result too old or of another party | The bill is read again |
| `WLT-1856` | `TOO_MANY_CHECKS` | Check limit reached | Too many attempts. Try again later |
| `WLT-1857` | `AMOUNT_NOT_ALLOWED` | Breaks the amount rule or the code | The allowed amount |
| `WLT-1858` | `ALREADY_BEING_PAID` | Same bill in progress | This bill is already being paid. Do not pay again |
| `WLT-1859` | `RESEND_LIMIT` | Too many resends | The token is in the app. It can be sent again tomorrow |
| `WLT-1860` | `TOKEN_NOT_READY` | Not yet received | The token is coming and will be sent |
| `WLT-1861` | `CONFIRMATION_NEEDED` | Name of shop or meter not confirmed | Please check the name and confirm |
| `WLT-1862` | `AUTOPAY_NOT_POSSIBLE` | Biller cannot read bills | Automatic payment is not offered for this biller |
| `WLT-1863` | `AUTOPAY_APPROVAL_NEEDED` | Missing approval or outside it | Please approve the automatic payment |
| `WLT-1864` | `RUN_ALREADY_SENT` | Skip after submission | This payment has already been sent |
| `WLT-1865` | `OPERATOR_NOT_FOUND` | No operator for the number | This number cannot be topped up |
| `WLT-1866` | `PRODUCT_CHANGED` | Bundle withdrawn or price changed | The current offer |
| `WLT-1867` | `IRREVERSIBLE_CONFIRMATION` | Other number not confirmed | This cannot be undone. Check the number |
| `WLT-1868` | `PERSONAL_CODE` | Code of a person | This code belongs to a person, not a shop |
| `WLT-1869` | `CODE_NOT_PAYABLE` | Expired, paid, unknown or inactive | This code cannot be paid |
| `WLT-1870` | `CODE_NOT_SUPPORTED` | Other scheme or web address | This code cannot be used here |
| `WLT-1871` | `TIP_NOT_ALLOWED` | Not accepted or too high | The largest tip, or that tips are not accepted |
| `WLT-1872` | `DEBIT_NOT_RECLAIMABLE` | The period to take a debit back has passed, or it was given back already | The last day on which it was possible, and the way to a dispute |
| `WLT-1873` | `PROGRAM_NOT_ALLOWED` | The mandate is unknown or ended, the signature is wrong or void, or the payment is outside of what the person has allowed; always the same answer | This payment is not allowed |
| `WLT-1874` | `PROGRAM_WAITS` | Another payment of the program still waits for the person | Please answer the open question first |
| `WLT-1875` | `PROGRAM_PAYMENT_CLOSED` | Decided or its time is over | This payment is closed |
| `WLT-1876` | `PROGRAM_TERMS` | Too many programs, or terms that no program can have | The bounds that are possible |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `payment.catalogueRefresh` | 24 h | 1–168 h | Installation, Institution | Live |
| `payment.catalogueMaxRemoval` | 10% | 1–100% | Institution | Four-eyes |
| `payment.lookupTimeout` | 10 s | 2–30 s | Institution, by biller | Live |
| `payment.lookupLimit` | 30 per hour | 5–300 | Institution | Live |
| `payment.billLifetime` | 15 min | 1–60 min | Institution, by biller | Live |
| `payment.billerFailureShare` | 20% | 1–90% | Institution | Live |
| `payment.billerMinimumSample` | 20 | 5–1,000 | Institution | Live |
| `payment.billerWindow` | 1 h | 10 min–24 h | Institution | Live |
| `payment.tokenRetrySchedule` | 5 s, 30 s, 2 min, 10 min, then every 30 min | first ≤ 60 s | Institution, by biller | Live |
| `payment.tokenAlertAge` | 30 min | 5 min–24 h | Institution, by biller | Live |
| `payment.tokenRetention` | 730 d | 90–3,650 d | Country, Institution | Four-eyes |
| `payment.tokenResendLimit` | 5 per day | 1–20 | Institution | Live |
| `payment.reminderLead` | 3 d | 1–14 d | Institution, Customer | Live |
| `payment.autoPayNotice` | 2 d | 1–7 d | Country, Institution | Four-eyes |
| `payment.autoPayTime` | 06:00 | 00:00–23:59 | Institution | Four-eyes |
| `payment.autoPayRetryTimes` | 12:00, 18:00 | none to 5 times after the run time | Institution | Live |
| `payment.autoPayPauseAfter` | 3 | 1–10 | Institution | Live |
| `payment.favouritesMax` | 20 | 1–100 | Institution | Live |
| `payment.savedListMax` | 500 | 1–1,000 | Institution | Live |
| `payment.favouriteListMax` | 100 | 1–100 | Institution | Live |
| `payment.tokenMissingRetry` | 24 h | 1 h–7 d | Institution | Live |
| `payment.newMerchantAge` | 30 d | 1–365 d | Institution | Live |
| `payment.debitMax` | 1,000 in the main unit | 1 up to the daily limit of the level | Country, Institution, Customer | Four-eyes |
| `payment.debitNotice` | 1 bd | 1–5 bd | Country, Institution | Live |
| `payment.tipMax` | 30% | 0–100% | Country, Institution | Four-eyes |
| `payment.programsMax` | 0 | 0–10 | Institution | Four-eyes |
| `payment.programAnswerTime` | 15 min | 1–60 min | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.payment.view` | Read purchases, automatic payments and billers, masked | `payment.ListBillers`, `ListProducts`, `ListPurchases`, `ListDebits` |
| `wallet.payment.support` | Read and resend a token, manage a customer's automatic payment, with a reason | `payment.GetToken`, `SendToken`, `SkipAutoPay`, `PauseAutoPay`, `ResumeAutoPay`, `CancelAutoPay` |
| `wallet.payment.biller` | Set the state of a biller and read service levels | `payment.SetBillerState`, `GetBillerStatistics` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `pay` / `home` | Scan, billers, saved, airtime, pending | signed in | Bill due; token coming |
| `pay` / `billers` | Search and categories | signed in | Disturbed biller |
| `pay` / `bill` | Enter reference, check, amount | signed in | Unknown reference; nothing due; biller silent |
| `pay` / `review` | Name, amount, fee, approve | signed in, `approve` | Warnings; check expired; already being paid |
| `pay` / `result` | Outcome, receipt, token | signed in | Pending; token coming |
| `pay` / `saved` | Saved billers, reminders, automatic payment | signed in, `approve` to set up | Paused; upcoming with skip |
| `pay` / `airtime` | Number, amount or bundle | signed in | Operator not found |
| `pay` / `scan` | Merchant code, till number, picture | signed in | Camera refused; code not payable; receive code of a person |
| `pay` / `debits` | Payees that may charge the account, coming and executed debits; block, take back | signed in, `approve` to allow | Function off; confirmation needed; money missing |
| `pay` / `programs` | Programs that may pay, their bounds and payments; accept or decline, end | signed in, `approve+` to allow | Function off; a payment waits for an answer |
| `pay` / `mycode` | Code shown to a merchant | signed in, `approve` | Offline; lifetime ended; phone locked |

**`pay` / `bill`.** Biller with logo and state; its fields with labels and example pictures (`WizardForm`); after the check a card with masked name, amount and due date, a link to report a mismatch; `AmountInput` within the rule; official fields such as student number or tax period as defined by the biller.

**`pay` / `scan`.** `QrScanner` with torch and reading of a stored picture; till number entry. Then the shop name in large type, category, shop and verified mark, warnings, amount or `AmountInput`, tip choice, note. Web addresses are never opened.

**`pay` / `result`.** State and `StatusTimeline`; for pending the expected time and that nothing must be paid twice; the token large and in groups with copy, share and send by SMS, units and deductions; official receipt number; points earned where the feature `points` is on, read from the offers service.

**`pay` / `mycode`.** Ceiling entry and approval, then `QrCodeView` with remaining time; renewed only by the customer.

**USSD:** as `PMT-070`.

## 12. Portal pages

Billers, their state and service level, catalogue documents, purchases and tokens of a customer: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PMT-002/a` | 200 billers and a removal bound of 10% | An import holds 150 | The old version stays and staff are alerted |
| `PMT-006/a` | 20 payments in an hour, 5 failed | The measure runs | `disturbed` and `payment.billerFlagged` |
| `PMT-013/a` | The biller takes 12 s and the time-out is 10 s | A bill is checked | `WLT-1854`, no purchase |
| `PMT-014/a` | A bill read at 10:00 | It is prepared at 10:16 | `WLT-1855` |
| `PMT-022/a` | Two family members hold bill 778 of ETB 420.00 | Both prepare it at once | One quote; the other gets `WLT-1858` |
| `PMT-024/a` | A pending payment of ETB 420.00 | The biller refuses finally after 20 min | Purchase `failed`, money free, message sent, bill payable again |
| `PMT-031/a` | A completed prepaid payment without token | The second request returns it | `ready`, one SMS, no second payment |
| `PMT-032/a` | No token after 30 min | The alert age passes | `missing`, `payment.tokenMissing`, daily requests continue |
| `PMT-034/a` | 5 resends today | A sixth is asked | `WLT-1859` |
| `PMT-043/a` | A run noticed for 5 May | The customer skips on 4 May | `skipped`, nothing paid |
| `PMT-044/a` | Limit ETB 1,000.00, bill ETB 1,000.01 | The bill is noticed | No payment, `payment.autoPayFailed` |
| `PMT-045/a` | An automatic run and a manual preparation of one bill | Both start together | One movement; the other is refused or `skipped` |
| `PMT-046/a` | Balance too low at 06:00, 12:00 and 18:00 | The run ends | `failed`, one `payment.autoPayFailed` |
| `PMT-052/a` | Another number without confirmation | ETB 50.00 of airtime is prepared | `WLT-1867`; with confirmation a quote |
| `PMT-063/a` | A sticker with a person's receive code on a shop counter | It is scanned in `pay` | `WLT-1868` and no merchant payment |
| `PMT-064/a` | A code containing a web address | It is scanned | `WLT-1870`; nothing is opened |
| `PMT-065/a` | A single-use code of ETB 75.00 | Two customers prepare and submit it | One payment completes; the other is refused with `WLT-1869` |
| `PMT-071/a` | A USSD session drops after submission | The payment completes | The result and token arrive by SMS |
| `PMT-081/a` | Mandate for a payee, at most XTS 5,000 a month | The network brings a debit of XTS 5,001 | Refused at the network, `WLT-1121`; no money moves; the customer is told |
| `PMT-082/a` | The pack obliges to execute; the customer has no mandate; a payee charges XUS 40.00 | The debit arrives | Executed in the class `debit`; the message names payee and amount and offers "Block" and "Take back" |
| `PMT-102/a` | At most ETB 100.00 each and ETB 250.00 a day | A program sends five signed payments of ETB 100.00 at the same moment | Two complete, three are refused; no more than ETB 250.00 moved |
| `PMT-105/a` | The person decides above ETB 50.00 | A program asks for ETB 60.00 and nobody answers for 15 min | `refused` with `no_answer`; nothing was reserved |
| `PMT-084/a` | An executed debit of XUS 40.00, 55 days old, period 56 days | The customer takes it back, twice at the same moment | One `return` of XUS 40.00 |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Own billers are configuration documents; imported ones are data of the module | One approval path for what staff write; a daily import cannot wait for approval | — |
| An import that removes many billers is rejected | A faulty answer of a supplier must not empty the catalogue | `payment.catalogueMaxRemoval` |
| The charges of an automatic payment count towards its limit; above it nothing is paid and `payment.autoPayFailed` tells it | Nobody sees the quote of a run, and the person confirmed the most that leaves the account | `PMT-044` |
| Automatic payment only for billers that read bills | The limit and the rule of one payment per bill need a bill | Specify fixed schedules under `transfers` |
| One bill is blocked while in payment, for all parties | Two relatives must not pay the same bill | `PMT-022` |
| The tip is part of one payment, recorded apart | One approval and one journal | Specify a second movement |
| Only a customer prepares, checks and saves; `agent`, `business` and `system` callers that an operation names are refused with `WLT-0004` | Whom such a caller acts for is not specified | Specify it |
| The events of direct debits carry a hash of the payee's name | An event never holds personal data | — |
| Only a payment whose movement failed counts against a biller | A refusal for the balance or limit of one customer must not mark a biller | `PMT-006` |
| The same top-up of a number, amount and bundle is blocked while one is open, and allowed once it ended | No setting names a time after which a repeat is meant | Add a setting |
| The limit of resends counts the last 24 hours | A calendar day would allow twice the number around midnight | — |
| Checks of phone numbers count against `payment.lookupLimit` | Numbers must not be searched by trial | `PMT-015` |
| A purchase is given up only after its quote ended and `movement` says that none can follow | An unknown outcome is never taken for a failure | `PMT-022` |
| A second, different token for one payment is not taken, and staff are alerted; a token with broken units or deductions is not taken either | Another module's answer is checked whole | — |
| The lists of saved billers and favourites show the newest entries up to `payment.savedListMax` and `payment.favouriteListMax`; a missing token is asked for every `payment.tokenMissingRetry` | Limits come from settings | The settings |
| The catalogue version of a purchase is set by the database from its biller | It cannot be forged or changed | — |
| The pay date of an automatic payment is the due date, at the earliest `payment.autoPayNotice` after the notice; a bill is noticed when its due date is that near | No setting names the pay date | — |
| An amount that grew after the notice, within the limit, is announced again and paid on the new date | The notice must be true | — |
| An automatic payment is tried on its pay date only; later it fails | A late payment may meet a changed bill | — |
| A bill that the party paid here is not paid again by automatic payment, even if the biller still shows it | A biller may be behind | `PMT-045` |
| A party that is not `active` has its automatic payments paused; only the customer or staff resume them | A new state of the party is no consent | `PMT-048` |
| A code that holds a web address or a scheme of its own is refused before `merchants` is asked; a payment link is handed over as its code | Nothing names a scheme of the institution | Name it here |
| A name with invisible or directing characters, look-alike forms, or Latin mixed with Greek, Cyrillic, Armenian or Cherokee letters is not shown; the code is refused and staff are alerted | A name must not deceive | — |
| A code that was tried counts against `payment.lookupLimit` | Till numbers must not be searched by trial | `PMT-015` |
| A shop payment without the confirmation answers `WLT-1861` and no name | An error holds no name; no operation names a shop before the preparation | Specify one |
| A single-use code is held by one prepared payment until that ends | Two must not pay it | `PMT-065` |
| The tip is at most the price, whatever `payment.tipMax` says; a tip of zero is none | The bound of the setting is 100% | — |
| Every payment prepared over USSD is told by message once it completed or failed; a token is sent by message over every channel | Whether the session still stands is not known here | `PMT-071` |
| Over USSD a biller is found by its `ussd_code` as the search text of `payment.ListBillers` | The menus are not of this module | `PMT-070` |
| The terms of a payee (largest amount, rhythm) are those of its first announcement; `payment.BlockDebits` ends its mandate, and after `payment.AllowDebits` a new one is confirmed | Nothing changes what a person confirmed | Specify a change of terms |
| A new payee whose name equals that of a blocked one, without regard to case, is blocked | `PMT-083`: a payee must not come back under a new number | — |
| A customer lowers `payment.debitMax` for debits without a mandate and never raises it; while the choice cannot be read, the debit waits | A level below only narrows (`CFG-020`); unknown is never a yes | `PMT-082` |
| A debit that was sent to the books before a block, and whose answer is not known, is sent again with the same key | Unknown stays unknown; the customer can take it back | `PMT-083` |
| Days of debits are calendar days in UTC; the calendar of `configuration` gives the last day that is `payment.debitNotice` business days ahead, and without its answer every announced debit is checked | The customer is told earlier, never later | `PMT-085` |
| The network hears `WLT-1121` where the mandate does not fit, `WLT-1003` where money is missing, and otherwise the reason word | No other code is specified | `PMT-081`, `PMT-085` |
| A debit without a mandate can be taken back until the later of `debits.refundDays` and `debits.unauthorisedMonths`; one under a mandate within `debits.refundDays`, after that by a dispute | A confirmed mandate authorises it | `PMT-084` |
| A debit that the network gave back is only recorded; the money of that return is booked by `movement` | The customer gets nothing twice | `PMT-084` |
| A debit announced for a day that has passed is refused; the days to take a debit back count from the day of execution | A day in the past would open its sums again and shorten the period | `PMT-082`, `PMT-084` |
| The mandate number of the network is that of the first announcement and stays; names of payees are compared by their letters and digits only | `PMT-081`, `PMT-083`: another number or another spelling is not let through | Specify a change of the number |
| Adapter: merchant payments, tips, shop, till and code are refused | `movement.Quote` has no field for them | Add the fields to `movement`, then carry them |
| Adapter: an unknown outcome of a movement is read as started | Unknown stays unknown | None |
| Adapter: a text for `party.PutNote` is stored as a note of the kind `label`; a note of another kind is no answer | The port names no kind; a text of another purpose is never shown | A kind in the port |
| Adapter: phone numbers, values behind `xac_` references and linked accounts as a source are refused | `parties` gives no module a full number or has no such kind; whose a linked account is, is not known | Operations in `parties` and `accounts` |
| Each biller of the institution is a document `billers` named after its code, with every language of the document `institution`. It reads no bill, gives no token and checks no name, because nothing connects the institution to itself | A document cannot answer | `PMT-003` |
| An institution without a connector of billers imports its own billers only. With one, names and labels of its list are taken as written in the main language of the institution, and a list with one row that cannot be read is no list: the catalogue stays | The import is for nobody in particular; [connectors](../contracts/connectors.md) says now that such a call is answered in that language | `PMT-001`, `PMT-002` |
| Adapter: of several open bills the one that is due first is shown. The operator of a number is what the first open airtime biller answers, never what the number looks like. A payment at the biller is not asked for: only the engine knows its key | The port has one bill; a number can move to another operator | Several bills in the port; the key in `movement.GetState` |
