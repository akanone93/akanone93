# Merchants (`MER`)

Everything a seller needs to be paid: merchants of three kinds, shops, tills and cashiers, the ways to accept money, confirmation at the till, refunds, reports, disputes and an interface for online shops. Money moves only through `movement`; fees and limits come from pricing; payout to the merchant belongs to settlement.

| | |
|---|---|
| Module | `merchants` · prefix `MER` · risk High |
| Depends on | `movement`, `wallets`, `parties`, `onboarding`, `risk`, `settlement`, `connectors`, `messages`, `configuration` |
| Used by | `payments` (through `merchant.ResolveCode`), `business`, `operations`, `reporting`, `support` |
| Package and schema | `wallet/backend/modules/merchants`, package `merchant`, schema `merchant` in `core` |
| Errors | `WLT-2100` to `WLT-2149` |

## 1. Scope

**In:** application after identification, categories, contract, merchant states, shops, tills, cashiers and shifts, public name and logo, QR codes, till numbers, payment links, checkout for online shops, card acceptance, confirmation and receipt checks, refunds, reports, price list, dispute notices, partner interface and signed notices, closing.
**Out:** identification (`onboarding`), rights and relations (`parties`), the payment by the customer (`payments`), fees and limits (pricing), movement states (`movement`), settlement batches, reserve share and payouts (`settlement`), invoices and company users (`business`), dispute cases (`support`), sign-in and payer codes (`identity`).

## 2. Data

Parties are referred to by `pty_` ID. No field holds a name or phone number of a person. The public name of a business is business data, not personal data.

### 2.1 `merchant`

| Field | Type | Notes |
|---|---|---|
| `id` | `mer_` ID | |
| `party_id`, `application_id` | `pty_`, `app_` | |
| `kind` | `micro`, `sole_trader`, `company` | |
| `category` | four-digit code | |
| `category_class` | `allowed`, `restricted`, `forbidden` | From configuration |
| `public_name`, `logo_ref`, `name_state` | text, reference, `approved`, `pending` | |
| `fee_plan` | code | Used by pricing conditions |
| `contract` | document reference, version, accepted at, approver IDs | |
| `settlement_timing` | `standard`, `immediate`, `delayed` | `immediate` books `2200` at once; otherwise `2210` |
| `wallet_id` | `wal_` | Kind `merchant` |
| `state`, `reason` | §3.1 | |
| `first_payment_at`, `etag` | | |

### 2.2 `shop` and `till`

| Field | Type | Notes |
|---|---|---|
| `shop.id` | `sto_` ID | |
| `shop.merchant_id`, `name`, `address_text`, `location`, `language`, `active` | | |
| `till.id`, `till.shop_id`, `till.number` | `til_` ID, ID, 6 to 9 digits with check digit | Till number for USSD |
| `till.active`, `till.device_id` | boolean, `dev_` or empty | |
| `till.sound`, `till.spoken` | boolean | Spoken amount in the shop language |

### 2.3 `person_access`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `merchant_id`, `shop_id` | IDs | Relation `cashier_of` or owner or director relation |
| `role` | `owner`, `manager`, `cashier` | |
| `rights` | `sell`, `refund`, `report`, `manage` | |
| `refund_limit`, `refund_day_limit` | `Money` | |
| `active` | boolean | |

### 2.4 `shift`

| Field | Type | Notes |
|---|---|---|
| `id`, `till_id`, `party_id` | | |
| `opened_at`, `closed_at` | instants | |
| `cash_entered` | `Money` | Cash sales typed at closing |
| `totals` | QR, card, refunds, tips | Computed |

### 2.5 `code` and `link`

| Field | Type | Notes |
|---|---|---|
| `code.id` | `qrc_` ID | |
| `code.kind` | `static`, `dynamic` | |
| `code.till_id`, `amount`, `reference`, `expires_at`, `state` | | State §3.2 |
| `link.id` | `lnk_` ID | |
| `link.merchant_id`, `shop_id`, `kind` | IDs, `manual`, `invoice`, `online` | |
| `link.uses`, `used_count`, `amount`, `min_amount`, `max_amount`, `expires_at` | | `amount` empty means open |
| `link.order_reference`, `invoice_ref`, `return_address`, `state` | | State §3.2 |

### 2.6 `payment_record`

| Field | Type | Notes |
|---|---|---|
| `movement_id`, `reference` | | |
| `merchant_id`, `shop_id`, `till_id`, `shift_id`, `code_id`, `link_id` | | |
| `method` | `qr_static`, `qr_dynamic`, `till_number`, `link`, `online`, `scan_customer`, `card`, `network_qr` | |
| `amount`, `tip`, `fee`, `tax`, `net` | `Money` | |
| `receipt_code` | 10 characters with check character | For checking a receipt |
| `shown_state` | §3.3 | |
| `refunded_total` | `Money` | |

### 2.7 `dispute_notice`

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | |
| `movement_id`, `merchant_id`, `dispute_id` | IDs | `dsp_` where `support` keeps a case |
| `reason_code`, `amount`, `deadline_at` | | |
| `evidence` | document references | |
| `state` | §3.4 | |

### 2.8 Partner access and notices

| Entity | Fields | Notes |
|---|---|---|
| `api_key` | ID, merchant, shop, environment (`test`, `live`), public key or certificate reference, scopes, address list, limits, valid from, valid to, state | Private keys never reach the wallet system |
| `webhook` | shop, environment, address, signing key reference `secret`, event list, active | |
| `webhook_delivery` | event ID, webhook, attempts, next attempt, last status, state `pending`, `delivered`, `failed` | |
| `price_item` | merchant, name, amount, order | At most `merchant.priceListMax` |

## 3. States

### 3.1 Merchant

