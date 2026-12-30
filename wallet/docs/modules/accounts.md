# Accounts and Wallets View (`ACC`)

One view shows everything a person holds: wallets, linked bank accounts, cards, loans, savings and groups, with balances and their age, one history per account, receipts, statements and official letters. The module keeps links, choices and a history index. It never keeps the authoritative balance and never moves money itself.

| | |
|---|---|
| Module | `accounts` · prefix `ACC` · risk High |
| Depends on | `wallets`, `movement`, `connectors`, `parties`, `configuration` |
| Used by | `insights`, `support`, `operations`, the plugins `home` and `accounts` |
| Package and schema | `wallet/backend/modules/accounts`, package `account`, schema `account` in `core` (names and notes in schema `account` in `vault`) |
| Errors | `WLT-1750` to `WLT-1799` |

## 1. Scope

**In:** the combined view, links to bank accounts, own names, order and visibility, amounts hidden, rights of viewing, history and search, receipts and their verification, statements and letters, sharing of account details, estimated total, content of `home`, live updates, balance and history on USSD.
**Out:** balances and holds themselves (`wallets`, the core), movements (`movement`), cards, loans, savings and groups and their amounts (`cards`, `lending`, `savings`), payees (`transfers`), fees (`pricing-limits`), texts and delivery of messages (`messages`), spending analysis (`insights`).

## 2. Data

### 2.1 `link`

One row for each thing a party sees.

| Field | Type | Notes |
|---|---|---|
| `id` | `acc_` ID for bank accounts; otherwise the ID of the thing | |
| `party_id` | `pty_` ID | Who sees it |
| `kind` | `wallet`, `bank_account`, `card`, `loan`, `savings`, `group` | |
| `ref` | `wal_`, core reference, `crd_`, `lon_`, `sav_`, `grp_` ID | Core references are `secret` |
| `right` | `owner`, `joint_holder`, `guardian`, `viewer` | |
| `currency` | code | |
| `status` | §3.1 | |
| `nickname` | text, up to 30 characters | `personal` |
| `position`, `hidden`, `on_start` | integer, boolean, boolean | |
| `last_reading` | available, booked, time | For display only, never for a decision on money |

### 2.2 `entry`

The history index, one row per account and item.

| Field | Type | Notes |
|---|---|---|
| `id` | ID | |
| `link_id` | | |
| `movement_id` | `mov_` ID or empty | |
| `source_ref` | ledger line or core entry reference | Unique per link |
| `direction` | `in`, `out` | |
| `amount`, `fee`, `tax` | `Money` | |
| `state` | `pending`, `completed`, `failed`, `returned`, `reversed`, `refunded` | |
| `type`, `category` | movement type, code | Category as delivered by `insights` events, else `other` |
| `counterparty_ref` | party ID or external key | |
| `merchant_category`, `biller_kind`, `label_key` | codes or empty | Where the movement or core entry has them; used by `insights` for categories |
| `taken_over` | boolean | Entry of an earlier system: read only, no movement, no receipt (`ACC-038`) |
| `booked_at`, `created_at` | instant | |

### 2.3 `note` (vault)

| Field | Type | Notes |
|---|---|---|
| `entry_id`, `party_id` | | |
| `note`, `payee_name` | text | `personal`; encrypted; search terms as keyed hashes of word prefixes |

### 2.4 `document`

| Field | Type | Notes |
|---|---|---|
| `id` | `rpt_` ID | |
| `kind` | `statement`, `receipt`, `account_proof`, `balance_certificate` | |
| `party_id`, `link_id`, `movement_id` | | |
| `from`, `to`, `language`, `format` | dates, tag, `pdf`, `csv` | |
| `state` | §3.2 | |
| `object_ref`, `hash` | `secret`; bytes | |
| `token_hash`, `short_code` | `secret`; text | For verification |
| `expires_at` | instant | |

### 2.5 `preference`

