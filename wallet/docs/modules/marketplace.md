# Partner Marketplace (`MKT`)

Partners offer services inside the super-app of an institution. The institution decides who is admitted, which code runs, which data is shared and which payments are made. This module holds partners, mini apps, data access, payment requests, mandates, the listing, offers, coupons, points and referrals. The platform runs the mini apps; the money moves only through `movement`.

| | |
|---|---|
| Module | `marketplace` · prefix `MKT` · risk High |
| Depends on | `movement`, `wallets`, `ledger`, `merchants`, `consent`, `parties`, `messages`, `configuration` |
| Used by | The plugin `market`, the business portal, partner servers, `support`, `operations`, `reporting` |
| Package and schema | `wallet/backend/modules/marketplace`, package `market`, schema `market` in `core` |
| Errors | `WLT-2200` to `WLT-2249` |

## 1. Scope

**In:** partner application and life cycle, mini apps and their review and rollout, immediate stop, data access by scope, payment requests, refunds, mandates, listing and search, health and service levels, offers and campaigns, points, coupons, referrals, end of a partnership, partner pages.
**Out:** execution of payments and their states (`movement`), consent records (`consent`), fees and revenue share rules (`pricing-limits`), payouts and reconciliation (`settlement`), complaints and disputes (`support`), signing and release of plugins with their translations (the platform). The hooks for mini apps are requested from the platform in [CR-0008](../../../coordination/requests/CR-0008-mini-app-host-hooks.md); until they exist they are simulated.

## 2. Data

No field is marked personal. A customer appears by party ID; for a partner by the partner customer number.

### 2.1 `partner`

| Field | Type | Notes |
|---|---|---|
| `id` | `ptn_` ID | |
| `party_id` | `pty_` | The organisation |
| `state` | §3.1 | |
| `contract_ref`, `dpa_ref` | object references | Contract and data protection agreement |
| `incident_contacts` | reference in the vault | |
| `shop_id` | `sto_` or empty | Shop of the partner's merchant account; destination of every payment request |
| `limits` | per payment, per day, per mandate | `Money` |
| `fee_code` | code | Fee rule used by `pricing` for revenue share or fee |
| `complaint_channel`, `service_levels` | text references, targets | |
| `reviewed_at`, `next_review` | instants | |

### 2.2 `mini_app` and `version`

| Field | Type | Notes |
|---|---|---|
| `mini_app.id`, `partner_id` | `mna_`, `ptn_` | |
| `mini_app.kind` | `plugin`, `web` | |
| `mini_app.scopes`, `capabilities` | lists | Scopes it may ask and device functions from the approved list |
| `mini_app.addresses` | allow-list | `web` only |
| `mini_app.age_limit`, `categories`, `opening_hours`, `link` | integer, codes, weekly hours, deep link | |
| `version.number`, `state` | integer, §3.2 | |
| `version.artifact` | hash of the plugin release or of the web package | |
| `version.checklist` | items with result and reviewer | security, privacy, texts, prices, accessibility, content, performance, age |
| `version.rollout_share` | `Ppm` | |

### 2.3 `data_access`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `partner_id` | | |
| `customer_no` | random 26 characters, different per partner | |
| `scopes`, `consent_id` | list, `cns_` | |
| `code_hash`, `code_expires_at`, `code_used` | | Short-lived code |
| `deletion_state` | `none`, `told`, `confirmed`, `overdue` | |

### 2.4 `payment_request`

| Field | Type | Notes |
|---|---|---|
| `id` | `req_` ID | |
| `partner_id`, `mini_app_id` | | |
| `amount`, `reference` | `Money`, partner's text of up to 35 characters | Reference unique per partner |
| `description_ref` | note reference | |
| `return_data` | up to 512 characters, no personal data | |
| `coupon_id`, `discount` | | |
| `state` | §3.3 | |
| `movement_id`, `expires_at`, `refunded` | `mov_`, instant, `Money` | |

### 2.5 `mandate`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `partner_id`, `approval_id` | | |
| `max_per_charge`, `max_per_period`, `period` | `Money`, `Money`, `week`, `month`, `year` | |
| `valid_to`, `state` | §3.4 | |
| `used_in_period` | `Money` | |

### 2.6 `offer`, `grant`

The terms of an offer are a document of `configuration`; this module keeps what happens to it.

| Field | Type | Notes |
|---|---|---|
| `offer.id` | `ofr_` ID | |
| `offer.partner_id` | `ptn_` or empty | |
| `offer.audience` | level, segment, tags | |
| `offer.from`, `to` | instants | |
| `offer.budget`, `budget_used`, `budget_reserved` | `Money` or points | |
| `offer.per_person` | count and amount | |
| `offer.condition` | movement type, partner, minimum and maximum amount | |
| `offer.benefit` | `cashback`, `points`, `coupon`, `free_fee`, with value and cap | |
| `offer.state` | §3.5 | |
| `grant.party_id`, `offer_id`, `source_movement`, `value`, `state` | | `pending`, `paid`, `cancelled` |

### 2.7 `points_account` and `points_lot`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `ledger_account_id` | | One per person and points currency (`XP` code) |
| `debt` | points | Deducted from later earnings |
| `lot.earned`, `lot.remaining` | points | |
| `lot.state` | `pending`, `open`, `used`, `expired`, `cancelled` | |
| `lot.confirm_at`, `lot.expires_at`, `lot.source_movement` | instants, `mov_` | |

### 2.8 `coupon` and `referral`

| Field | Type | Notes |
|---|---|---|
| `coupon.code_hash`, `coupon.kind` | hash, `single`, `common` | |
| `coupon.uses_left`, `per_person`, `valid_from`, `valid_to`, `discount` | | |
| `coupon.borne_by` | `partner`, `institution` | |
| `referral.referrer_id`, `code`, `referee_id`, `state`, `reward_ids` | | §3.6 |

### 2.9 `health`

Per partner and hour: calls, errors, availability, payment requests, payment success share, complaints.

## 3. States

### 3.1 Partner