```mermaid
stateDiagram-v2
  [*] --> applied
  applied --> checking
  checking --> approved
  checking --> closed
  approved --> active
  active --> restricted
  restricted --> active
  active --> suspended
  restricted --> suspended
  suspended --> active
  suspended --> restricted
  approved --> closed
  active --> closed
  restricted --> closed
  suspended --> closed
  closed --> [*]
```

`closed` is final.

| From | To | When |
|---|---|---|
| — | `applied` | `merchant.Apply` |
| `applied` | `checking` | `onboarding.completed` |
| `applied`, `checking` | `closed` | Onboarding refused or expired, or staff refuse |
| `checking` | `approved` | Category allowed, name approved, contract accepted and approved |
| `approved` | `active` | Wallet opened and one shop with a till exists |
| `active` | `restricted` | Risk, disputes, or a restricted category |
| `restricted` | `active` | Staff lift it |
| `active`, `restricted` | `suspended` | Staff, risk case, or the party is restricted |
| `suspended` | `active`, `restricted` | Two members of staff lift it |
| `approved`, `active`, `restricted`, `suspended` | `closed` | Closing with all obligations settled |

### 3.2 Code and link

```mermaid
stateDiagram-v2
  [*] --> open
  open --> paid
  open --> expired
  open --> cancelled
  open --> void
  paid --> [*]
  expired --> [*]
  cancelled --> [*]
  void --> [*]
```

`paid`, `expired`, `cancelled` and `void` are final.

| From | To | When |
|---|---|---|
| — | `open` | Created |
| `open` | `paid` | Single use and a payment completed, or the last use of a link |
| `open` | `expired` | `expires_at` reached with no payment in progress |
| `open` | `cancelled` | By the merchant before payment |
| `open` | `void` | Static code replaced or merchant closed |

### 3.3 Shown state of a payment

```mermaid
stateDiagram-v2
  [*] --> not_yet_received
  not_yet_received --> received
  not_yet_received --> not_paid
  received --> refunded_part
  refunded_part --> refunded
  received --> refunded
  received --> [*]
  not_paid --> [*]
  refunded --> [*]
```

`not_paid` and `refunded` are final.

| From | To | When |
|---|---|---|
| — | `not_yet_received` | A payment started and is not final |
| `not_yet_received` | `received` | `movement.completed` or card acceptance success |
| `not_yet_received` | `not_paid` | `movement.failed`, `refused`, `cancelled` or `expired` |
| `received` | `refunded_part`, `refunded` | Refunds up to the amount |
| `refunded_part` | `refunded` | The rest is refunded |

### 3.4 Dispute notice

```mermaid
stateDiagram-v2
  [*] --> notified
  notified --> evidence_submitted
  notified --> accepted
  notified --> expired
  evidence_submitted --> won
  evidence_submitted --> lost
  accepted --> lost
  expired --> lost
  won --> [*]
  lost --> [*]
```

`won` and `lost` are final.

| From | To | When |
|---|---|---|
| — | `notified` | A dispute about a payment opens |
| `notified` | `evidence_submitted`, `accepted` | Merchant sends evidence or accepts |
| `notified` | `expired` | `deadline_at` passed |
| `evidence_submitted`, `accepted`, `expired` | `won`, `lost` | `support.disputeDecided` or the processor's result |

## 4. How it works

```mermaid
sequenceDiagram
  participant T as Till
  participant M as merchants
  participant C as Customer app
  participant E as movement
  T->>M: CreateDynamicCode(amount)
  C->>M: ResolveCode through payments
  C->>E: Submit with approval
  E-->>M: movement.completed
  M-->>T: received, sound, amount
```

A merchant has shops, a shop has tills, and persons act by relation. A code, link or till number only names who is to be paid and, sometimes, how much; the payment itself is a movement. The till shows money as received only when the movement is final.

## 5. Requirements

### 5.1 Application and kinds

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-001` | When `merchant.Apply` names a kind and category, the module **MUST** create a merchant in `applied`, and **MUST** move it to `checking` on `onboarding.completed` of kind `merchant`. A second open merchant of the same party and legal identity **MUST** be refused with `WLT-2100`. | I, E | High | WIP |
| `MER-002` | For the kind `micro`, the module **MUST** need only a party of at least `level1`, apply the low limits of the kind through pricing conditions, and set `active` in one session without staff unless risk asks for review. | E | High | WIP |
| `MER-003` | An upgrade from `micro` **MUST** keep the merchant ID, codes and history, require the checks of the new kind, and keep the old limits until approval. | I, E | Medium | WIP |
| `MER-004` | If the category is `forbidden`, the module **MUST** refuse with `WLT-2101`; if `restricted`, approval **MUST** need staff with a reason, and the listed evidence. | U, S | High | WIP |
| `MER-005` | For `sole_trader` and `company` the contract **MUST** be accepted with approval and approved by a second member of staff; the merchant becomes `active` only with a wallet of kind `merchant` opened with `wallet.Open`, one shop and one till, and then publishes `merchant.registered` with the settlement terms. | E, I | High | WIP |
| `MER-006` | A change of category **MUST** need a new check, keep the old category until approved, and report to risk with `risk.OpenCase` when it moves into a restricted class. | I, S | High | WIP |

### 5.2 Shops, tills and persons

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-010` | `merchant.AddShop` and `merchant.AddTill` **MUST** create the entity with an ID and a till number with check digit, within `merchant.shopsMax` and `merchant.tillsMax`; above them the module **MUST** refuse with `WLT-2102`. | U, I | Low | WIP |
| `MER-011` | `merchant.AddCashier` **MUST** create the relation `cashier_of` with `party.AddRelation`, with rights and refund limits set by owner or manager; the cashier signs in as the cashier's own person. | E, S | High | WIP |
| `MER-012` | At every operation the module **MUST** call `party.CheckRight` and additionally check the till, shop and limit of the person; a refusal ends the operation. | S, I | High | WIP |
| `MER-013` | A cashier **MUST** see only the own shift and payments of the own till in that shift; a manager sees the own shop; the owner sees all shops. | S | High | WIP |
| `MER-014` | A sale at a till with cashiers **MUST** need an open shift of the person, one open shift per person and till; otherwise `WLT-2103`. A shift open after `merchant.shiftMax` is closed and marked `not counted`. | I, F | Medium | WIP |
| `MER-015` | When a relation is ended or a device removed, the module **MUST** close the shift, unbind the till and refuse the person at once. | I, F | High | WIP |
| `MER-016` | Which right opens which operation **MUST** be taken from §10.2. An operation that no row names **MUST** be refused to every person of a merchant. The map in the programs **MUST** be generated from the table. | C, S | High | WIP |

