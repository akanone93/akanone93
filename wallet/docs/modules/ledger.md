# Ledger (`LED`)

The ledger is the record of money. It keeps accounts, balanced journals, holds and balances, proves every day that they agree, and makes any later change visible. It knows nothing about customers, products or rules: other modules tell it what to post, and it guarantees that the result is correct.

| | |
|---|---|
| Module | `ledger` · prefix `LED` · risk High |
| Depends on | `configuration` (chart of accounts, settings) |
| Used by | `wallets`, `movement`, `settlement`, `lending`, `savings`, `marketplace` (points), `operations`, `reporting` |
| Package and schema | `wallet/backend/modules/ledger`, schema `ledger` in `core` |
| Errors | `WLT-1000` to `WLT-1049` |

## 1. Scope

**In:** chart of accounts, accounts, journals, holds, balances, busy accounts, proof, seal, business days, day export.
**Out:** who owns an account (`wallets`), why money moves (`movement`), fees and limits (`pricing-limits`), comparison with outside systems (`settlement`).

## 2. Data

### 2.1 `account`

| Field | Type | Notes |
|---|---|---|
| `id` | `lac_` ID | |
| `code` | text | Account code from the chart (§15) |
| `class` | `asset`, `liability`, `equity`, `income`, `expense` | Copied from the chart when opened |
| `normal_side` | `debit`, `credit` | Side on which the balance is positive |
| `currency` | text | One currency for life |
| `owner_ref` | entity ID or empty | Opaque: a wallet, outlet, network or bank account. Never a name |
| `policy` | `no_overdraft`, `overdraft`, `unbounded` | `overdraft` has `overdraft_limit` |
| `busy` | boolean | Credits do not lock the balance (§5.4) |
| `status` | see §3.1 | |
| `opened_at`, `closed_at` | instants | |

### 2.2 `journal`

| Field | Type | Notes |
|---|---|---|
| `id` | `jnl_` ID | |
| `source_key` | text, unique | Movement, step and purpose. Prevents a second posting |
| `movement_id` | `mov_` ID | The movement that explains the journal |
| `rule` | text | Name and version of the posting rule used |
| `kind` | text | `transfer`, `fee`, `hold_capture`, `reversal`, `settlement`, `interest`, `adjustment`, `day_end`, … |
| `reverses` | `jnl_` ID or empty | Set on a reversal |
| `business_date` | date | The open day at the time of posting |
| `value_date` | date | Date from which the amount counts; equals the business date unless stated |
| `posted_at` | instant | From the database clock |
| `block_no` | integer or empty | Set by the seal |

### 2.3 `line`

| Field | Type | Notes |
|---|---|---|
| `journal_id`, `line_no` | | Key |
| `account_id` | `lac_` ID | |
| `side` | `debit`, `credit` | |
| `amount`, `currency` | whole minor units, code | Always above zero |
| `account_seq` | integer | Position within the account, from 1, without gaps |
| `balance_after` | whole minor units | Booked balance after this line, on the normal side. Empty for a busy account until the roll-up |

### 2.4 `hold`

| Field | Type | Notes |
|---|---|---|
| `id` | `hld_` ID | |
| `account_id`, `amount`, `currency` | | |
| `captured`, `released` | whole minor units | `captured + released ≤ amount` |
| `state` | see §3.2 | |
| `movement_id` | `mov_` ID | |
| `expires_at` | instant | |
| `ending` | `time`, `decision` | Whether the rest becomes free when the time passes. Movements use `decision` (`LED-037`) |

### 2.5 Other tables

| Table | Holds |
|---|---|
| `balance` | Per account: booked debit and credit totals, held total, last sequence, version |
| `day` | Per book and business date: state, totals per account code and currency, number of journals, proof result |
| `day_balance` | Closing balance per account and business date, for accounts that changed that day |
| `block` | Block number, first and last journal, root hash, previous hash, signature |
| `proof` | Time, kind, range, result, differences |

## 3. States

### 3.1 Account