```mermaid
stateDiagram-v2
  [*] --> applied
  applied --> checking
  applied --> ended
  checking --> approved
  checking --> ended
  approved --> active
  approved --> ended
  active --> suspended
  suspended --> active
  active --> ended
  suspended --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `applied` | `market.ApplyAsPartner` is accepted |
| `applied` | `checking` | The item is in the queue `partner_review` |
| `checking` | `approved` | Two staff members approve |
| `applied`, `checking`, `approved` | `ended` | Refused or withdrawn (final) |
| `approved` | `active` | Contract, agreement, contacts and bank account are complete |
| `active` | `suspended` | Staff stop, automatic stop, or review overdue |
| `suspended` | `active` | Two staff members restore |
| `active`, `suspended` | `ended` | End of the partnership (final) |

### 3.2 Version of a mini app

```mermaid
stateDiagram-v2
  [*] --> draft
  draft --> submitted
  submitted --> testing
  testing --> draft
  testing --> approved
  approved --> rolling_out
  rolling_out --> live
  rolling_out --> stopped
  live --> stopped
  stopped --> rolling_out
  live --> retired
  stopped --> retired
  retired --> [*]
```

| From | To | When |
|---|---|---|
| — | `draft` | The partner creates it |
| `draft` | `submitted` | Submitted with a complete form |
| `submitted` | `testing` | Automatic checks pass; test area open |
| `testing` | `draft` | Rejected with reasons |
| `testing` | `approved` | Checklist complete and a second reviewer agrees |
| `approved` | `rolling_out` | Rollout starts |
| `rolling_out` | `live` | Full share reached without a stop rule |
| `rolling_out`, `live` | `stopped` | Manual or automatic stop |
| `stopped` | `rolling_out` | Two staff members restart |
| `live`, `stopped` | `retired` | A newer version is live, or the partner ends (final) |

### 3.3 Payment request

```mermaid
stateDiagram-v2
  [*] --> open
  open --> reviewing
  reviewing --> open
  open --> expired
  open --> cancelled
  reviewing --> processing
  processing --> paid
  processing --> not_paid
  paid --> [*]
  not_paid --> [*]
  expired --> [*]
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | The partner's server creates it |
| `open` | `reviewing` | The host calls `market.PreparePayment` |
| `reviewing` | `open` | The sheet is closed without approval, or the quote expires |
| `open` | `expired` | `market.requestLifetime` passed (final) |
| `open` | `cancelled` | The partner cancels (final) |
| `reviewing` | `processing` | The movement is submitted |
| `processing` | `paid` | `movement.completed` (final) |
| `processing` | `not_paid` | `movement.failed`, `movement.refused`, `movement.cancelled` or `movement.expired` (final) |

### 3.4 Mandate

```mermaid
stateDiagram-v2
  [*] --> active
  active --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | The customer approves it |
| `active` | `ended` | Ended by the customer, the partner or staff, or `valid_to` passed (final) |

### 3.5 Offer

```mermaid
stateDiagram-v2
  [*] --> scheduled
  scheduled --> running
  running --> paused
  paused --> running
  running --> ended
  paused --> ended
  scheduled --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `scheduled` | The configuration release is approved |
| `scheduled` | `running` | Start time reached |
| `running` | `paused` | Staff pause or the partner is suspended |
| `paused` | `running` | Staff resume |
| `scheduled`, `running`, `paused` | `ended` | End time, budget used up, or stopped (final) |

### 3.6 Referral

```mermaid
stateDiagram-v2
  [*] --> linked
  linked --> qualified
  linked --> lapsed
  qualified --> rewarded
  qualified --> refused
  rewarded --> [*]
  lapsed --> [*]
  refused --> [*]
```

| From | To | When |
|---|---|---|
| — | `linked` | A new person registers through the link |
| `linked` | `qualified` | The first real use (`MKT-113`) |
| `linked` | `lapsed` | `market.referralWindow` passed (final) |
| `qualified` | `rewarded` | Checks pass and both rewards are paid (final) |
| `qualified` | `refused` | A self-referral or limit check fails (final) |

## 4. How it works

```mermaid
sequenceDiagram
  participant M as mini app
  participant P as partner server
  participant W as market
  participant H as host app
  participant V as movement
  M->>P: order
  P->>W: RequestPayment
  W-->>P: request ID
  P-->>M: request ID
  M->>H: requestPayment(ID)
  H->>W: PreparePayment
  W->>V: Quote
  H->>H: review sheet and approval
  H->>V: Submit
  V-->>W: movement.completed
  W-->>P: signed notice
```

The mini app never receives the result from the host as proof; it asks its own server.

## 5. Requirements