### 5.3 Public name and logo

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-020` | The public name and logo **MUST** be shown to a payer only after staff approval; a change stays `pending` while the old values remain in use. | E | High | WIP |
| `MER-021` | If a proposed name equals or closely resembles the name of another merchant, a reserved name or an institution name, then the module **MUST** flag it to `merchant_review`, and refuse with `WLT-2104` when the match is exact. | U, S | High | WIP |

### 5.4 Ways to accept

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-030` | Each till **MUST** have a static QR code in the EMVCo merchant-presented format with the data of the institution and, where one exists, the national scheme, and a poster as PDF made in the part `worker`. | C, E | High | WIP |
| `MER-031` | `merchant.CreateDynamicCode` **MUST** fix amount and reference, show them on the till and expire after `merchant.dynamicCodeLifetime`; one dynamic code is paid at most once. | P, E | High | WIP |
| `MER-032` | `merchant.CreateLink` **MUST** accept one or many uses, expiry up to `merchant.linkLifetimeMax`, and a fixed or open amount within bounds; a link of kind `invoice` **MUST** carry the invoice reference and be paid at most once. | U, I | High | WIP |
| `MER-033` | `merchant.ResolveCode` **MUST** return for a QR, till number or link the public name, shop, fixed amount and reference, and **MUST NOT** return any data about a person. | C, S | High | WIP |
| `MER-034` | If a code, link or till belongs to a merchant not `active` or `restricted`, is expired, used, cancelled or void, then the module **MUST** answer with `WLT-2105` or `WLT-2106` and the payment **MUST NOT** start. | U, E | High | WIP |
| `MER-035` | If two payers pay a single-use code or link at the same time, then exactly one payment **MUST** be accepted; the other is refused with `WLT-2106` before money is taken. | P, I, F | High | WIP |
| `MER-036` | Where the merchant scans a customer's one-time payer code, the module **MUST** pass the code as the payer's approval in a `merchant_payment` quote; above `merchant.presentedNoApprovalMax` the payer **MUST** also approve on the own phone. | E, S | High | WIP |
| `MER-037` | Card payments on phone or terminal **MUST** use `card_acceptance.StartPayment`; the module **MUST NOT** see or store card numbers, and books a successful result on `card_acceptance.PaymentFinished` with the type `merchant_payment_in`, once per processor reference. | C, S, F | High | WIP |
| `MER-038` | Payments arriving from another network by the national QR code **MUST** be received through `movement.ReceivePayment` for the till in the code and shown like any other payment. | C, E | High | WIP |
| `MER-043` | If `card_acceptance.PaymentFinished` does not arrive in time, then the module **MUST** ask with `card_acceptance.GetPayment` until the result is clear, keep the till at "not yet received" and never start the card payment a second time by itself. | F, C | High | WIP |
| `MER-044` | `merchant.ListLinks` **MUST** show every link with amount, uses, sum paid, end and state, and `merchant.GetPoster` **MUST** give the poster of a till only for its code in force. | E | Low | WIP |
| `MER-045` | `merchant.OpenCheckout` **MUST** give anyone who opens the address of a link or an online payment the approved public name, shop, amount or its bounds, description, state, end and the content of the QR code. It **MUST NOT** give anything about a payer or another payment, and **MUST** answer an unknown address like one that has ended. It **MUST** name the return address only for an online payment that is final. | S, C, E | High | WIP |
| `MER-039` | The price shown for the customer **MUST** be the amount charged; an amount in another currency is information only and marked as such; a surcharge for paying by wallet **MUST NOT** be added by the module where the country forbids it, and the contract **MUST** forbid it. | U, R | High | WIP |
| `MER-040` | A tip **MUST** be optional, chosen by the payer before approval, shown separately and credited with the payment. | E | Low | WIP |
| `MER-041` | `merchant.ReplaceCode` **MUST** issue a new static code for a till and set the old one `void`, so that a payment with it is refused with `WLT-2106`. | S, E | High | WIP |
| `MER-042` | If a merchant cancels a link or dynamic code while a payment with it is not final, then the module **MUST** refuse the cancellation with `WLT-2106`, and an expiry reached during a payment **MUST NOT** stop that payment. | P, F | Medium | WIP |