| Field | Type | Notes |
|---|---|---|
| `party_id` | | |
| `amounts_hidden` | boolean | |
| `start_sections`, `quick_actions` | ordered codes | |
| `widget_amounts` | boolean, default false | |

## 3. States

### 3.1 Link

```mermaid
stateDiagram-v2
  [*] --> active
  active --> limited
  limited --> active
  active --> removed
  limited --> removed
  removed --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | A wallet opened, a bank account linked, a card issued, a loan disbursed, a saving opened, a group joined, a relation added |
| `active` | `limited` | The source is blocked, dormant or closed, or frozen for a card |
| `limited` | `active` | The source is usable again |
| `active`, `limited` | `removed` | Unlinked by the customer, relation ended, relationship closed, or a closed source older than `account.closedKeep` |

`removed` is final; linking again creates a new link.

### 3.2 Document

```mermaid
stateDiagram-v2
  [*] --> awaiting_payment
  [*] --> producing
  awaiting_payment --> producing
  awaiting_payment --> cancelled
  producing --> ready
  producing --> failed
  ready --> expired
  cancelled --> [*]
  failed --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `awaiting_payment` | A letter with a fee was prepared |
| — | `producing` | A free document was requested |
| `awaiting_payment` | `producing` | The fee is reserved |
| `awaiting_payment` | `cancelled` | The quote expired or the fee was refused |
| `producing` | `ready`, `failed` | Produced, and a fee is booked; or three attempts failed, and the reservation of the fee ends |
| `ready` | `expired` | `account.documentKeep` passed; the file is deleted, the verification record stays |

Final: `cancelled`, `failed`, `expired`.

## 4. Sources of the view

| Kind | Link made from | Amount read from |
|---|---|---|
| `wallet` | `wallet.opened`, `wallet.statusChanged` | `wallet.GetBalance`, with holds |
| `bank_account` | `account.LinkBankAccount`, `onboarding.completed` | `core_banking.GetBalance` |
| `card` | `card.issued`, `card.frozen`, `card.replaced`, `card.cancelled` | the page calls `card.List` |
| `loan` | `lending.disbursed`, `lending.repaid` | the page calls `lending.GetLoan` |
| `savings` | `savings.goalCreated`, `savings.depositOpened` | the page calls `savings.ListHoldings` |
| `group` | `savings.groupInvited` after acceptance | the page calls `savings.ListHoldings` |

The module calls only the modules it depends on. A page that shows amounts of other modules calls those modules directly, section by section.

## 5. Requirements