### 5.1 Partners

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-001` | An organisation **MUST** apply in the business portal with `market.ApplyAsPartner`, with contract, data protection agreement, incident contacts and bank account; an incomplete application **MUST** be refused with `WLT-2201`. A second application of an organisation with a partner that is not `ended` **MUST** be refused with `WLT-2202`. | U, I, E | High | WIP |
| `MKT-002` | When an application is complete, the module **MUST** send it to the queue `partner_review` with kind, partner ID, priority, deadline and reason code, and **MUST** approve it only with two staff members who are different persons. | I, S | High | WIP |
| `MKT-003` | If the organisation of an applicant is not onboarded, or `party.statusChanged` shows it restricted or closed, then the module **MUST** refuse the application or suspend the partner. | I | High | WIP |
| `MKT-004` | A partner that receives payments **MUST** have an active merchant account of [merchants](merchants.md); every payment request **MUST** be prepared as a `merchant_payment` to its shop, and refunds, settlement and reserve **MUST** follow the merchant's terms. | I, S | High | WIP |
| `MKT-005` | The module **MUST** review each partner once per `market.reviewPeriod`; if the review is not done by the due date plus `market.reviewGrace`, the partner **MUST** be `suspended`. | F, I | High | WIP |
| `MKT-006` | When a partner is `suspended`, the module **MUST** hide its mini apps and offers, refuse new data access, payment requests and mandate charges with `WLT-2203`, and publish `market.partnerStatusChanged`, so that `consent` ends the records. Refunds **MUST** stay possible. | I, S | High | WIP |
### 5.2 Mini apps and review

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-010` | A mini app **MUST** be of kind `plugin` (built, reviewed, signed and released as every plugin with the security profile `partner`) or `web` (HTML5 in a separate web view with allow-listed addresses). | C, E | High | WIP |
| `MKT-011` | A `plugin` mini app **MUST** have own state and storage, no access to state, storage or events of other plugins, data sources only of the partner's upstream and the partner interface, and device functions only from the approved list of the mini app. | S, C | High | WIP |
| `MKT-012` | A `web` mini app **MUST** run with own storage, reach only allow-listed addresses, have no platform function except `requestConsent`, `requestPayment` and `getProfile`, and show a frame of the host with the partner's name and a close button. The functions of `MKT-012` **MUST** be shown by the host, never by the mini app, and a call **MUST** be refused if it comes from an address or version that is not listed. | E, S | High | WIP |
| `MKT-014` | Every new version **MUST** pass automatic checks (signature, address list, forbidden calls, size, performance, accessibility) and a review with the checklist of §2.2 by a reviewer and a second reviewer, also for a change of one text. | C, S, R | High | WIP |
| `MKT-015` | The module **MUST** give every partner a test area with test customers and test money that cannot reach live data or live money. `market.GetTestArea` **MUST** show its addresses, its keys by fingerprint and its test customers, and `market.ResetTestArea` **MUST** bring back its first state. | S, I | High | WIP |
| `MKT-016` | A version **MUST** be rolled out in the shares of `market.rolloutSteps`, each step kept for at least `market.rolloutStepTime`, to customers chosen by a stable hash of party ID and version. | U, E | Medium | WIP |
| `MKT-017` | If the version served differs from the hash of the approved artifact, then the host **MUST** refuse to open it and the module **MUST** stop it and alert staff. | S, F | High | WIP |
| `MKT-018` | A live version **MUST** be opened only with `market.OpenMiniApp`, which refuses customers below the age limit (`WLT-2204`) and states opening hours when closed. | U, E | Medium | WIP |
| `MKT-019` | A partner **MUST** be able to stop the own mini app or one of its versions at once with `market.StopMiniApp`, with the effect of `MKT-020`. The restart **MUST** be the same as after a stop by staff. | E, S | Medium | WIP |
### 5.3 Stopping

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-020` | One staff member with the permission **MUST** be able to stop a mini app, a version or a partner at once with a reason; open sessions **MUST** close and no new data access or payment be accepted within 60 s. A restart after a stop **MUST** need two staff members. | E, S, L | High | WIP |
| `MKT-021` | If the share of errors or the number of complaints of a mini app exceeds `market.stopErrorShare` or `market.stopComplaintCount` within `market.stopWindow`, with at least `market.stopMinCalls` calls, then the module **MUST** stop it and alert staff. | F, I | High | WIP |
| `MKT-022` | When a stop takes effect while a customer is on the review sheet, the module **MUST** refuse submission with `WLT-2203`; a payment already submitted **MUST** follow `movement` to its end. | F, I | High | WIP |
### 5.4 Data access

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-030` | The scopes `name`, `phone`, `email`, `age_over_18`, `address` and `level` **MUST** each be asked separately by the host, never by the mini app, and stored with `consent.Give` for the purpose `partner_share` with the partner as receiver. `age_over_18` **MUST** be given as yes or no only; the date of birth **MUST NOT** be given. | U, E, S | High | WIP |
| `MKT-031` | A mini app **MUST** be able to ask only for scopes approved in its version; any other scope **MUST** be refused with `WLT-2205`. | S | High | WIP |
| `MKT-032` | The partner **MUST** get a customer number that differs for each partner and cannot be derived from the party ID or another partner's number; party ID, phone and device identifiers **MUST NOT** be given as keys. | S, P | High | WIP |
| `MKT-033` | Data **MUST** be given only server to server, in exchange for a code bound to partner, customer and scopes, valid `market.codeLifetime` and usable once; a second use **MUST** be refused with `WLT-2206` and revoke the access of that code. | S, I | High | WIP |
| `MKT-034` | The module **MUST** ask `consent.Check` for each scope at each exchange and request, and give nothing when the answer is no or missing. | F, S | High | WIP |
| `MKT-036` | When `consent.withdrawn` for `partner_share` arrives, the module **MUST** refuse further use at once, tell the partner's server with the customer number within 10 s and require a confirmation of deletion within `market.deletionDays`. If the partner does not confirm deletion in time, then the module **MUST** alert staff, set the state `overdue` and be able to suspend the partner. | I, C, F | High | WIP |
| `MKT-038` | A partner **MUST NOT** receive balances, other movements, contacts, or access to the operating system beyond the approved list, through any operation or hook. | S | High | WIP |
| `MKT-125` | Where `access.required` of the pack is on, third parties with a licence **MUST** reach accounts and payments of a customer with the customer's consent and approval through a translator that speaks the standard of the place in front of the partner interface. The translator **MUST NOT** need a change in any module, holds no data and no right of its own, and passes the client certificate of the third party on. | C, S | High | SPEC |

### 5.5 Payments

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-040` | The partner's server **MUST** create a payment with `market.RequestPayment` with amount, unique reference, description and return data; a repeat with the same reference and content **MUST** return the same request, other content **MUST** be refused with `WLT-2207`. | C, I | High | WIP |
| `MKT-041` | The host **MUST** open the review sheet with the partner's registered name from this module, not from the mini app, and the approval **MUST** take place there; no payment **MUST** exist without a visible sheet, except a charge under a mandate. The customer **MUST** see the partner's name on the receipt and history entry of a partner payment. | E, S | High | WIP |
| `MKT-042` | If the amount is above a limit of the partner or the request is expired, used or of another partner, then the module **MUST** refuse with `WLT-2208` or `WLT-2209`. | U, S | High | WIP |
| `MKT-043` | When the same request is opened on two devices or approved twice, the module **MUST** allow exactly one movement. | P, I | High | WIP |
| `MKT-044` | The mini app **MUST** learn only the final state, from its server; the module **MUST** send the partner a signed notice of each final state, repeated until confirmed for `market.noticeRetry`, and answer `market.GetPaymentState`. | C, F | High | WIP |
| `MKT-045` | If the connection is lost after submission, then `market.GetPaymentState` **MUST** show `processing` until `movement` gives a final state, and the partner **MUST NOT** be told `paid` before `movement.completed`. | F, C | High | WIP |
| `MKT-046` | A refund **MUST** be asked by the partner with `market.RefundPayment`, up to the amount paid less earlier refunds, made as a movement of type `refund` from the partner's shop; without cover it **MUST** be refused with `WLT-1003`. | I, P | High | WIP |

### 5.6 Mandates

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-050` | A recurring payment **MUST** exist only as a mandate approved by the customer on a host sheet that shows partner, largest charge, largest sum per period, end date and how to end it. The customer **MUST** see all mandates in one list and end one with `session` only; a charge not yet submitted at that moment **MUST** be refused. The module **MUST** hand it to the engine with `movement.PutMandate` and end it with `movement.EndMandate`. | E, S, F | High | WIP |
| `MKT-051` | A charge **MUST** be refused with `WLT-2210` if it exceeds the charge or period limit, the mandate has ended, the partner is not `active` or consent for the data is withdrawn where the charge needs it. | U, P | High | WIP |
| `MKT-052` | A charge **MUST** be a movement by role `system` that refers to the mandate approval, and two charges at the same moment **MUST NOT** together exceed the period limit. | P, I | High | WIP |