### 5.5 Confirmation at the till

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-050` | A completed payment **MUST** appear on the till within 2 s with sound, colour and the amount in large figures, and, where switched on, the amount spoken in the shop language, and **MUST** publish `merchant.paymentReceived`. | L, E | High | WIP |
| `MER-051` | Until the movement is final the till **MUST** show "not yet received"; no other state **MUST** show money as received. If the connection is lost, the till **MUST** read the state again before showing it. | F, E | High | WIP |
| `MER-052` | For shops without a smartphone the module **MUST** send an SMS with amount, till number and receipt code to the number of the till or owner, through `message.Send`; a failed message **MUST NOT** change the payment. | E, F | Medium | WIP |
| `MER-053` | `merchant.CheckReceipt` **MUST** confirm for the staff of the merchant by receipt code whether a payment to that merchant exists with amount and time; a code of another merchant or a wrong one **MUST** give the same answer "not found". | S | High | WIP |
| `MER-054` | A repeated or late event **MUST NOT** show a payment twice, add it twice to totals or sound twice. | P, I | Medium | WIP |
| `MER-055` | USSD **MUST** offer the last `merchant.ussdHistory` payments, the state of a payment by reference, the day total and a refund by receipt code, each limited to the rights of the person; a refund needs the PIN. | E, S | Medium | WIP |

### 5.6 Refunds

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-060` | `merchant.PrepareRefund` **MUST** start from an existing completed payment and accept a full or partial amount; the sum of refunds **MUST NOT** exceed the amount paid, else `WLT-1117`. | P, I | High | WIP |
| `MER-061` | A refund **MUST** need the right `refund` and stay within the person's limit per refund and per day, else `WLT-2107`, and be approved by the person. | S, U | High | WIP |
| `MER-062` | A refund after `merchant.refundPeriod` **MUST** be refused with `WLT-2108`. | U | Medium | WIP |
| `MER-063` | The refund **MUST** take money from the unsettled amount first and then the merchant wallet; if both are too small it **MUST** be refused with `WLT-2109` and a hint to top up, and no negative balance arises. | P, I | High | WIP |
| `MER-064` | A refund **MUST** go only to the original payer by the route of the payment; the fee is returned as the fee rule states; a payment in cash **MUST NOT** be recorded as a refund. | U, S | High | WIP |
| `MER-065` | If two refunds of one payment run at the same time, then together they **MUST NOT** exceed the amount; a repeat with the same key returns the first. | P, I | High | WIP |
| `MER-066` | A refund of a card payment **MUST** use `card_acceptance.RefundPayment` with a unique key; while the answer is unknown the refund stays open and counts towards the amount already refunded. | C, F | High | WIP |

### 5.7 Money, reports and price list

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-070` | A payment **MUST** be booked to unsettled money (`2210`) unless the agreement says immediate (`2200`); each payment **MUST** show fee, tax and net to the merchant. | I | High | WIP |
| `MER-071` | `merchant.GetSettlement` **MUST** show batches, reserve and held amounts from `settlement.GetBatch` and `settlement.ListBatches`, and instant payout uses `settlement.PayOutNow` with approval of the owner. | E | Medium | WIP |
| `MER-072` | Reports **MUST** cover till, shift, shop, day and month, best hours, and returning customers as a count only, and be exportable for accounting and tax; totals **MUST** equal the payment records. | P, I | High | WIP |
| `MER-073` | The end-of-day closing **MUST** give totals for card, QR and cash typed by hand, and refunds and tips, the same content on every repetition. | P | Medium | WIP |
| `MER-074` | A price list **MUST** hold up to `merchant.priceListMax` items to add up an amount and **MUST NOT** keep stock. | U | Low | WIP |

### 5.8 Disputes, risk, suspension and closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-080` | On `support.disputeOpened` for a payment of the merchant, the module **MUST** create a notice with deadline, tell owner and manager, and accept evidence files until the deadline. | I, E | High | WIP |
| `MER-081` | If no evidence or acceptance arrives by the deadline, then the module **MUST** mark the notice `expired`; late files **MUST** be refused with `WLT-2110`. On `support.disputeDecided` it **MUST** record the result and show the effect on the reserve. | F, I | High | WIP |
| `MER-082` | When disputes lost or open exceed `merchant.disputeRatioMax`, the module **MUST** set `restricted`, open a risk case and tell the merchant why. | U, I | High | WIP |
| `MER-083` | Limits by kind and age of a merchant **MUST** be passed to pricing as quote conditions; sudden growth, payments by related persons and refunds without sale **MUST** be reported with `risk.OpenCase` when above `merchant.riskThresholds`. | I, S | High | WIP |
| `MER-084` | For `merchant.newMerchantDays` after the first payment the module **MUST** publish settlement timing `delayed` in the merchant's terms. | I | High | WIP |
| `MER-085` | When a merchant is `suspended`, new payments **MUST** be refused at once and codes show "not available"; money stays, payouts stop until staff decide, and `merchant.statusChanged` is published. A movement already authorised **MUST** finish. | F, E | High | WIP |
| `MER-086` | While `restricted`, the module **MUST** allow payments within the reduced limits and refunds, and refuse new tills, links and partner keys with `WLT-2111`. | I | High | WIP |
| `MER-087` | `merchant.Close` and the `ClosureParticipant` interface **MUST** list unsettled money, wallet balance, reserve, open disputes, pending payments, links and partner keys; closing voids codes and links, ends relations, pays out through `settlement.PayOutNow` and closes the wallet only when all are settled, else `WLT-2112`. | I, E | High | WIP |
| `MER-088` | A merchant **MUST** be able to have the notices of a web address that failed within `merchant.noticeKept` sent again with `merchant.RepeatNotices`. They **MUST** keep event ID and content. | I, E | Medium | WIP |