```mermaid
stateDiagram-v2
  [*] --> open
  open --> debit_blocked
  open --> credit_blocked
  open --> blocked
  debit_blocked --> open
  credit_blocked --> open
  blocked --> open
  debit_blocked --> blocked
  credit_blocked --> blocked
  open --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| `open` | `debit_blocked` | Money may come in but not leave |
| `open` | `credit_blocked` | Money may leave but not come in |
| any | `blocked` | Neither; also set by a failed proof |
| blocked states | `open` | Lifted by the module that set the block, with a reason |
| `open` | `closed` | Balance zero, no active hold; final |

### 3.2 Hold

| From | To | When |
|---|---|---|
| — | `active` | Placed; available balance falls |
| `active` | `active` | Part captured or part released; the rest stays held |
| `active` | `captured` | The whole amount is captured, or the rest is released after a capture |
| `active` | `released` | Everything is released without a capture |
| `active` | `expired` | `expires_at` has passed |

`captured`, `released` and `expired` are final.

### 3.3 Business day

| From | To | When |
|---|---|---|
| — | `open` | The next day opens at the closing time of the institution |
| `open` | `closing` | A newer day is open; no new journal may use this day |
| `closing` | `closed` | Journals in progress have finished and the proof has succeeded; final |

## 4. Ideas behind the design

- **Booked** is the sum of the lines. **Held** is the sum of active holds. **Available** is booked minus held, plus the overdraft limit where there is one.
- The posting code and the proof are written separately, so that one fault cannot hide in both.
- The seal works after posting, in blocks, so that a chain over all journals does not slow down payments.

## 5. Requirements

### 5.1 Accounts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-001` | An account **MUST** have one currency, one account code and one normal side, none of which can change after opening. | U, I | High | WIP |
| `LED-002` | An account **MUST** be opened only with a code of the active chart of accounts. If the code is unknown, then the ledger **MUST** refuse with `WLT-1011`. | U | Medium | WIP |
| `LED-003` | When an account with the same owner reference, code and currency is opened again, the ledger **MUST** return the existing account. | I | Medium | WIP |
| `LED-004` | An account with the policy `no_overdraft` **MUST NOT** have an available balance below zero after any journal or hold; with `overdraft` it **MUST NOT** fall below the negative limit. | P, M, I | High | WIP |
| `LED-005` | The ledger **MUST** enforce the account status on every line and hold: a blocked side is refused with `WLT-1002`, a closed account with `WLT-1004`. | U, I | High | WIP |
| `LED-006` | An account **MUST** be closed only when its booked balance is zero and no hold is active; otherwise the answer is `WLT-1010`. | U, I | High | WIP |
| `LED-007` | The ledger **MUST NOT** store a name, phone number, identity number or free text in any table. Descriptions are codes. | S | High | WIP |