### 5.1 The combined view

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-001` | `account.List` **MUST** return every link of the principal grouped by kind, with name, masked number, currency, right and status, in the order chosen by the customer. | C, E | Medium | WIP |
| `ACC-002` | The module **MUST NOT** store an authoritative balance; amounts of wallets and bank accounts **MUST** be read from `wallets` or the connector at the time of reading, with a cache of at most `account.balanceCache`. | I | High | WIP |
| `ACC-003` | Every amount returned **MUST** carry the time at which the source gave it. | U, C | High | WIP |
| `ACC-004` | If a source cannot be reached within its time-out, then the module **MUST** return the last reading marked `stale` with its age, and **MUST** return the other accounts normally. | F, E | High | WIP |
| `ACC-005` | While a value is older than `account.staleAfter`, the module **MUST** mark the account `payable: false` with `WLT-1751`, and the page **MUST** disable paying from it with the explanation. | F, E | High | WIP |
| `ACC-006` | If no reading has ever been made, then the module **MUST** show the account without an amount and never as zero. | F | High | WIP |
| `ACC-007` | Available and booked amounts **MUST** be returned separately, with a list of holds giving amount, reason and end. | I, E | High | WIP |
| `ACC-008` | Totals **MUST** be given per currency over wallets and bank accounts that the principal owns or holds jointly; cards, loans, savings and viewed accounts are not included. | U, P | High | WIP |
| `ACC-009` | Where several currencies exist, the estimated total in the main currency **MUST** be marked as an estimate and carry the mid rate and its time from `fx_rates.GetRates`; if a rate is missing or older than `account.rateMaxAge`, the estimate is omitted. | U, F | Medium | WIP |
| `ACC-010` | Each amount **MUST** be formatted with the decimals of its currency. | U | Medium | WIP |

### 5.2 Linking and status

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-011` | `account.LinkBankAccount` **MUST** link only an account that the core reports for the bank customer already proven for the party, or for which that customer is a holder, after approval. | S, C | High | SPEC |
| `ACC-012` | If the account is not of that customer, is unknown or closed, then the module **MUST** refuse with `WLT-1752`, giving the same answer and duration for each case (`ARC-062`). | S | High | WIP |
| `ACC-013` | When the same account is linked again, also at the same time, the module **MUST** return the existing link. | P, I | Medium | WIP |
| `ACC-014` | A bank account that is blocked, dormant or closed **MUST** be shown with that status, the reason class and what to do, and **MUST NOT** be offered as source of a payment. | C, E | High | WIP |
| `ACC-015` | Entries and reason codes of the core **MUST** be translated by tables of the connector; an unknown code **MUST** be shown as the general text and reported to staff. | C | Medium | SPEC |
| `ACC-016` | When the customer unlinks a bank account, the module **MUST** remove the link and its index, keep receipts and statements already produced, and **MUST NOT** change the account at the core. | I | Medium | WIP |

### 5.3 Rights and privacy of view

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-020` | Every operation **MUST** check the right of the principal on the link: owner and joint holder see all; a guardian sees the ward's accounts; a viewer only reads the accounts granted. | S | High | WIP |
| `ACC-021` | If a principal asks for an account or entry without a right to it, then the module **MUST** answer `WLT-0004`. | S | High | WIP |
| `ACC-022` | When a relation ends (`party.relationEnded`), the module **MUST** remove the links that rested on it within 5 s. | I, S | High | WIP |
| `ACC-023` | A viewer **MUST NOT** see own notes of others, share details or order letters. | S | High | WIP |
| `ACC-024` | When amounts are hidden, every page of every plugin, including widgets and notices, **MUST** show masked amounts until the customer shows them again. | E | Medium | SPEC |
| `ACC-025` | A hidden account **MUST** be left out of the start page and total but stay reachable in the list of hidden accounts. | E | Low | WIP |

### 5.4 History and search

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-030` | The history of an account **MUST** be built from movements and core entries, and an item known by both **MUST** appear once, matched by movement reference or network reference. | P, I | High | WIP |
| `ACC-031` | If an event or core entry is delivered again or out of order, then the module **MUST** not create a second entry nor replace a final state by an earlier one. | P, C | High | WIP |
| `ACC-032` | Pending items **MUST** be listed first; completed ones follow ordered by booking time and ID, so that pages with a cursor give no gap and no repeat while new items arrive. | P | Medium | WIP |
| `ACC-033` | `account.ListEntries` **MUST** filter by type, counterparty, amount range, period, direction, state and category, and combine filters. | U, I | Medium | WIP |
| `ACC-034` | `account.Search` **MUST** find entries by words of payee names and own notes of the principal only, without plain text of names in `core`. | S, I | High | WIP |
| `ACC-035` | At least `account.historyOnline` months **MUST** be listed directly; older periods **MUST** be produced on request, with a progress state, within `account.olderWait`. | I, E | Medium | WIP |
| `ACC-036` | If the index lacks entries or lags more than `account.indexLag`, then the answer **MUST** state the time up to which it is complete (`as_of`), and the module **MUST** repair it from the sources. | F, I | High | WIP |
| `ACC-037` | `account.GetEntry` **MUST** return the details of the movement with its timeline, and for a returned or reversed payment the link to the other movement. | C | Medium | WIP |
| `ACC-038` | Entries taken over from an earlier system **MUST** be read only and marked with the name of that system. They **MUST NOT** be linked to a movement, counted for limits, summed with new entries in a statement of the new system, or offered for a dispute as a movement; a repeated batch **MUST NOT** create a second entry. | I, P | High | WIP |