### 5.9 Online shops and partners

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MER-090` | Requests of the partner interface **MUST** be authenticated by HTTP Message Signatures with a registered key, or mutual TLS, with a time window of 5 min and a unique nonce; a bad, old, replayed or out-of-scope request is refused and logged. | S | High | WIP |
| `MER-091` | Each key **MUST** belong to one shop and one environment with scopes, optional address allow-list and limits; a `test` key **MUST NOT** reach live data or money. | S, I | High | WIP |
| `MER-092` | Two keys of one shop **MUST** be usable at once for `merchant.keyOverlapMax` so that replacement has no gap; `merchant.RevokeKey` stops a key at once. | E, S | High | WIP |
| `MER-093` | Every partner operation that changes state **MUST** use the idempotency rules of the request layer; the same order reference with other content **MUST** be refused with `WLT-2113`. | P, I | High | WIP |
| `MER-094` | The hosted checkout page **MUST** show the approved public name and amount from `merchant.OpenCheckout`, return the browser only to a registered return address with the order reference and no payment proof, and state that only the signed notice or `merchant.GetOnlinePayment` is proof. | S, E | High | WIP |
| `MER-095` | A signed notice **MUST** be sent for each change of an online payment or refund, with event ID, state and amounts; delivery is repeated after `merchant.webhookSchedule` until a success answer or the last attempt, and may arrive more than once or out of order. | C, F | High | WIP |
| `MER-096` | An online refund **MUST** be allowed only with the scope `refund` within the key limits, under the authority given when the key was approved, and follow `MER-060` to `MER-065`. | S, I | High | WIP |
| `MER-097` | Settlement files of `merchant.GetSettlement` **MUST** list each movement with reference, order reference, gross, fee, tax and net, and add up to the payout. | P, C | High | WIP |
| `MER-098` | Each partner key **MUST** have limits on requests per minute and on amount per payment and day; a request above them **MUST** be refused with `WLT-0009` or `WLT-2115`. | S, L | Medium | WIP |
| `MER-099` | Each shop **MUST** have a test shop with its own keys, simulated payments that can succeed, fail or stay unclear, and signed notices, without any live money or data. | C, S | Medium | WIP |
| `MER-100` | A receipt or refund of a shop whose place asks for registered papers **MUST** follow `BUS-086`; the payer **MUST** get the number and the code with the receipt. | E, C | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `merchant.Apply`, `Upgrade` | `customer`, `merchant`, `business` | Start, upgrade | `session` |
| `merchant.GetMerchant` | `customer`, `merchant`, `business`, `staff` | Record with state, shops, tills and persons | `session`, `permission` |
| `merchant.GetOwnMerchant` | `customer`, `merchant`, `business` | The merchant that the caller acts for, or the own one | `session` |
| `merchant.ListMerchants` | `staff` | By state, category, place and reason | `permission` |
| `merchant.AcceptContract` | `merchant`, `business` | Accept the contract | `approve` |
| `merchant.DecideApplication`, `ApproveContract`, `ApproveName` | `staff` | Checks | `four-eyes+reason` |
| `merchant.AddShop`, `AddTill`, `UpdateShop`, `UpdateTill`, `AddCashier`, `UpdateAccess`, `RemoveAccess` | `merchant`, `business` | Structure and persons | `approve` |
| `merchant.ChangeName`, `ChangeCategory` | `merchant`, `business` | Checked changes | `approve` |
| `merchant.OpenShift`, `CloseShift` | `merchant` | Shifts | `session` |
| `merchant.CreateDynamicCode`, `CreateLink`, `CancelLink`, `ReplaceCode` | `merchant`, `business` | Acceptance | `session` |
| `merchant.ListLinks`, `GetPoster` | `merchant`, `business` | Links with use and state; poster of a till as PDF | `session` |
| `merchant.RequestByCustomerCode` | `merchant` | Payment by scanned customer code | `session` |
| `merchant.ResolveCode` | `system` | Name and amount behind a code | `none` |
| `merchant.StartCardPayment` | `merchant` | Card on phone or terminal | `session` |
| `merchant.ListPayments`, `GetPayment`, `CheckReceipt` | `merchant`, `business`, `partner` | Payments and proof | `session` |
| `merchant.GetPaper` | `customer` | The registered receipt of the own payment, or the credit note of the own money back (`MER-100`) | `session` |
| `merchant.PrepareRefund` | `merchant`, `business` | Quote a refund | `session` |
| `merchant.GetSettlement` | `merchant`, `business`, `partner` | Batches, reserve and held amounts, with file | `session` |
| `merchant.GetPriceList`, `PutPriceList` | `merchant`, `business` | Price list | `session` |
| `merchant.GetReport` | `merchant`, `business`, `partner`, `staff` | Totals by shop, till, person, method and time | `session`, `permission` |
| `merchant.ListDisputes` | `merchant`, `business`, `staff` | Dispute notices with deadline and evidence | `session`, `permission` |
| `merchant.SubmitEvidence`, `AcceptDispute` | `merchant`, `business` | Disputes | `session` |
| `merchant.CreateKey`, `PutWebhook` | `merchant`, `business` | Partner access | `approve+` |
| `merchant.RevokeKey` | `merchant`, `business` | End a key at once | `approve` |
| `merchant.RepeatNotices` | `merchant`, `business` | Send failed notices of a web address again | `session` |
| `merchant.ListKeys`, `ListWebhooks` | `merchant`, `business`, `staff` | Keys by name and fingerprint with last use; web addresses with the state of their deliveries. Never a secret | `session`, `permission` |
| `merchant.OpenCheckout` | `public` | What the page of a link or an online payment shows | `none` |
| `merchant.CreateOnlinePayment`, `GetOnlinePayment`, `CancelOnlinePayment`, `RefundOnlinePayment` | `partner` | Online shop (§15) | `none` |
| `merchant.SetStatus` | `staff` | Restrict or suspend at once; lift | `permission+reason`, `four-eyes+reason` to lift |
| `merchant.Close` | `merchant`, `business`, `staff` | End the merchant | `approve`, `four-eyes+reason` |
| `merchant.EndPayoutAccount` | `merchant` | End the payout account, with the right of the owner; no PIN and no second person (W-0021, `GRD-014`) | `session` |

A refund is carried out by `movement.Submit` or `movement.ApproveWithPin` with the quote of `merchant.PrepareRefund`. Partner requests are authenticated by signature or certificate, not by a customer approval.

## 7. Events

| Event | When | Content |
|---|---|---|
| `merchant.registered` | A merchant became `active` | Merchant ID, kind, category, settlement terms, party IDs |
| `merchant.statusChanged` | State or settlement terms changed | Merchant ID, old and new state, reason code, terms, party IDs |
| `merchant.paymentReceived` | A payment completed | Merchant, shop, till IDs, movement ID, amount, method, party IDs |
| `merchant.refundMade` | A refund completed | Merchant ID, movement ID, original movement ID, amount, party IDs |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2100` | `MERCHANT_EXISTS` | Second merchant for the same identity | A merchant registration already exists |
| `WLT-2101` | `CATEGORY_FORBIDDEN` | Category not accepted | This kind of business cannot be registered |
| `WLT-2102` | `STRUCTURE_LIMIT` | Too many shops or tills | The largest number has been reached |
| `WLT-2103` | `SHIFT_REQUIRED` | No open shift, or one already open | Open a shift to sell |
| `WLT-2104` | `NAME_NOT_ALLOWED` | Name of another or reserved | This name cannot be used |
| `WLT-2105` | `MERCHANT_NOT_AVAILABLE` | Merchant not accepting | This shop cannot be paid at the moment |
| `WLT-2106` | `CODE_NOT_PAYABLE` | Expired, used, cancelled or void | This code or link can no longer be paid. Ask for a new one |
| `WLT-2107` | `REFUND_NOT_PERMITTED` | Right or limit of the person | This refund needs a person with a higher limit |
| `WLT-2108` | `REFUND_TOO_LATE` | Period passed | The time for a refund has ended |
| `WLT-2109` | `REFUND_NOT_FUNDED` | Too little money | Add money to the merchant wallet to make this refund |
| `WLT-2110` | `DISPUTE_DEADLINE_PASSED` | Late evidence | The time to answer has ended |
| `WLT-2111` | `MERCHANT_RESTRICTED` | Action blocked while restricted | This is not possible while the account is restricted |
| `WLT-2112` | `OBLIGATIONS_OPEN` | Closing with open items | The list of items to settle first |
| `WLT-2113` | `ORDER_CONFLICT` | Same order reference, other content | — (partner) |
| `WLT-2114` | `PARTNER_REQUEST_REFUSED` | Signature, time, nonce, scope or address wrong | — (partner) |
| `WLT-2115` | `AMOUNT_NOT_ALLOWED` | Outside the bounds of a link or till | The allowed amounts |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `merchant.categories` | delivered list | country pack rules | Country, Institution | Dated |
| `merchant.shopsMax`, `merchant.tillsMax` | 200, 50 | 1–10,000; 1–500 | Institution | Live |
| `merchant.shiftMax` | 18 h | 8–24 h | Institution | Live |
| `merchant.dynamicCodeLifetime` | 5 min | 1–30 min | Institution | Live |
| `merchant.linkLifetimeMax` | 90 d | 1–365 d | Institution | Live |
| `merchant.presentedNoApprovalMax` | country value | 0 upwards | Country, Institution | Four-eyes |
| `merchant.refundPeriod` | 90 d | 1–365 d | Country, Institution | Four-eyes |
| `merchant.priceListMax` | 200 | 10–200 | Institution | Live |
| `merchant.newMerchantDays` | 14 d | 0–90 d | Institution | Four-eyes |
| `merchant.disputeRatioMax` | 1% of payments of 90 d, at least 3 disputes | 0.1–10% | Institution | Four-eyes |
| `merchant.riskThresholds` | delivered values | any | Institution | Four-eyes |
| `merchant.evidencePeriod` | 7 d | 2–45 d, scheme rule first | Country, Institution | Four-eyes |
| `merchant.keyOverlapMax` | 30 d | 1–90 d | Institution | Live |
| `merchant.webhookSchedule` | 1 min, 5 min, 30 min, 2 h, 12 h, 24 h | 3–15 attempts within 72 h | Institution | Live |
| `merchant.noticeKept` | 30 d | 7–90 d | Institution | Live |
| `merchant.ussdHistory` | 5 | 3–10 | Institution | Live |