### 5.7 Listing, money and health

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-060` | `market.ListMiniApps` **MUST** offer categories and search over live mini apps, and **MUST** publish an index with a link for every live mini app, without a sign-in where the store rules ask for it. Ranking **MUST** follow the published rules of the institution, and a paid place **MUST** be marked as paid in every list. | U, C, E, R | Medium | WIP |
| `MKT-061` | Every listing and frame **MUST** show "offered by" with the partner's name, age limit, opening hours, contact and complaint way. | E, A | Medium | WIP |
| `MKT-063` | The revenue share or fee of a partner **MUST** be a fee rule of `pricing` used by the movement; this module **MUST NOT** calculate money of its own, and payouts **MUST** be made by `settlement` from completed movements. | I | High | WIP |
| `MKT-064` | The module **MUST** give staff and the partner a statement per period with payments, refunds, fees and net amount that equals the movements. | I, P | High | WIP |
| `MKT-065` | The module **MUST** show per partner availability, errors, payment success and complaints on one page for staff and the partner, compare them with the service levels and alert staff when one is missed for `market.stopWindow`. | I, E | Medium | WIP |

### 5.8 Offers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-070` | Offers **MUST** have audience, period, budget, limit per person, condition, benefit and terms, be approved by a second person as a `configuration` release, and show the terms before use. Each campaign **MUST** have a result report with reach, uses, cost, budget left and refunds. | E, S | High | WIP |
| `MKT-071` | A benefit **MUST** be reserved in the budget in the same transaction that grants it; the sum of reserved and paid **MUST NOT** exceed the budget, also with many parallel payments. | P, I, L | High | WIP |
| `MKT-072` | If the budget, the limit per person or the period would be exceeded, then the module **MUST** grant nothing and tell the customer at once where the offer was shown, never a part unless the terms say so. | U, E | High | WIP |
| `MKT-073` | A grant **MUST** be given once per source movement and offer, however often `movement.completed` arrives. | P, F | High | WIP |
| `MKT-074` | A grant **MUST** stay `pending` for `market.benefitHold`; if `movement.linked` reports a refund, reversal or return of the source before, then the grant **MUST** be cancelled or reduced in proportion and its budget freed. | I, F | High | WIP |
| `MKT-075` | Cashback and free fee **MUST** be paid as a movement of type `promotion_credit`, points as `points_earn`; a free fee **MUST** repay exactly the fee paid. | I | High | WIP |
| `MKT-076` | Marketing about an offer **MUST** be sent only to persons for whom `consent.Check` of `marketing` answers yes at sending time. | I, S | High | WIP |

### 5.9 Points

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-080` | Points **MUST** be held in the ledger in the points currency on account codes `2700` and `2710`; earned points **MUST** be booked only when confirmed, after `market.benefitHold`, by a `points_earn` movement. | I, P | High | WIP |
| `MKT-081` | Points **MUST** expire first in first out after `market.pointsLifetime`, booked as a `points_redeem` movement without money part, with a notice `market.expiryNotice` before. | I, P | High | WIP |
| `MKT-082` | A customer **MUST** be able to redeem open points for money on the own wallet, a fee or a partner coupon with `market.RedeemPoints`, at the rate shown, at least `market.minRedeem`. | E | Medium | WIP |
| `MKT-083` | If the points are not enough, then the redemption **MUST** be refused with `WLT-2220`; two redemptions at the same moment **MUST NOT** spend a point twice. | P, I | High | WIP |
| `MKT-084` | The balance of points **MUST NOT** be negative. If a refund takes points already spent, then the module **MUST** record the rest as debt and deduct it from later earnings. | P, I | High | WIP |
| `MKT-085` | The module **MUST** give a statement of points with each earning, redemption, expiry and deduction. The module **MUST** report the value of open and pending points at the redemption rate to `reporting` per day. | I, E | Medium | WIP |

### 5.10 Coupons

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-090` | A coupon **MUST** be a single code or a common code with validity, total and per-person limits, and a discount borne by the partner or the institution. | U | Medium | WIP |
| `MKT-091` | Codes **MUST** be at least 10 random characters for single codes and **MUST** be stored as keyed hashes; after `market.couponAttempts` failures in an hour the module **MUST** refuse further attempts of that person with `WLT-2222`. | S | High | WIP |
| `MKT-092` | A coupon **MUST** be applied visibly on the review sheet, with the original amount, discount and total; an invalid code **MUST** be refused with `WLT-2221` without saying why in detail. | E, S | High | WIP |
| `MKT-093` | A use **MUST** be reserved at the quote's submission, confirmed at `movement.completed` and freed at failure; concurrent uses **MUST NOT** exceed the limits. | P, F | High | WIP |