### 5.2 Posting

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-010` | In every journal the sum of debits **MUST** equal the sum of credits for each currency. Otherwise the ledger **MUST** refuse with `WLT-1000` and store nothing. | P, I | High | WIP |
| `LED-011` | A journal, its lines, the changed balances and the captured holds **MUST** be stored completely or not at all. | I, F | High | WIP |
| `LED-012` | A journal **MUST** have at least two lines, each with an amount above zero in the currency of its account, and at most `ledger.maxLines` lines. | U | Medium | WIP |
| `LED-013` | When a journal arrives with a `source_key` that exists, the ledger **MUST** return the stored journal if the content is equal, and refuse with `WLT-0007` if it differs. | P, I | High | WIP |
| `LED-014` | When several journals or holds use the same account at the same time, the result **MUST** be the same as if they had been handled one after another. | P, I, F | High | WIP |
| `LED-015` | Every line **MUST** carry the next `account_seq` of its account, without a gap or a repeat, and the balance after the line. | P, I | High | WIP |
| `LED-016` | The time of posting **MUST** come from the clock of the database, never from a caller. | U | Medium | WIP |
| `LED-017` | `business_date` **MUST** be the day that is open when the journal is stored. A journal for a day in `closing` or `closed` **MUST** be refused with `WLT-1008`. | I, F | High | WIP |
| `LED-018` | A caller **MAY** give a `value_date` within `ledger.valueDateWindow` before the business date and never after it. | U | Medium | WIP |
| `LED-019` | Only the package `ledger` **MUST** be able to insert journals and lines, and nobody **MUST** be able to update or delete them. The database rights **MUST** forbid it, and a trigger **MUST** refuse it as a second barrier. | S, I | High | WIP |
| `LED-020` | Every journal **MUST** name the movement and the posting rule with its version. | U | High | WIP |
| `LED-021` | A journal that exchanges currencies **MUST** balance in each currency on its own, through the exchange position accounts of both currencies. | P | High | WIP |
| `LED-022` | A reversal **MUST** be a new journal with the same accounts and amounts on the opposite sides and a link to the original. A journal **MUST** be reversed at most once; a second attempt is refused with `WLT-1009`. | U, I | High | WIP |
| `LED-023` | The ledger **MUST** offer to post several journals and hold changes in one transaction, all or none. | I, F | High | WIP |
| `LED-024` | If the available balance is too low, then the ledger **MUST** refuse with `WLT-1003`, name the account, and store nothing. | U, I | High | WIP |

### 5.3 Holds

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-030` | A hold **MUST** lower the available balance at once and leave the booked balance unchanged. | U, I | High | WIP |
| `LED-031` | A hold **MUST** allow several captures and releases as long as their sum does not exceed the amount; more is refused with `WLT-1007`. | P, M | High | WIP |
| `LED-032` | A capture **MUST** be stored in the same transaction as the journal that uses it. | I, F | High | WIP |
| `LED-033` | Every hold **MUST** have an expiry time. When it passes for a hold with the ending `time`, the rest **MUST** become available within 60 s, and `ledger.holdExpired` **MUST** be sent. | I, F | High | WIP |
| `LED-034` | If a capture and the expiry of a hold happen at the same time, then exactly one of them **MUST** succeed. | P, F | High | WIP |
| `LED-035` | A capture or release of a hold in a final state **MUST** be refused with `WLT-1006`, except a repeat with the same key, which returns the first result. | U, I | Medium | WIP |
| `LED-036` | The module that placed a hold **MUST** be able to extend it, with the ending `time` up to `ledger.holdMaxLifetime` from its creation. | U | Medium | WIP |
| `LED-037` | A hold with the ending `decision` **MUST NOT** end by time. When its expiry time passes, the amount **MUST** stay held, and `ledger.holdOverdue` **MUST** be sent once for each expiry time; only a capture or release ends it. | P, F | High | WIP |

### 5.4 Busy accounts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-040` | A credit to an account marked `busy` **MUST NOT** wait for other credits to the same account. | L, I | High | WIP |
| `LED-041` | Credits to a busy account **MUST** become available for debits within `ledger.rollupInterval`. Until then they count as booked and not as available. | I, F | High | WIP |
| `LED-042` | A debit of a busy account **MUST** follow `LED-004` with the rolled-up balance. | P, I | High | WIP |
| `LED-043` | Marking or unmarking an account as busy **MUST** be possible while it is used and **MUST NOT** change its balance. | I, F | Medium | WIP |

### 5.5 Reading

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-050` | A balance **MUST** be returned as booked, held, available, currency, last sequence and time of reading, all from one consistent state. | I | Medium | WIP |
| `LED-051` | The ledger **MUST** return the booked balance of any account at the end of any closed business day, and at any instant of the last 13 months. | I | Medium | WIP |
| `LED-052` | Lines **MUST** be listable by account, by movement, by code and by business date, newest or oldest first, in pages. | I | Low | WIP |

### 5.6 Proof

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-060` | The proof **MUST** check: every journal balances; all accounts together sum to zero per currency; every balance equals the sum of its lines; every held total equals its active holds; no sequence has a gap; no account breaks its policy; the seal is unbroken. | P, I | High | WIP |
| `LED-061` | The proof **MUST** be written independently of the posting code and use only read rights. | S, R | High | WIP |
| `LED-062` | A partial proof over new data **MUST** run every `ledger.proofInterval`, and a full proof **MUST** run as part of every day closing. Neither **MUST** raise posting latency above its target. | I, L | High | WIP |
| `LED-063` | If a proof finds a difference, then the ledger **MUST** block the accounts concerned, raise an alert of the highest level, keep the evidence, and change nothing else. Only a movement of the type `adjustment`, approved by two people, **MUST** be able to post to an account that a proof has blocked. | I, F | High | WIP |
| `LED-064` | `walletctl ledger prove` **MUST** run the full proof on any copy of the database, including a restored backup, and print a signed result. | I | Medium | SPEC |