## 10. Permissions

### 10.1 Rights of staff

| Permission | Allows | Operations |
|---|---|---|
| `wallet.merchant.view` | Read merchants, shops, payments totals, keys without secrets | `merchant.ListMerchants`, `GetMerchant`, `GetReport`, `ListDisputes`, `ListKeys`, `ListWebhooks` |
| `wallet.merchant.review` | Prepare decisions on applications, names, categories | `merchant.DecideApplication`, `ApproveContract`, `ApproveName` |
| `wallet.merchant.approve` | Approve contracts, names and applications as second person | Signs `merchant.DecideApplication`, `ApproveContract`, `ApproveName` |
| `wallet.merchant.restrict` | Restrict, suspend and lift | `merchant.SetStatus`, `Close` |
| `wallet.merchant.configure` | Edit categories and thresholds | Drafts of `merchant_categories` |

### 10.2 Rights inside a merchant

Given with `merchant.AddCashier` and `merchant.UpdateAccess` (§2.3), for one shop, and for `shop.sell` one till and the own shift (`MER-013`). They hold for the operations of every module. `shop.user` is held by every active person. The owner holds `shop.owner` and all other rights of the table for every shop; `shop.user` and `shop.owner` cannot be given. A company with shops uses the rights of [business](business.md) §10.2 for everything that is not named here.