### 5.11 Referrals

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-110` | Each customer **MUST** have a personal link made with `market.CreateReferral`; a new person who registers through it **MUST** be linked once, to the first link used. The module **MUST NOT** send any message in the customer's name; the customer shares the link with the functions of the device. | E, S | Medium | WIP |
| `MKT-112` | Both sides **MUST** be rewarded only after the first real use of the new person, once per new person, up to `market.referralMax` rewards per referrer and year. | U, P | Medium | WIP |
| `MKT-113` | The first real use **MUST** be a completed movement of at least `market.referralMinAmount` to another party, not a transfer back to the referrer, within `market.referralWindow`. | U | Medium | WIP |
| `MKT-114` | If both sides share a device, identity document, account relation or phone number history, or the referee was a customer before, then the module **MUST** refuse the reward, record the reason and alert `risk` by an event. | S, I | High | WIP |

### 5.12 Partner pages, closing and end

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MKT-120` | A user of a partner **MUST** see in the business portal only the own versions, tests, payments, data requests, statements and keys, by the rights `company.partner.view`, `company.partner.create` and `company.partner.approve` of [business](business.md) §10.2. A new key **MUST** be confirmed by two persons of the partner; ending a key needs one. | S, E | High | WIP |
| `MKT-121` | Partner servers **MUST** sign every call with a partner key, with time and idempotency key; replay, wrong signature or wrong address **MUST** be refused with `WLT-2230`. | S, C | High | WIP |
| `MKT-122` | As a `ClosureParticipant` for a person, the module **MUST** list open points, pending grants, open requests and active mandates as obligations; at closing it **MUST** offer to redeem points, forfeit the rest with notice, end mandates and withdraw access. | I, E | High | WIP |
| `MKT-123` | When a partnership ends, the module **MUST** notify customers who have access, a mandate or an open payment, end mandates and offers, keep refunds possible until `market.endRefundDays`, require deletion of data (`MKT-036`) and end the partner keys after that. | E, I | High | WIP |
| `MKT-124` | If a payment or refund of an ending partner is still open at the end date, then the module **MUST NOT** remove the partner record or close the merchant account before it is final, and **MUST** alert staff. | F | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `market.ApplyAsPartner` | `business` | Apply as partner | `approve+` |
| `market.GetPartner` | `partner`, `staff` | Record, contract, contacts, limits, service levels, mini apps, and keys by fingerprint with last use | `session`, `permission` |
| `market.PutContacts` | `partner` | Contacts for incidents and complaints, opening hours | `approve` |
| `market.GetTestArea`, `ResetTestArea` | `partner` | Test area with its customers and keys | `session` |
| `market.ListPartners` | `staff` | By state and next review | `permission` |
| `market.DecidePartner` | `staff` | Approve, refuse, suspend, restore, end | `four-eyes+reason` |
| `market.PutMiniApp`, `SubmitVersion`, `StartRollout` | `partner` | Versions | `session` |
| `market.ListVersions`, `GetVersion` | `partner`, `staff` | Versions with test results, review and share of the rollout | `session`, `permission` |
| `market.ReviewVersion` | `staff` | Checklist and decision | `four-eyes+reason` |
| `market.StopMiniApp` | `partner`, `staff` | Immediate stop; a partner only its own | `approve`, `permission+reason` |
| `market.ResumeMiniApp` | `staff` | Restart | `four-eyes+reason` |
| `market.PutPaidPlace` | `staff` | Set or end a paid place of a live mini app | `four-eyes+reason` |
| `market.ListMiniApps` | `customer`, `system` | Listing and index | `none` |
| `market.OpenMiniApp` | `customer` | Open a mini app | `session` |
| `market.RequestScopes` | `customer` | Host shows and records scope consent, returns a code | `session` |
| `market.ExchangeCode`, `GetProfile`, `ConfirmDeletion` | `partner` | Data server to server | `none` |
| `market.ListAccess` | `customer`, `staff` | Partners with access and mandates | `session`, `permission` |
| `market.RequestPayment`, `GetPaymentState`, `CancelPayment`, `RefundPayment` | `partner` | Payments | `none` |
| `market.PreparePayment` | `customer` | Quote for the review sheet, with coupon | `session` |
| `market.ApproveMandate` | `customer` | Accept a mandate | `approve` |
| `market.ChargeMandate` | `partner` | Charge under a mandate | `none` |
| `market.ListPayments`, `ListDataRequests` | `partner`, `staff` | Payment requests and refunds; open requests to delete data. The customer appears only as `customer_no` | `session`, `permission` |
| `market.EndMandate` | `customer`, `partner`, `staff` | End a mandate | `session`, `permission+reason` |
| `market.ListOffers` | `customer` | Offers for the person | `session` |
| `market.PutOffer` | `staff` | Campaigns | `four-eyes` |
| `market.PauseOffer` | `staff` | Pause a campaign | `permission+reason` |
| `market.ListAllOffers`, `GetOfferReport` | `staff` | Campaigns with budget, use and result | `permission` |
| `market.GetPoints` | `customer` | Points | `session` |
| `market.RedeemPoints` | `customer` | Use points | `approve` |
| `market.CreateReferral` | `customer` | Referral link | `session` |
| `market.GetHealth`, `GetStatement` | `partner`, `staff` | Partner pages | `session`, `permission` |
| `market.RotateKey` | `partner`, `staff` | Add a key, end a key | `approve+`, `approve` to end a key, `permission` |
| `market.ListObligations`, `Close` | `system` | `ClosureParticipant` | `none` |

Server calls of partners carry the partner signature of `MKT-121`; `none` means no customer session.

## 7. Events