### 5.5 Receipts and verification

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-040` | Every completed payment **MUST** have a receipt with reference, times, amounts, fee, tax, masked parties, network reference and state, as picture and PDF. | E | Medium | WIP |
| `ACC-041` | If a receipt is asked for a movement that is not `completed`, then the module **MUST** refuse with `WLT-1755` and show the state only. | S, E | High | WIP |
| `ACC-042` | A receipt and a letter **MUST** carry a QR code with a random token of at least 128 bits and a short code, and no personal data in the address. | S | High | WIP |
| `ACC-043` | `account.VerifyDocument` **MUST** answer genuine or unknown, the present state including reversed or returned, and no field that is not on the document. | S, E | High | WIP |
| `ACC-044` | If more than `account.verifyRateLimit` verifications per minute come from one address, or a token does not exist, then the module **MUST** answer `WLT-0009` or "unknown" without revealing anything else. | S, L | High | WIP |
| `ACC-045` | When the state of a payment changes after a receipt was issued, verification **MUST** show the new state within 5 s. | I, E | High | WIP |

### 5.6 Statements and letters

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-050` | `account.RequestStatement` **MUST** accept any period up to 12 months, PDF or CSV, and a language of the institution; a longer or future period is refused with `WLT-1756`. | U, E | Medium | WIP |
| `ACC-051` | The opening balance plus all entries of a statement **MUST** equal the closing balance and agree with the ledger or core; if not, the module **MUST** set `failed`, alert staff and issue nothing. | P, I | High | WIP |
| `ACC-052` | A PDF **MUST** be sealed with the institution's document key through a role that may sign (`ARC-002`), and **MAY** be protected by a password chosen by the customer, which **MUST NOT** be stored. | S, I | High | WIP |
| `ACC-053` | A CSV **MUST** neutralise cells that a spreadsheet would read as a formula. | S, P | Medium | WIP |
| `ACC-054` | A statement of up to 10,000 entries **MUST** be ready within 60 s; a larger or slower one is announced in the inbox when `account.statementReady` is published. | L, E | Medium | WIP |
| `ACC-055` | When `account.monthlyDay` of a month is reached, the module **MUST** produce the monthly statement once per account and period, also after a restart. | F, I | Medium | WIP |
| `ACC-056` | A letter with a fee **MUST** be prepared with `account.PrepareDocument`, priced by `movement.Quote` of type `fee` with `service_step`, and produced when the fee is reserved. The fee **MUST** be booked only when the letter is `ready`; if production fails, then the reservation **MUST** end. | I, F | High | WIP |
| `ACC-057` | If the same request is repeated while a document is `producing`, then the module **MUST** return that document and charge nothing again. | P, I | Medium | WIP |