| Right | Allows | Operations |
|---|---|---|
| `shop.user` | See the merchant, messages, help; report fraud | `merchant.GetMerchant`, `GetOwnMerchant`, `config.GetBrand`, `GetCapabilities`, `party.GetMasked`, `ListRelations`, `message.ListInbox`, `GetMessage`, `MarkRead`, `GetDocument`, `GetPreferences`, `SetPreferences`, `RegisterPushAddress`, `ReportShown`, `reach.GetPreferences`, `SetPreferences`, `support.StartConversation`, `SendMessage`, `UploadFile`, `SolveConversation`, `ListConversations`, `GetConversation`, `StartCall`, `RequestCallback`, `GetCallState`, `trust.ReportFraud`, `AddToReport`, `WithdrawReport`, `GetReport`, `ListReports` |
| `shop.sell` | Take payments at a till | `merchant.OpenShift`, `CloseShift`, `CreateDynamicCode`, `RequestByCustomerCode`, `StartCardPayment`, `ListPayments`, `GetPayment`, `CheckReceipt`, `GetPriceList`, `transfer.ResolveReceiver` |
| `shop.refund` | Give money back up to the own limits | `merchant.PrepareRefund`, `GetPayment`, `CheckReceipt`, `movement.Quote`, `Submit`, `ApproveWithPin` |
| `shop.report` | Sales, settlement, disputes | `merchant.GetReport`, `GetSettlement`, `ListPayments`, `GetPayment`, `ListDisputes`, `settlement.ListBatches`, `GetBatch`, `ExportBatch`, `support.GetDispute` |
| `shop.manage` | Shop, tills, persons, links, price list, evidence, online shop | `merchant.UpdateShop`, `AddTill`, `UpdateTill`, `AddCashier`, `UpdateAccess`, `RemoveAccess`, `CreateLink`, `CancelLink`, `ListLinks`, `ReplaceCode`, `GetPoster`, `GetPriceList`, `PutPriceList`, `ListDisputes`, `SubmitEvidence`, `ListKeys`, `ListWebhooks`, `RepeatNotices`, `support.GetDispute`, `AnswerDispute` |
| `shop.owner` | Contract, name, shops, keys, payout, money of the merchant | `merchant.Apply`, `Upgrade`, `AcceptContract`, `AddShop`, `ChangeName`, `ChangeCategory`, `AcceptDispute`, `CreateKey`, `RevokeKey`, `PutWebhook`, `Close`, `settlement.PreparePayOutNow`, `PayOutNow`, `account.List`, `Get`, `ListEntries`, `GetEntry`, `Search`, `GetReceipt`, `pricing.GetRemainingLimits`, `transfer.Prepare`, `movement.Quote`, `Submit`, `ApproveWithPin`, `lending.ListProducts`, `CheckEligibility`, `StartApplication`, `SaveStep`, `SubmitApplication`, `WithdrawApplication`, `GetApplication`, `OpenOffer`, `AcceptOffer`, `RequestReview`, `ListLoans`, `GetLoan`, `PrepareRepayment`, `SetAutoRepayment`, `CancelLoan`, `RequestHardship`, `AcceptHardshipOption`, `support.ListOwnCases`, `OpenComplaint`, `ReopenComplaint`, `WithdrawComplaint`, `AnswerQuestion`, `GetComplaint`, `OpenDispute`, `AppealDispute`, `WithdrawDispute`, `risk.GetInformationRequest`, `AnswerInformationRequest`, `merchant.EndPayoutAccount` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `merchant_tools` / `accept` | Show code, amount, scan, card | right `sell`, open shift | Not yet received |
| `merchant_tools` / `payments` | Last payments, receipt check | signed in as merchant person | — |
| `merchant_tools` / `refund` | Refund from a payment | right `refund` | Not funded |
| `merchant_tools` / `links` | Payment links | right `manage` | Expired |
| `merchant_tools` / `tills` | Shops, tills, cashiers, posters | right `manage` | — |
| `merchant_tools` / `settlement` | Payouts, reserve; instant payout for the owner | right `report` | Payout held |
| `merchant_tools` / `reports` | Day, shift, month, export | right `report` | — |
| `merchant_tools` / `disputes` | Notices and evidence | owner or manager | Deadline near |
| `merchant_tools` / `apply` | Application and contract | signed in | State of the application |

**`merchant_tools` / `accept`**: `AmountInput` with optional item buttons from the price list; `QrCodeView` with amount and countdown; `QrScanner` for the customer's code; button for card; status area "not yet received" that turns to a large `MoneyText` with sound and colour; reference and receipt code.

**`merchant_tools` / `payments`**: `InfiniteList` of `TransactionListItem` with state badge; `SearchField` by reference or receipt code; detail with `StatusTimeline`, fee, net and "Refund".

**`merchant_tools` / `refund`**: payment summary; `AmountInput` limited to the rest; source line (unsettled, wallet); confirmation; result.

**`merchant_tools` / `tills`**: tabs for shops and persons; till cards with number and "Poster" (PDF); cashier form with rights and limits.

On USSD: last payments, state of a payment by reference, day total, refund by receipt code with the PIN, for persons with the right. The business portal holds the dashboard over many shops, reports, keys and webhooks.

## 12. Portal pages