### 5.7 Seal

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-070` | Every journal **MUST** be part of exactly one block within 10 s of posting. A block holds a hash over the complete content of its journals and lines and the hash of the block before it. | I, F | High | WIP |
| `LED-071` | Each block **MUST** be signed with the chain key of the ledger, held in the key service ([security](../security.md) §3.2, K-30). | S | High | WIP |
| `LED-072` | Every minute the ledger **MUST** hand the hash of its last block to the watch as a root statement ([proofs](../contracts/proofs.md) §12), so that it is kept in the archive and signed by a second place. | I, S | High | WIP |
| `LED-073` | A verification **MUST** find any changed, removed, added or reordered journal and name the first block concerned. | P, S | High | WIP |
| `LED-074` | If the key service or the watch is unavailable, then posting **MUST** continue, sealing and roots **MUST** catch up afterwards without a gap, and an alert **MUST** be raised after 15 min. | F | Medium | WIP |

### 5.8 Business day

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-080` | Exactly one business day **MUST** be open per institution at any time. | M, I | High | WIP |
| `LED-081` | At `ledger.dayClosingTime` the ledger **MUST** open the next day first and then close the old one, without refusing or delaying a posting. | F, L | High | WIP |
| `LED-082` | A day **MUST** become `closed` only after the full proof has succeeded. If it fails, then the day stays in `closing` and an alert is raised; the next day continues normally. | I, F | High | WIP |
| `LED-083` | Closing **MUST** store the closing balance of every account that changed, the totals per account code and currency, and the number of journals. | I | High | WIP |
| `LED-084` | A closed day **MUST NOT** change. A correction **MUST** be posted on the open day with the earlier value date. | S, I | High | WIP |
| `LED-085` | After closing, the ledger **MUST** produce the day export: totals per account code, currency and side, with a control sum, for the general ledger of the bank. Producing it again **MUST** give the identical file. | U, I | High | WIP |
| `LED-086` | Days without a business day in the calendar **MUST** still be closed, so that every calendar day has a proof. | U | Medium | WIP |
| `LED-087` | Closing a day with 10 million journals on RI-1 **MUST** take at most 15 min. | L | Medium | SPEC |