| Event | When | Content |
|---|---|---|
| `market.partnerApproved` | A partner was approved | Partner ID |
| `market.partnerStatusChanged` | Suspended, restored or ended | Partner ID, state, reason code |
| `market.miniAppListed`, `market.miniAppRemoved` | A mini app went live or was stopped or retired | Mini app ID, version, reason code |
| `market.paymentFinished` | A request reached a final state | Request ID, partner ID, movement ID, state |
| `market.mandateChanged` | Approved or ended | Party ID, partner ID, state |
| `market.accessRemoved` | Data access ended | Party ID, partner ID, scopes |
| `market.deletionOverdue` | Deletion not confirmed | Partner ID, count |
| `market.benefitGranted` | A grant was paid | Party ID, offer ID, value |
| `market.pointsEarned`, `market.pointsRedeemed` | Points booked or spent | Party ID, points |
| `market.pointsExpiring` | Notice before expiry | Party ID, points, date |
| `market.referralCompleted` | Both rewards paid | Referrer and referee IDs |
| `market.referralRefused` | A check failed | Referral ID, reason code |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2200` | `PARTNER_NOT_FOUND` | Unknown partner or mini app | This service is not available |
| `WLT-2201` | `APPLICATION_INCOMPLETE` | Document, contact or account missing | The missing items |
| `WLT-2202` | `PARTNER_EXISTS` | An open partner for the organisation | A partnership already exists |
| `WLT-2203` | `SERVICE_STOPPED` | Partner suspended or mini app stopped | This service is not available at the moment |
| `WLT-2204` | `AGE_LIMIT` | Below the age limit | This service is for persons from the age shown |
| `WLT-2205` | `SCOPE_NOT_ALLOWED` | Scope not approved for the version | — (partner) |
| `WLT-2206` | `CODE_INVALID` | Expired, used or wrong partner | — (partner) |
| `WLT-2207` | `REFERENCE_CONFLICT` | Same reference, other content | — (partner) |
| `WLT-2208` | `PARTNER_LIMIT` | Above the limit of the partner | This amount cannot be paid to this service |
| `WLT-2209` | `REQUEST_NOT_PAYABLE` | Expired, used, cancelled or foreign | This payment is no longer open. Start again in the service |
| `WLT-2210` | `MANDATE_LIMIT` | Above limit, ended or not allowed | — (partner) |
| `WLT-2220` | `POINTS_NOT_ENOUGH` | Balance too low or below minimum | The available points and minimum |
| `WLT-2221` | `COUPON_INVALID` | Unknown, expired, used up or not for this payment | This code cannot be used |
| `WLT-2222` | `COUPON_ATTEMPTS` | Too many failures | Too many attempts. Try again later |
| `WLT-2223` | `OFFER_NOT_AVAILABLE` | Ended, budget used up or person limit | This offer is no longer available |
| `WLT-2224` | `REFERRAL_NOT_ELIGIBLE` | Link used by an existing customer | The link cannot be used by this account |
| `WLT-2225` | `VERSION_NOT_APPROVED` | Rollout or open of an unapproved version | — (partner) |
| `WLT-2230` | `PARTNER_REQUEST_REFUSED` | Signature, time, replay or address | — (partner) |
| `WLT-2231` | `REFUND_NOT_POSSIBLE` | Not paid or window closed | — (partner) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `market.reviewPeriod` | 365 d | 90–365 d | Country, Institution | Four-eyes |
| `market.reviewGrace` | 30 d | 0–90 d | Institution | Four-eyes |
| `market.rolloutSteps` | 1%, 10%, 50%, 100% | ascending, last 100% | Institution | Four-eyes |
| `market.rolloutStepTime` | 24 h | 1 h–14 d | Institution | Live |
| `market.stopErrorShare` | 5% | 1–50% | Institution, by partner | Live |
| `market.stopComplaintCount` | 10 | 2–1,000 | Institution, by partner | Live |
| `market.stopMinCalls` | 200 | 10–100,000 | Institution | Live |
| `market.stopWindow` | 15 min | 5 min–24 h | Institution | Live |
| `market.codeLifetime` | 60 s | 10 s–5 min | Installation, Institution | Live |
| `market.deletionDays` | 30 d | 1–90 d | Country, Institution | Four-eyes |
| `market.requestLifetime` | 15 min | 2 min–24 h | Institution, by partner | Live |
| `market.noticeRetry` | 72 h | 1 h–7 d | Institution | Live |
| `market.benefitHold` | 14 d | 0–60 d | Institution, by offer | Four-eyes |
| `market.pointsLifetime` | 730 d | 180–3,650 d | Country, Institution | Dated |
| `market.expiryNotice` | 30 d | 30–90 d | Country, Institution | Dated |
| `market.minRedeem` | 100 points | 1–100,000 | Institution | Four-eyes |
| `market.couponAttempts` | 5 | 3–20 | Institution | Live |
| `market.referralMax` | 10 | 0–100 | Institution | Four-eyes |
| `market.referralMinAmount` | country value | above zero | Country, Institution | Four-eyes |
| `market.referralWindow` | 30 d | 7–180 d | Institution | Four-eyes |
| `market.endRefundDays` | 60 d | 14–180 d | Country, Institution | Four-eyes |
| `market.paidPlacesMax` | 0 | 0–3, for each list; 0 switches paid places off | Institution | Live |
| `market.rankingRule` | listed | each of `newest` and `youngest` at most once | Institution | Dated |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.market.view` | Read partners, versions, payments, health, campaigns | `market.ListPartners`, `GetPartner`, `ListVersions`, `GetVersion`, `ListAccess`, `ListPayments`, `ListDataRequests`, `ListAllOffers`, `GetOfferReport`, `GetHealth`, `GetStatement` |
| `wallet.market.partner` | Prepare or approve a partner decision | `market.DecidePartner`, `RotateKey`, `EndMandate`, `PutPaidPlace` |
| `wallet.market.review` | Prepare or approve the review of a version | `market.ReviewVersion` |
| `wallet.market.stop` | Stop a mini app or partner at once | `market.StopMiniApp`, `ResumeMiniApp` |
| `wallet.market.offer` | Prepare or approve offers | `market.PutOffer`, `PauseOffer` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `market` / `home` | Categories, search, mini apps, offers | signed in | Empty catalogue |
| `market` / `mini_app` | Frame with partner name, close button and the mini app | signed in, age limit | Stopped, closed, partner suspended |
| `market` / `offers` | Offers with terms | signed in | Budget used up |
| `market` / `points` | Balance, statement, redeem | signed in, `approve` to redeem | Expiring points |
| `market` / `partner_access` | Data access and mandates; remove | signed in | No partner |
| `market` / `refer` | Personal link and rewards | signed in | Limit reached |

**Home.** A `SearchField`, category tabs, cards with name, "offered by", age mark and "paid" mark, then offers. Offline shows the cached list with a notice.

**Mini app frame.** Host header with partner name, information button (contact, complaint, opening hours) and close; the mini app below. A stop closes the frame with "This service is not available at the moment".

**Partner access.** A card per partner: scopes, since when, last use, "Remove access"; a list of mandates with limits and "End". Each removal asks for confirmation.

**Points.** `MoneyText` balance in points, expiring amount with date, `InfiniteList` statement, redeem sheet with the value received.

The review sheet and scope sheet are pages of the plugin `market`; the confirmation belongs to the platform. On USSD: points balance.

## 12. Portal pages

- Partner application and documents (business portal)
- Mini app versions, test area and rollout (business portal)
- Payments, refunds, data requests, statements and keys (business portal)
- Health of the partner (business portal and staff)
- Partner review queue and decisions (staff)
- Version review checklist and stop button (staff)
- Offers, coupons and campaign results (staff)