Merchant applications and queue `merchant_review`, names and categories, restrictions, dispute notices: [operations portal](../ui/operations-portal.md). Shops, tills, persons, dashboards, keys, webhooks, settlement, and the page behind links and online payments: [business portal](../ui/business-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `MER-002/a` | A customer of `level1` selling vegetables | Applies as `micro` | `active` in one session with a till and a poster |
| `MER-004/a` | A forbidden category | `merchant.Apply` | `WLT-2101`; no merchant is created |
| `MER-011/a` | A cashier with refund limit ETB 500 | Refunds ETB 600 | `WLT-2107` |
| `MER-021/a` | An approved merchant "Abay Cafe" | Another applies with the same name | `WLT-2104` |
| `MER-031/a` | A dynamic code of ETB 80 made at 10:00:00 | Scanned at 10:05:01 | `WLT-2106` |
| `MER-035/a` | A single-use link | Two payers approve in the same second | One payment completes; the other gets `WLT-2106` with no debit |
| `MER-050/a` | A till with sound on | A payment of ETB 120 completes | Within 2 s the till shows ETB 120.00 in large figures with sound |
| `MER-051/a` | A payment `pending` | The till is opened | It shows "not yet received" and no sound |
| `MER-053/a` | A receipt code of another merchant | A cashier checks it | "not found" |
| `MER-060/a` | A payment of ETB 1,000 with ETB 700 refunded | A refund of ETB 400 is prepared | `WLT-1117`; ETB 300 is allowed |
| `MER-063/a` | Unsettled 50, wallet 20, refund 100 | It is prepared | `WLT-2109`; no balance goes below zero |
| `MER-065/a` | A payment of ETB 100 | Two refunds of ETB 60 are submitted together | One completes, the other gets `WLT-1117` |
| `MER-081/a` | A notice with deadline on Friday 23:59 | A file arrives on Saturday | `WLT-2110` |
| `MER-085/a` | A suspended merchant | A customer scans its poster | `WLT-2105`; the balance is unchanged |
| `MER-090/a` | A signed request sent twice with one nonce | The second arrives | `WLT-2114`; no second payment |
| `MER-092/a` | A new key added while the old is valid | Both sign requests | Both are accepted until the old key is revoked |
| `MER-093/a` | Order `A-17` of ETB 50 | `merchant.CreateOnlinePayment` with `A-17` and ETB 60 | `WLT-2113` |
| `MER-095/a` | The shop's server is down for one hour | A payment completes | Notices are repeated by the schedule until one succeeds |
| `MER-087/a` | A merchant with ETB 200 unsettled | `merchant.Close` | `WLT-2112` listing the amount |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A result of `support` that gives the customer money of the merchant (`reversal`, `refund`, `return`, `chargeback`) is lost for the merchant; `refused`, `delivered` and `adjustment`, which the institution itself pays, are won. A result of another name is not taken and comes again | Money that the institution gives is no finding against the shop, and unknown is never a yes | `MER-081`, `parts/service/src/news.rs` |
| `merchant.GetOwnMerchant` answers the merchant that the caller acts for, after the same check of rights as `GetMerchant` | The portal learns its merchant from the session and never from an address, so no page can be opened for another | — |
| Payments by card and from other networks are booked with one type, `merchant_payment_in` | The merchant sees one kind of incoming payment with fee, tax and net, whatever the payer used | — |
| Refunds take `2210` before `2200`; a payer at another bank is refunded through the network of the payment | The merchant keeps its own wallet free and the money returns where it came from | Definition of `refund` |
| A payment link covers online payments | One life cycle, one check of single use | — |
| The browser return of a checkout proves nothing | It can be forged or lost | — |
| A surcharge is forbidden by contract, not detected | The module sees only the amount charged | `merchant.categories` and contract text |
| Settlement timing is announced in events rather than set by a call | The module map has no call from this module to set a schedule | Change the module map |
| A new name is hidden behind the till number until staff have approved it, also for a micro merchant | A name is what a payer trusts (`MER-020`) | — |
| A move into a restricted category restricts the merchant until staff lift it | The papers were given for the old category | — |
| A manager gives no right and no limit above the own ones and does not manage managers | A stolen manager gives nothing away that it does not have | — |
| The sum of a refund is held from its preparation until the quote ends | Two refunds beside each other never pass the payment | Life of the quote |
| Return addresses are registered with the key; an ended link answers like an unknown one | No open redirect, nothing to learn by trying | — |
| In the test environment an amount that ends in 01 fails and one that ends in 02 stays open | A shop can test every outcome without money | — |
| An upgrade needs a new contract; the reference of a refund at an online shop names it for every key of the request | The contract of the old kind does not bind the new one; a repeat never refunds twice | — |
| A report as a file is CSV with at most 10,000 rows | It is read by programs of the shop, and one request stays small | `GetReport` with a shorter period |
| Growth, refunds and disputes are counted per day in a table of their own | A busy merchant is watched without adding up its payments | — |
| A paper begins in the transaction that notes the money, and the worker registers it, once for each. Entries of `taxes.documents` are a kind, or a kind with `before` or `after` and a period, such as `receipt before 48_hours`. With `before`, receipt code and number are shown only when the authority has the paper, or, where the entry has a period, after it did not answer. An entry that cannot be read counts as `before` without a period | `MER-100`, `BUS-086`; a payment that was made is never undone because an authority is silent | — |
| The paper of a refund is a `credit_note`; it goes out after the receipt that it corrects has its number. A late one is shown in `merchant_review`, once a day for a merchant | The authority takes corrections only of what it knows | — |
| The payer reads the paper with `merchant.GetPaper`. The module holds no list of payers, so it compares only the keyed trace of the payer that it has | `MER-013`, `MER-100` | — |
| The way to `tax_documents` is not joined: papers wait, and shops of such a place hand out no receipt | The connector of the country is missing | The connector |
| The document `merchant_categories` has one file `default`: version of the contract, categories with their class and number of papers, reserved names, thresholds of `merchant.riskThresholds`. A restricted category names at least one paper; one fault refuses the whole document | A restricted category without evidence would be an allowed one | `MER-004`, `MER-083` |
| `risk` wants a review unless the rating is `low` or `medium` and `current`; without an answer nobody applies | Unknown is never a yes | `MER-002` |

## 15. Partner interface

Every request carries the key ID, signature, creation time, nonce and, where state changes, `Idempotency-Key`. Amounts are `Money`.

| Operation | Request fields | Answer fields |
|---|---|---|
| `merchant.CreateOnlinePayment` | `order_reference` (1–64), `amount`, `description` (0–140), `return_address`, `expires_in`, `language` | `payment_id` (`lnk_`), `checkout_address`, `state`, `expires_at` |
| `merchant.GetOnlinePayment` | `payment_id` or `order_reference` | `state` (`open`, `paid`, `expired`, `cancelled`), `amount`, `reference`, `paid_at`, `fee`, `net`, `refunded_total` |
| `merchant.CancelOnlinePayment` | `payment_id` | `state`; refused with `WLT-2106` once paid or while a payment runs |
| `merchant.RefundOnlinePayment` | `payment_id`, `amount`, `refund_reference` | `refund_movement_id`, `state`, `refunded_total` |
| `merchant.ListPayments` | `from`, `to`, `state`, `page_size`, `page_token` | Entries as `merchant.GetOnlinePayment`, `next_page_token`, `as_of` |
| `merchant.GetSettlement` | `batch_id` or business date range | Batches with lines of movement ID, `order_reference`, gross, fee, tax, net, payout total |