### 5.9 Keeping

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-090` | Journals, lines, day balances and blocks **MUST** be kept for `ledger.retention` and **MUST NOT** be removed before. | I, S | High | WIP |
| `LED-091` | Moving an old month to cheaper storage **MUST** keep it readable by the operations of §6 and covered by the proof. | I | Medium | WIP |

## 6. Operations

Internal interface of the package. Nothing here is reachable from outside; `operations` and `reporting` offer the reading parts to staff.

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `ledger.OpenAccount`, `SetAccountStatus`, `CloseAccount` | `system` | Life cycle of an account | `none` |
| `ledger.Post` | `system` | One journal, with optional captures of holds | `none` |
| `ledger.PostAll` | `system` | Several journals and hold changes in one transaction | `none` |
| `ledger.PlaceHold`, `CaptureHold`, `ReleaseHold`, `ExtendHold` | `system` | Reserve and use funds | `none` |
| `ledger.GetBalance`, `GetBalances`, `GetBalanceAt` | `system`, `staff` | Balances of up to 100 accounts, now or at the end of an earlier business day | `none`, `permission` |
| `ledger.ListAccounts` | `system`, `staff` | Accounts by code, class, owner, currency and state | `none`, `permission` |
| `ledger.ListLines`, `GetJournal` | `system`, `staff` | Entries | `permission` |
| `ledger.RunProof`, `GetProof` | `system`, `staff` | Proof on demand and its results | `permission` |
| `ledger.GetDay`, `ListDays`, `ExportDay` | `system`, `staff` | Business days | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `ledger.journalPosted` | A journal is stored | Journal ID, movement ID, kind, accounts with side and amount |
| `ledger.holdExpired` | A hold with the ending `time` reached its expiry | Hold ID, movement ID, amount released |
| `ledger.holdOverdue` | A hold with the ending `decision` passed its expiry time and still holds | Hold ID, movement ID, amount held, expiry time |
| `ledger.accountStatusChanged` | A status changed | Account ID, old and new status, reason code |
| `ledger.dayOpened`, `ledger.dayClosed` | A business day changed state | Business date, totals |
| `ledger.proofSucceeded`, `ledger.proofFailed` | A proof finished | Kind, range, number of differences |
| `ledger.blockSealed` | A block was signed | Block number, last journal, hash |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1000` | `JOURNAL_UNBALANCED` | Debits and credits differ | — (fault, alerted) |
| `WLT-1001` | `ACCOUNT_NOT_FOUND` | No such ledger account | — (fault) |
| `WLT-1002` | `ACCOUNT_BLOCKED` | The side is blocked | This account cannot be used at the moment. Contact the bank |
| `WLT-1003` | `INSUFFICIENT_FUNDS` | Available balance too low | Not enough money, with the available amount and a way to add money |
| `WLT-1004` | `ACCOUNT_CLOSED` | The account is closed | This account is closed |
| `WLT-1005` | `CURRENCY_MISMATCH` | Line currency differs from the account | — (fault) |
| `WLT-1006` | `HOLD_NOT_ACTIVE` | The hold is captured, released or expired | — |
| `WLT-1007` | `HOLD_EXCEEDED` | Capture above the rest of the hold | — |
| `WLT-1008` | `DAY_CLOSED` | Journal for a day that is no longer open | — |
| `WLT-1009` | `ALREADY_REVERSED` | Second reversal of a journal | — (staff) |
| `WLT-1010` | `ACCOUNT_NOT_EMPTY` | Closing with a balance or a hold | Move the remaining money first |
| `WLT-1011` | `UNKNOWN_ACCOUNT_CODE` | Code not in the chart | — (configuration) |
| `WLT-1012` | `TOO_MANY_LINES` | Journal above the maximum | — |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `ledger.maxLines` | 100 | 10–1,000 | Installation | Live |
| `ledger.proofInterval` | 5 min | 1–60 min | Installation | Live |
| `ledger.rollupInterval` | 1 s | 200 ms–10 s | Installation | Live |
| `ledger.holdMaxLifetime` | 30 d | 1 h–90 d | Institution | Four-eyes |
| `ledger.dayClosingTime` | 00:00 | any time | Institution | Dated |
| `ledger.valueDateWindow` | 30 d | 0–400 d | Institution | Four-eyes |
| `ledger.retention` | 10 y | country minimum – 30 y | Country, Institution | Four-eyes |
| `ledger.chart` | §15 | codes may be added, never removed once used | Institution | Dated |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.ledger.view` | Read accounts, journals, lines and days | `ledger.ListAccounts`, `GetBalance`, `GetBalances`, `GetBalanceAt`, `ListLines`, `GetJournal`, `ListDays`, `GetDay` |
| `wallet.ledger.prove` | Start a proof and read results | `ledger.RunProof`, `GetProof` |
| `wallet.ledger.export` | Produce and download day exports | `ledger.ExportDay` |

There is no permission to post. A person changes money only through an `adjustment` movement ([operations](operations.md)).

## 11. App pages

None. Customers see balances and history through `accounts`.

## 12. Portal pages

Ledger explorer, journal view, day closing and proof pages: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `LED-004/a` | A wallet account with ETB 100.00 available | 50 transfers of ETB 3.00 arrive at the same moment on 3 replicas | Exactly 33 succeed, 17 are refused with `WLT-1003`, and ETB 1.00 remains |
| `LED-010/a` | A journal with debits of 100 and credits of 99 | It is posted | `WLT-1000`; no line, balance or event exists |
| `LED-010/b` | A journal with 100 ETB debit and 100 NGN credit | It is posted | `WLT-1000`, because neither currency balances |
| `LED-011/a` | A journal with five lines | The process is killed after the third insert | After restart no part of the journal exists; the repeat with the same key succeeds once |
| `LED-013/a` | A journal was posted and its answer was lost | The caller posts it again with the same key | The same journal ID is returned and the balances are unchanged |
| `LED-017/a` | The day changes while 1,000 postings per second arrive | The new day opens | Every journal carries one of the two dates, none is refused, and both days prove correctly |
| `LED-022/a` | A fee journal of three lines | It is reversed twice | The first call posts the mirrored lines; the second is refused with `WLT-1009` |
| `LED-031/a` | A hold of 100 with 60 captured | A capture of 50 arrives | `WLT-1007`; 40 stays held |
| `LED-037/a` | A hold of 100 with the ending `decision`, expiry 12:00 | 12:05 comes, then a capture of 100 | 100 stays held, one `ledger.holdOverdue`; the capture succeeds |
| `LED-034/a` | A hold that expires at 12:00:00.000 | A capture arrives at 12:00:00.000 | Either the capture succeeds and nothing is released, or the hold expires and the capture is refused; never both |
| `LED-040/a` | A merchant account marked busy | 500 credits per second arrive for 10 min | p99 posting stays within 25 ms and the final balance equals the sum of the credits |
| `LED-063/a` | A balance row changed by hand in a test copy | The partial proof runs | The difference is named with account and amount, the account is blocked, and an alert is raised |
| `LED-073/a` | A sealed ledger copy in which one amount and the matching balance were changed | The verification runs | It names the block of the changed journal |
| `LED-081/a` | 10 million journals in the day | The closing time is reached | The next day accepts postings in the same second; the old day is `closed` within 15 min |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| `ledger.GetProof` with the number 0 answers the newest proof that has a result | The wall and the page of the days show the latest proof, and no other operation names its number | Give `ledger.GetDay` the number of its proof |
| The program writes the events of the ledger and the wallets into the outbox of their schema with no subscriber; a proof is the subject `proof:<number>`, a block `block:<number>` | No register names a subscriber of them | Add the subscriber to the declaration |
| The sub-account of a tax is the account code `2500.<name>`, with the class, side and policy of `2500` and no owner | An owner is an ID and never a name; one account per tax (§ chart) | Give taxes IDs |
| The ledger uses PostgreSQL and lives in the same database as the movements | A movement and its journal become final in one transaction, without a protocol between two stores | [ADR W-0004](../adr/w-0004-ledger-on-postgresql.md) |
| The seal is made in blocks after posting | A chain over single journals would force all postings into one line | Settings of block size do not exist on purpose; change by decision record |
| The business day changes at midnight unless configured otherwise | Payments run at all hours; most reports use calendar days | `ledger.dayClosingTime` |
| Income and expenses of the institution are recorded here in summary accounts | The bank's general ledger stays the official book and receives the day export | — |
| A hold placed through the interface has the ending `decision` | The interface names no ending, and money must not become free unasked (`LED-037`) | Add the ending to `LedgerHoldPlacement` |
| Through the interface, a line that waits for the roll-up has `account_seq` 0 and no `balance_after` | Positions start at 1, so 0 cannot be taken for one | Make the field optional |
| The ledger keeps the first answer of every key of a caller and an operation, and carries out changes for modules only | A repeat must not have a second effect | Change the migration of requests |
| Opening returns the account of the same owner, code and currency that is not closed; a closed one is never returned and a new one is opened (`LED-003`) | A closed account takes nothing, so an owner would never get another | Change `account_once` of the accounts migration |
| The rule of a journal is written `<type>:<version>`, the version a whole number from 1; any other form is refused (`LED-020`) | A code allows no `@` | Change the check of the journal and of the posting function |
| A journal of the kind `adjustment` needs a cause of the class `staff`, which is two signatures of staff, on every account (`LED-063`) | An adjustment moves money without a customer | Change the posting function |
| The digest of a journal covers its row and its lines, with the positions that the roll-up gave; a block is sealed only after that (`LED-070`) | The content of a line of a busy account includes its position | Change `journal_text` and the version in the digest |
| A broken seal blocks every account with a line in the wrong block, or in a journal outside the seal (`LED-063`) | The block does not tell which of its journals was changed | Keep a digest for each journal |
| `RunProof` only starts a proof; a job of the ledger gives it its result, so the checks run in transactions that only read (`LED-061`) | A full proof does not fit into the time of a call | — |
| A full proof checks everything, whatever days it names; its days say which closing it belongs to (`LED-062`) | "Everything" is the meaning of full | — |
| A partial proof compares every balance with the last closing balance and the lines after it, and verifies the seal from the first block with a journal of its days | New data only, but a balance changed by hand is found (`LED-063/a`) | — |
| The day whose proof failed is proven again after `ledger.proofInterval`; a proof that still waits is taken up again | Repeated full proofs every few seconds would not help and would raise the load | Change the job of closing |
| Before a day is settled, `GetDay` and `ListDays` answer with the totals and number of the moment; `ExportDay` answers only for a closed day, else `InvalidRequest` | Zero would claim what is not known | — |
| The control sum of the export is SHA-256 over the day and the lines `code, currency, debit, credit` in their order, each behind its length | The same day always gives the same sum | Change the version in the first line |
| A difference of the seal names its block in the check as `seal_block:<number>` | The interface has no field for a block (`LED-073`) | Add the field to `LedgerDifference` |
| An old month moves to a cheaper tablespace of the same database, with its indexes and guards, by the owner of the tables and only when every day up to its end is closed (`LED-091`) | Reads, keys and proof stay as they are; no second path of reading can differ from the first | An archive outside of the database, with its own proof |
| `LED-090`: the database removes no journal, line, day balance or block, of any age, also not for the owner of the tables; nothing purges after `ledger.retention` | Stricter; the owner can still drop or alter, which the proof and the watch must show | A purge with its own decision |

## 15. Default chart of accounts

An institution may add codes and rename texts. Codes in this table are used by the movement definitions.

| Code | Name | Class | Normal side | Policy |
|---|---|---|---|---|
| `1000` | Safeguarded money at banks, one account per bank account | asset | debit | `unbounded` |
| `1100` | Owed by payment networks, one per network | asset | debit | `unbounded` |
| `1110` | Settlement with the card processor | asset | debit | `unbounded` |
| `1120` | Owed by billers and suppliers | asset | debit | `unbounded` |
| `1200` | Money in transit between bank accounts and wallets | asset | debit | `unbounded` |
| `1300` | Loan principal | asset | debit | `no_overdraft` |
| `1310` | Loan interest and charges due | asset | debit | `no_overdraft` |
| `1320` | Owed by customers, agents and merchants: forced card postings, negative settlement | asset | debit | `unbounded` |
| `1330` | Provisional credits given to customers during a dispute | asset | debit | `unbounded` |
| `1390` | Allowance for loan losses | asset | credit | `unbounded` |
| `1400` | Exchange position, one per currency | asset | debit | `unbounded` |
| `1900` | Differences under investigation, debit | asset | debit | `unbounded` |
| `2000` | Customer wallets | liability | credit | `no_overdraft` |
| `2010` | Customer savings pots and goals | liability | credit | `no_overdraft` |
| `2020` | Savings groups | liability | credit | `no_overdraft` |
| `2030` | Term deposits held on the ledger | liability | credit | `no_overdraft` |
| `2050` | Transfers waiting for a receiver | liability | credit | `no_overdraft` |
| `2100` | Agent float | liability | credit | `no_overdraft` |
| `2110` | Agent commission earned, not paid out | liability | credit | `no_overdraft` |
| `2200` | Merchant wallets | liability | credit | `no_overdraft` |
| `2210` | Merchant money not yet settled | liability | credit | `no_overdraft` |
| `2220` | Merchant reserve | liability | credit | `no_overdraft` |
| `2300` | Company wallets | liability | credit | `no_overdraft` |
| `2400` | Owed to payment networks, one per network | liability | credit | `unbounded` |
| `2410` | Owed to billers, one per biller | liability | credit | `unbounded` |
| `2420` | Owed to partners | liability | credit | `unbounded` |
| `2500` | Taxes and duties to pay, one per tax | liability | credit | `unbounded` |
| `2510` | Late-payment amounts of Islamic products, to be given to charity | liability | credit | `unbounded` |
| `2600` | Unclaimed money of closed or dormant wallets | liability | credit | `no_overdraft` |
| `2700` | Loyalty points issued | liability | credit | `no_overdraft` |
| `2710` | Points budget of the institution | liability | debit | `unbounded` |
| `2900` | Differences under investigation, credit | liability | credit | `unbounded` |
| `3000` | Money of the institution in the wallet system | equity | credit | `unbounded` |
| `4000` | Fees, one per movement type | income | credit | `unbounded` |
| `4100` | Exchange margin | income | credit | `unbounded` |
| `4200` | Loan interest and charges | income | credit | `unbounded` |
| `5000` | Commission paid to agents and partners | expense | debit | `unbounded` |
| `5100` | Costs of networks and suppliers | expense | debit | `unbounded` |
| `5200` | Loan losses | expense | debit | `unbounded` |
| `5300` | Promotions, cashback and points | expense | debit | `unbounded` |
| `5400` | Compensation and losses | expense | debit | `unbounded` |
| `5500` | Interest and profit share paid to savers | expense | debit | `unbounded` |