Partner pages: [business portal](../ui/business-portal.md). Staff pages: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `MKT-002/a` | A complete application | The staff member who prepared approval also approves it | Refused; the state stays `checking` |
| `MKT-020/a` | 40 open sessions of a mini app | Staff stop it at 10:00:00 | All closed and no payment accepted by 10:01:00 |
| `MKT-021/a` | A stop share of 5% and 300 calls in 15 min | 24 calls fail | The mini app is `stopped` and staff are alerted |
| `MKT-030/a` | A mini app asks for `name` and `phone` | The customer allows only `name` | The partner receives the name and no phone number |
| `MKT-033/a` | A code was exchanged once | The partner exchanges it again | `WLT-2206`, the access of the code is revoked |
| `MKT-036/a` | A partner holds `name` | The customer removes access at 12:00:00 | Further requests are refused at once; the partner is told by 12:00:10 |
| `MKT-040/a` | Reference `R-1` for ETB 100 exists | `R-1` is sent again with ETB 200 | `WLT-2207`; the first request is unchanged |
| `MKT-043/a` | One request open on two phones | Both approve in the same second | One movement; the other gets `WLT-2209` |
| `MKT-045/a` | The connection drops after submission | The partner asks for the state | `processing`, later `paid` once, never `paid` before completion |
| `MKT-046/a` | A payment of ETB 500 with ETB 300 refunded | A refund of ETB 250 is asked | `WLT-2231`; ETB 200 is the largest possible |
| `MKT-051/a` | A mandate with ETB 1,000 per month and ETB 900 used | Two charges of ETB 100 arrive together | One succeeds, the other gets `WLT-2210` |
| `MKT-071/a` | A budget of ETB 10,000 with ETB 9,990 used and a cashback of ETB 10 | 100 payments complete at once | One grant, 99 get none, used is exactly ETB 10,000 |
| `MKT-074/a` | A payment of ETB 200 earned 20 points pending 14 days | It is refunded on day 3 | No points are booked and the budget is freed |
| `MKT-084/a` | 100 points earned and spent, then the source is refunded | A later purchase earns 130 points | 30 points are booked, debt is zero |
| `MKT-083/a` | 500 points | Two redemptions of 400 arrive together | One succeeds, the other gets `WLT-2220` |
| `MKT-091/a` | Five wrong codes in an hour | A sixth code, correct, is entered | `WLT-2222` |
| `MKT-114/a` | A referee registers on the referrer's phone | The referee makes a first payment | State `refused`, no reward, `market.referralRefused` |
| `MKT-123/a` | An ending partner with a paid order 10 days old | The customer asks for a refund after the end | The refund works until day 60, then `WLT-2231` |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| An order of two facts in `market.rankingRule` is written as one text, `youngest, newest`; a set of both is read in the order of the letters | A set of the release has no order | §9 |
| Opening hours follow the clock of the institution at the begin of the day | The time zone of the pack is the one of the institution (`CFG-003`) | §9 |
| Every payment is a partner request opened on the host sheet; the mini app never submits | The customer confirms on the institution's screen only | Decision record |
| Benefits and points wait `market.benefitHold` before booking | No money or points need to be taken back after a refund in the normal case | `market.benefitHold` |
| A free fee is repaid as cashback | The fee rules stay in `pricing` and need no special case | Change `pricing` |
| Partner customer numbers are random per partner | Partners cannot join their data | Decision record |
| Offer terms are `configuration` documents | One approval and versioning for all rules | — |
| A refund stays possible after suspension and, for a time, after the end | Customers are not harmed by a partner's fault | `market.endRefundDays` |
| Coupons apply only to partner payments | Other payments have no checkout of this module | Extend `market.PreparePayment` |
| The business rights of §10 (`company.owner` to apply, `company.partner.view`, `.create`, `.approve`) are asked of `business` by the module itself | The declarations have no column for them | The trait `Company` |
| A partner that names an object of another or an unknown one gets `WLT-0004`; so does a customer for a mini app never published | The two must look the same | — |
| An organisation that is not active is refused as an incomplete application, `WLT-2201` | No own code is declared | §8 |
| Approving an `active` partner is its yearly review; a restore renews the review only if it is late | No operation of its own exists for the review | Add an operation |
| Who signed a suspension may not sign the restart | The same rule as for a stop | — |
| Only an `active` partner puts, sends in and rolls out; a suspended one gets `WLT-2203` | Stricter reading of `MKT-006` | — |
| An artifact that was sent in is taken: no other version may carry it | A review counts for one version only | — |
| The hash a host reports stops nothing by itself; the module asks the platform and stops only on its word, and alerts in both cases | A stranger could send any hash and stop any mini app | The trait `Outside` |
| A person whose age is not known is below every age limit | Refuse what is not known | — |
| Health figures come only from a method of the module, once per report name, counted by database time since the last restart | No partner or customer may send figures | `HealthReport` |
| Opening hours are read in the institution's time, a fixed offset | The document names no time zone | `utc_offset_minutes` |
| A restarted version is rolled out again from the share it had and is `live` after one step time | Nothing is skipped by a stop and restart | — |
| A partner is given the union of what a customer granted to its mini apps that serve now; a repeated exchange never gets more than the first | A server call names no mini app | §2.3 |
| Scopes and notices are ended by this module; a partner keeps its customer number | The number joins the deletion duty to the person | — |
| A code is made from a secret of the running program and the request; only its hash is stored, and the answer of `market.ExchangeCode` keeps no data of the person | No token and no personal data at rest | — |
| A code shown by another partner is refused and stays usable by its own | A stranger must not end an access | — |
| `market.ExchangeCode`, `GetProfile` and `RequestScopes` also need a customer in good order, asked of `parties` | Stricter reading of `MKT-034` | The trait `People` |
| The limit per day counts the payments submitted and the charges taken by the partner in the last 24 hours; the limit per mandate bounds the sum of a period; a charge also keeps the limit per payment | Stricter reading of §2.1 | — |
| The period of a mandate is the week, month or year before the charge, not a calendar period | No stretch of one period holds more than the limit; `used_in_period` is summed, not stored | — |
| A partner whose live keys have all ended gets `WLT-2230`; the signature itself is checked before the module | `MKT-121` | — |
| A suspended partner may still read and refund; an ended one may not | Money back harms nobody; after the end only until the time of `MKT-123` | `market.endRefundDays` |
| `market.ListPayments` shows only requests that a person has opened | A row needs a customer number | — |
| A charge that was sent and has no answer stays counted in the period after the mandate ends | The engine may still carry it out | — |
| The public index shows every live mini app with its age limit; a signed-in customer sees those of the own age; the order and the paid places are those of the rows on `market.rankingRule` and `market.PutPaidPlace` below | Mini apps declare no level | — |
| `market.GetHealth` covers the last 24 hours; a share of nothing is zero beside its count of zero | The document names no time span | — |
| Offer terms reach the module only as an approved `configuration` release; it keeps a copy, and a change is `market.PutOffer` again by two of the staff | A release that is not read is no offer | The trait `Campaigns` |
| No operation resumes a paused offer, so it stays paused; a scheduled one cannot be paused | No operation and approval is declared for a restart; §3.5 has no such step for a scheduled offer | Add an operation |
| A refusal by `movement` is the known end of a benefit: it is cancelled, its budget freed and staff alerted | A budget is never held for something that cannot happen | — |
| No offer may answer to a movement that benefits or refunds make | A benefit must not earn a benefit | — |
| `market.RedeemPoints` has an added `target`: the own wallet, the fee of a completed movement of the person, or a partner coupon; the approval covers the request with it | `MKT-082` | — |
| Points pay at most the fee that `movement` states, once, and not one that a free fee offer repays | No fee is given back twice | The trait `Engine` |
| A coupon bought with points is a single code of a partner-borne offer with a fixed value equal to the value of the points at the rate shown; it works once the points are booked, and coupons not yet used keep their budget | At the rate shown, no more and no less | — |
| A redemption without an answer is asked again by `market.payBenefits` with the same movement, the longest untried first | No points are held because a customer does not repeat | — |
| A referral gives to each side the fixed value of the running offer for the movement type `referral` without audience or partner; both are reserved or neither | §9 declares no reward; budget, hold, refunds and payment are those of every benefit | A decision record |
| A person whose own referral was refused for a tie gets no link (`WLT-2224`); while `parties` cannot tell ties or newness, nothing is linked or rewarded | Unknown is never a yes | — |
| Without `market.referralMinAmount` no referral qualifies; `market.referralMax` counts the pairs reserved in the last 365 days | A country value has no default | Settings |
| A new partner key is the public part of a P-256 key, put forward by one person with `company.partner.approve` and `approve+` and confirmed by a second within three days; the staff only end keys | `MKT-120` asks for two persons of the partner; a private key cannot come in | Question to the lead |
| A signed call holds within five minutes of the database clock, once, at the one partner address; the signature is checked through a trait whose real side refuses | `MKT-121`; no library of this module checks signatures | The trait `Outside` |
| Closing lists open points, pending grants, open requests and active mandates; it ends mandates and access and forfeits the points with `market.pointsExpiring` of the day; pending money stays listed | `MKT-122` | — |
| At the end of a partnership only `market.RefundPayment` and `market.ConfirmDeletion` stay, until `market.endRefundDays`, enforced by the database; the keys end after that once no payment or refund is open, else staff are told once; `market.windDown` carries it out | `MKT-123`, `MKT-124`; an ended partner does nothing else | — |
| An ended partner may also call `market.ConfirmDeletion` until `market.endRefundDays` | `MKT-123` requires the deletion, so it can be confirmed; nothing else opens | None |
| Service levels are agreed with the approval by two of the staff and never changed after it | `MKT-065` names no operation for them | Question to the lead |
| What points have paid of a fee is taken off a free fee offer for the same movement | `MKT-075`: exactly the fee, and only once | None |
| A marketing message is tried three times, each after a new `consent.Check`; one that arrives without an answer may be sent again | §9 declares no setting | `marketing_tries` |
| A refund after a cashback or free fee was paid takes nothing back; booked points are taken back | `MKT-074` ends with the hold; `MKT-084` is for points | — |
| A discount of the institution is owed to the shop of the partner after `market.benefitHold`, less what was given back | A refund must not leave the discount with the partner | — |
| A failed payment frees a coupon use; a later refund does not give it back | Stricter reading of `MKT-093` | — |
| The code kind, total uses, bearer and common code of a coupon offer never change | Codes that are out keep their terms | A new offer |
| A single code is made by the key service from offer and source movement | A repeat hands out the same code and nothing stores it | The trait `Campaigns` |
| A person whom `parties` does not know sees and earns only offers without an audience; an offer is marketed to a person once | Unknown is never a yes | — |
| There is one points currency of the institution | `market.RedeemPoints` names none | A decision record |
| The reach of a campaign is the persons with a grant, a code or a marketing message | No view is recorded | — |
| A refund that arrives while cashback or a free fee is on its way is noted on the benefit and told to staff (`benefit_to_take_back`) once it is paid; they take it back with `movement.Reverse` | `MKT-074`; a reversal needs two people (`MOV-042`), so no program takes money back | An automatic movement type |
| A refund of a refund is followed to eight steps and gives back what it took from a pending benefit, within budget and person limits; booked points that were taken back and a cancelled referral reward stay gone | `MKT-074`; no movement books points a second time | Question to the lead |
| One completed movement is weighed against at most 200 offers that can apply to it; more is told to staff (`offers_cut`) | A cut is never silent | `MOST_OFFERS` |
| `market.forgetCalls` deletes signed calls an hour old; none is taken 900 seconds after its signing | `MKT-121` | — |
| Only a live key takes a signed server call | `MKT-015`: a test key reaches no live data | A test address for server calls |
| The database refuses a missing answer or value where money or a check depends on it | Unknown is never a yes | — |
| The maintainer had the builder decide (2026-12-26): `market.PutPaidPlace` sets or ends a paid place, by two of the staff with a reason; no price or money is booked here | `MKT-060` needs a place to mark | Decision record |
| `market.PutPaidPlace` needs the existing permission `wallet.market.partner` | No new right is made here | Question to the lead |
| `paid` is true only where the entry stands at its paid position; the database computes it from the running place, and the module cannot write places | A mark says why an entry stands there | — |
| A place counts only in the list it was set for: a category, or the list without a category; one place for each mini app and list, changed by its `etag` | No two places can overlap | — |
| Running places above `market.paidPlacesMax` take turns by the hour of the database clock, in the order of their IDs | Fair, and the same for every person | `market.turn_place` |
| The first page names the paid entries in its token, and later pages leave them out | No entry is shown twice or lost between pages | — |
| A running place keeps its start; a new start is not before now; an ended place keeps its row and `etag` | No time in the past | — |
| The order is `market.rankingRule`: `newest` (when the mini app was made) and `youngest` (lowest age limit first), then the ID; without a rule in force it is `listed`, the order of the IDs; the answer names it as `ranking_rule` | The module holds no names (they are in `parties`) and counts no openings | A new fact with its data |
| The module holds no region of a mini app, so a place is hidden by age, stop and partner state alone | No region rule exists to apply | Question to the lead |
| Paid places are shown to the staff alone, in `market.GetPartner` | They need the `etag`; a partner sees no places | Add an operation |