### 5.7 Sharing, top-up and pages

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ACC-060` | `account.Share` **MUST** give account details as text and as receive code ([types](../contracts/types.md) §2.1), with an optional amount, only for an account that can receive and is owned or held jointly. | E, S | Medium | WIP |
| `ACC-061` | `account.PrepareTopUp` **MUST** return a quote of `bank_transfer_in` or `bank_transfer_out` between the wallet and a linked account of the same party, and **MUST** refuse with `WLT-1751` or `WLT-1753` if the source is stale or limited. | E, S | High | WIP |
| `ACC-062` | If the core does not answer a top-up in time, the module **MUST** show the movement as `pending` and **MUST NOT** start it again. | F | High | WIP |
| `ACC-063` | The `home` plugin **MUST** show last known content within 500 ms and current content within 2.5 s (`QLT-007`), each section failing on its own. | E, F | Medium | SPEC |
| `ACC-064` | When a balance or state changes, an open page **MUST** show it within 2 s, and after a lost stream it **MUST** resume or reload (`ARC-075`). | E, F | Medium | SPEC |
| `ACC-065` | A widget on the phone's home screen **MUST** show no amount unless the customer allowed it, and none while amounts are hidden or the person is signed out. | E, S | High | SPEC |
| `ACC-066` | On USSD the module **MUST** give balances, the last 5 movements, and a mini statement of `account.miniStatementCount` movements by SMS, at most `account.miniStatementPerDay` times a day, else `WLT-1757`. | E | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `account.List`, `Get` | `customer`, `merchant`, `business`, `staff` | The view and one account | `session`, `permission` |
| `account.ListEntries`, `GetEntry`, `Search` | `customer`, `merchant`, `business`, `staff` | History | `session`, `permission` |
| `account.GetReceipt` | `customer`, `merchant`, `business`, `staff` | Receipt of a payment | `session`, `permission` |
| `account.VerifyDocument` | `public` | Check a receipt or letter | `none` |
| `account.RequestStatement`, `GetStatement` | `customer`, `business`, `staff` | Statements | `session`, `permission+reason` |
| `account.RequestMiniStatement` | `customer` | Mini statement by SMS, on USSD only | `session` |
| `account.ListDocuments` | `customer`, `business`, `staff` | Statements and letters of a link with their state | `session`, `permission` |
| `account.ListBankAccounts` | `customer` | Accounts at the institution that can be linked, masked | `session` |
| `account.PrepareDocument` | `customer`, `business` | Quote for a paid letter | `session` |
| `account.LinkBankAccount` | `customer` | Link a bank account | `approve` |
| `account.UnlinkBankAccount` | `customer` | Remove a link | `session` |
| `account.SetNickname`, `SetHidden`, `SetOrder`, `SetNote` | `customer` | Own choices | `session` |
| `account.GetPreferences`, `SetPreferences` | `customer` | Start page, hidden amounts, widgets | `session` |
| `account.Share` | `customer` | Details to receive money | `session` |
| `account.PrepareTopUp` | `customer` | Quote between wallet and bank account | `session` |
| `account.ImportEntries` | `system` (`migration`) | Take over the history of an earlier system, in batches with a key | `none` |
| `account.RebuildIndex` | `staff`, `system` | Build the history index of one link again from its sources | `permission+reason`, `none` |

The page that verifies a receipt is served by `business` without sign-in; it calls only `account.VerifyDocument`. All other customer operations arrive as sealed calls through `api`.

## 7. Events

| Event | When | Content |
|---|---|---|
| `account.linked` | A link was made | Party ID, link ID, kind, right |
| `account.unlinked` | A link was removed | Party ID, link ID, kind, reason code |
| `account.entryAdded` | An entry was added to the index or reached a final state | Link ID, entry ID, movement ID, direction, amount, type, state |
| `account.statementReady` | A document is ready | Party ID, document ID, kind |
| `account.miniStatementRequested` | A mini statement by SMS was asked for | Party ID, link ID, document ID |
| `account.balanceStale` | A source failed longer than `account.staleAfter` | Link kind, source code |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1750` | `SOURCE_UNAVAILABLE` | No value can be read and none is known | The balance cannot be read at the moment |
| `WLT-1751` | `BALANCE_TOO_OLD` | Value older than the limit | Paying from this account is paused until it can be read again |
| `WLT-1752` | `LINK_NOT_POSSIBLE` | Account not the customer's, unknown or closed | This account cannot be linked. A branch can help |
| `WLT-1753` | `ACCOUNT_LIMITED` | Blocked, dormant or closed | The reason and what to do |
| `WLT-1754` | `RIGHT_TOO_LOW` | A viewer tries an owner action | This action needs the account holder |
| `WLT-1755` | `NO_RECEIPT_YET` | Movement not completed | A receipt exists when the payment is completed |
| `WLT-1756` | `PERIOD_INVALID` | Period too long or in the future | Choose up to 12 months in the past |
| `WLT-1757` | `MINI_STATEMENT_LIMIT` | Daily number reached | The limit of today is reached |
| `WLT-1758` | `DOCUMENT_FAILED` | Production failed | The document could not be made. It will be tried again or the fee returned |
| `WLT-1759` | `HISTORY_PREPARING` | Older period not yet ready | The older history is being prepared |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `account.balanceCache` | 5 s | 0–60 s | Installation, Institution | Live |
| `account.staleAfter` | 15 min | 1 min–24 h | Institution | Four-eyes |
| `account.rateMaxAge` | 24 h | 5 min–72 h | Institution | Live |
| `account.indexLag` | 60 s | 10 s–15 min | Installation | Live |
| `account.historyOnline` | 13 months | 13–84 months | Country, Institution | Four-eyes |
| `account.olderWait` | 5 min | 1–60 min | Installation | Live |
| `account.closedKeep` | 13 months | 0 d–7 y | Country, Institution | Four-eyes |
| `account.documentKeep` | 90 d | 7 d–10 y | Institution | Four-eyes |
| `account.monthlyDay` | 1 | 1–28 | Institution | Dated |
| `account.verifyRateLimit` | 30 per min | 5–300 | Installation, Institution | Live |
| `account.verifyBaseUrl` | institution domain | an HTTPS address of the institution | Institution | Four-eyes |
| `account.miniStatementCount` | 5 | 3–10 | Institution | Live |
| `account.miniStatementPerDay` | 3 | 0–20 | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.account.view` | Read the view, history and receipts of a customer opened in operations | `account.List`, `Get`, `ListEntries`, `GetEntry`, `Search`, `GetReceipt`, `ListDocuments` |
| `wallet.account.documents` | Produce a statement or letter for a customer, with a reason | `account.RequestStatement`, `GetStatement` |
| `wallet.account.reindex` | Rebuild a history index | `account.RebuildIndex` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `home` / `overview` | Balances, quick actions, next events, last movements, notices, offers | signed in | Stale values, amounts hidden |
| `home` / `search` | Search people, services, movements, help | signed in | No result |
| `home` / `customise` | Choose sections, quick actions, widgets | signed in | |
| `accounts` / `list` | All accounts grouped with totals | signed in | Source down, limited account |
| `accounts` / `detail` | One account, holds, history with filters | signed in | Preparing older history |
| `accounts` / `entry` | Movement details, timeline, note, receipt | signed in | Reversed or returned |
| `accounts` / `statements` | Request and list documents | signed in | Producing, fee to approve |
| `accounts` / `link` | Link a bank account | signed in, `approve` | Not possible |
| `accounts` / `share` | Details and QR | signed in | |

**`overview`.** From the top: greeting and role switch, total per currency (`MoneyText`, estimate marked), account cards with age when stale, quick actions chosen by the customer, next events (due bills from `payment`, requests and schedules from `transfer`, each section calling its owner), last movements (`TransactionListItem`), notices, offers only when `market.ListOffers` returns them for a consenting customer. `SkeletonLoader` first, then last known content.
**`detail`.** Available and booked with explanation of holds (bottom sheet listing reason and end), disabled pay button with reason when stale or limited, `SearchField`, filter chips, `InfiniteList` with pending items on top, `as_of` line when incomplete.
**`entry`.** Amount, parties (`MaskedText`), fee and tax, `StatusTimeline`, note field, receipt as picture and PDF with `QrCodeView`, dispute link to `support`. Not marked `secure`.
**`share`.** Holder name, number (`IbanInput` format), amount field (`AmountInput`), `QrCodeView`, share button.
**`search`.** `SearchField`; groups for people (`transfer.ListPayees`), services, movements (`account.Search`) and help (`support.SearchHelp`).
**USSD.** Balance per account, last 5 movements, mini statement by SMS.

## 12. Portal pages

Accounts and history of a customer, documents, unknown core codes, index repair: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `ACC-004/a` | Core down, last reading 12 min old | The list is opened | The bank account shows the amount marked stale with 12 min; wallets are current |
| `ACC-005/a` | `staleAfter` 15 min, reading 20 min old | A top-up from that account is prepared | `WLT-1751`; button disabled |
| `ACC-006/a` | A new link while the core is down | The list is opened | No amount shown, not 0.00 |
| `ACC-008/a` | ETB 500.00 and ETB 250.00 wallets, USD 20.00, a loan of ETB 900.00 | Totals are read | ETB 750.00 and USD 20.00; the loan is not counted |
| `ACC-013/a` | One account | Two link requests arrive at once | One link |
| `ACC-021/a` | An `acc_` ID of another person | `account.ListEntries` is called | `WLT-0004` |
| `ACC-030/a` | A top-up of ETB 100.00 known as movement and as core entry | The history is read | One entry |
| `ACC-031/a` | A completed entry | An older `pending` event is redelivered | The entry stays `completed` |
| `ACC-032/a` | Page 1 of 20 read, 3 new items arrive | Page 2 is read | No item repeats or is missing |
| `ACC-043/a` | A receipt for ETB 1,000.00 whose payment is later reversed | A shop scans it | Genuine, state reversed, nothing more than on the receipt |
| `ACC-044/a` | 31 requests in one minute from one address, limit 30 | The 31st arrives | `WLT-0009` |
| `ACC-051/a` | Opening 100.00, entries +50.00 and −20.00, ledger closing 125.00 | A statement is produced | `failed`, staff alerted, no file |
| `ACC-054/a` | 10,000 entries | A PDF is requested | Ready within 60 s |
| `ACC-056/a` | A certificate with fee ETB 50.00 | The quote expires unapproved | `cancelled`, nothing charged |
| `ACC-057/a` | A letter `producing` | The request is repeated | The same document ID, one fee |
| `ACC-062/a` | The core does not answer a top-up of ETB 200.00 | The customer presses again with the same key | The same movement, `pending`, one hold |
| `ACC-065/a` | Widget amounts off | The widget is drawn | Names only, no figure |
| `ACC-066/a` | 3 mini statements sent today | A fourth is asked on USSD | `WLT-1757` |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A last reading is stored with the link for display | A value with its age is needed when a source is down; no decision on money uses it | — |
| Names and notes used for search are in `vault` | `core` holds no names ([architecture](../architecture.md) §8) | — |
| Cards, loans, savings and groups are linked by events; pages read their amounts from the owning module | The module may not call services that depend on it | Change the module map |
| Totals count only money the customer can spend or holds jointly | Loans and limits would overstate what is held | — |
| The estimate uses the mid rate and is omitted when old | A rate with margin would suggest an offer to exchange | `account.rateMaxAge` |
| Document verification is public but answers only what the document states | A shop needs no sign-in to detect a forgery | `account.verifyRateLimit` |
| A failed paid letter is raised to staff for the return of the fee | A return is a reversal with two persons (`MOV-042`) | — |
| `account.LinkBankAccount` asks the port `Approvals` with the approval, the hash of the confirmed content, operation, act, party, key, channel and the account number of the request; only a yes that names this approval and person links. Without the port it is refused (`WLT-0013`) | The end and the reference of the content stand in the kept approval, which the module does not hold | To link: `wallet/proofs` declares the subject `account_bank_link` (its list is empty, so `content` refuses it today) and the composing program wires the port |
| The approval is checked, and used for this key, before the core is asked | Without an approval of a number nobody learns anything about it | — |
| A number that the core lists twice, a reference under two entries and an empty reference are refused with `WLT-1752` | An unclear answer names no account | — |
| A source known as closed is refused also while the core lists it as open and while a link of it exists | `ACC-012` over `ACC-013` | — |
| A linked bank account has the right `owner`, also for a holder | The list of the core names no kind of holding | The connector gives the kind |
| A relation that ended is kept for good; a link of a closed source is not made again | A late or repeated event must not bring a right back | — |
| A status event carries its time, an older one changes nothing, and the last status of every source is kept, linked or not: a new link takes it | Events can come twice, out of order and before the link | — |
| A page mark holds the last change number that the first page saw: an entry that was pending then keeps its place among the pending ones on later pages, shown with its present state | No entry is repeated or left out because it completed between two pages | — |
| Search results are ordered by the time the entry was made | It never changes, so pages neither repeat nor lose an entry | — |
| Older history not fetched within `account.olderWait` stays waiting (`WLT-1759`) and is asked for again; the run of the job must have at least that time | The document names no failed state | Add one |
| An answer of a source with an item that the index refuses moves no completeness time and makes no older period ready | What was left out must not count as complete | — |
| A new link knows nothing until the first list builds its index from the sources | Items from before the link would be missing while the answer claims to be complete | — |
| History taken over has its own references and publishes no `account.entryAdded` | Old history must not hide a live entry or be told as a new payment | — |
| One account is read from its source each time; only the list uses `account.balanceCache` | Holds are not stored | Store holds |
| The time of the list is that of the oldest amount in a total | A total must not look newer than its parts (`ACC-003`) | — |
| Staff get no nickname, note or payee name, and no list or search over a person | No operation names the customer for a list; own words are for the customer | Change the requests of `List` and `Search` |
| A receipt is made only where amount and currency of the movement are those of the own entry | Another module is not believed over the history | — |
| Documents of a removed link are kept and still verify, but are not listed | A right that ended must not give access | — |
| Verification is limited for each network address, as the edge hashes it, over the last 60 s and not for each minute of the clock; a refused check does not count. All callers without an address share one count | `W-0027` no. 5; two bursts around a full minute would pass twice as many | — |
| Statements and letters stand in `accounts.paper`, whose states, sums and one fee the database guards; receipts stay in `accounts.document` | A receipt never changes, a paper has a life (§3.2) | — |
| The opening and closing balance come from the ledger or core, the entries from the index; one unit of difference ends the paper as `failed` at once | Two sources that do not know of one another (`ACC-051`) | — |
| Days of a statement are UTC days, as in the history; the statement of the present day reaches to the time of the request | The module has no time zone of the institution | Give it the zone |
| The port `Papers` turns a password into what a PDF needs to open with it; only that is stored, sealed. A repeat while the paper is made keeps the first password | A worker makes the file later, also after a restart (`ACC-052`) | — |
| A paid letter is `ready` only when `movement` has said that the fee is booked; one whose fee cannot be booked any more is `failed` | Nothing is given out unpaid or paid without being given out (`ACC-056`) | — |
| A fee that turns out to be reserved after its quote had ended is released | The quote is over and the letter cancelled | — |
| Older history on its way, a fee or staff that cannot be reached count as no failed attempt | Only making can fail three times (§3.2) | — |
| Monthly statements are PDFs in the first language of the institution, for accounts owned or held jointly, not for the month before the link | No language of a party is known here | Give the language |
| A statement above the most entries of the installation is `failed` and told to staff | One request must not use up the memory of a worker | Settings |
| Files are given out in parts of 48 KiB, each time only after the hash of the whole was compared | A field with base64 holds 65,536 characters | — |
| Amounts in a file with values are plain numbers; text that a table program reads as a formula has a quote in front | `ACC-053` | — |
| `account.Share` is for owners and joint holders of an active account; number and institution hold only letters and digits | A sign that divides the code must not come from a number (`ACC-060`) | — |
| The number of mini statements is counted for the person over all accounts and per UTC day; that only USSD offers the operation is the matter of the edge | The interface has no channel of its own | Refuse other channels here |
| `RequestStatement`, `PrepareDocument` and `PrepareTopUp` act outside the database before they write | No call to outside stands in an open transaction (`ARC-024`) | — |
