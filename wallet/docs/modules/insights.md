# Financial Insights (`INS`)

A customer who agrees sees where the money goes, sets budgets, sees what is coming and receives a warning before the balance runs short, and may see the own credit score. The module sorts account history into categories and calculates views on the server. It moves no money and takes no decision about the customer.

| | |
|---|---|
| Module | `insights` · prefix `INS` · risk Medium |
| Depends on | `accounts`, `connectors`, `consent`, `parties`, `messages`; `transfers`, `payments`, `cards`, `lending`, `savings` (upcoming items); `configuration` |
| Used by | `accounts` (categories of entries, through events), `trust`, `operations` |
| Package and schema | `wallet/backend/modules/insights`, package `insight`, schema `insight` in `core` |
| Errors | `WLT-2350` to `WLT-2399` |

## 1. Scope

**In:** categories and corrections, spending and income views, export, budgets, recurring payments, balance forecast and warnings, credit score view, yearly summary, saved months, simple tips.
**Out:** account history (`accounts`), consent records (`consent`), lending decisions (`lending`), savings goals (`savings`), offers and marketing (`marketplace`), delivery of messages (`messages`), advice on investments.

## 2. Data

No field is personal data: names of receivers stay in the vault, and this module keeps only references and keyed hashes. All amounts are kept per currency.

### 2.1 `classification`

| Field | Type | Notes |
|---|---|---|
| `entry_id`, `party_id` | | One per entry |
| `category` | code of §15 | |
| `source` | `type`, `merchant_category`, `biller_kind`, `payee`, `words`, `customer`, `default` | |
| `receiver_key` | keyed hash or party ID | Groups entries of one receiver |
| `amount`, `direction`, `booked_on` | `Money`, `in`/`out`, date | Copy for sums |
| `excluded` | boolean | Own transfer, refund, reversal |
| `parts` | list of category and amount | Only for a divided cash withdrawal |
| `rule_version` | integer | |

### 2.2 `receiver_rule`, `budget`, `recurring`

| Field | Type | Notes |
|---|---|---|
| `receiver_rule`: `party_id`, `receiver_key`, `category`, `set_at` | | The customer's own choice |
| `budget`: `id`, `party_id`, `category` or `total`, `currency`, `amount` | | |
| `budget`: `period`, `start_day`, `from`, `to`, `carry_over`, `state` | `month` or `custom` | |
| `budget_period`: `budget_id`, `start`, `end`, `limit`, `carried`, `spent`, `alerted_80`, `alerted_100` | | |
| `recurring`: `party_id`, `receiver_key`, `interval`, `usual_amount`, `last_date`, `next_date`, `state` | | |

### 2.3 `forecast`, `score_view`, `status`

| Field | Type | Notes |
|---|---|---|
| `forecast`: `party_id`, `link_id`, `made_at`, `days` | list of date, expected, low, high | |
| `forecast`: `actual_error` | `Money` | Filled when the dates have passed |
| `warning`: `party_id`, `link_id`, `for_date`, `sent_at` | | |
| `score_view`: `party_id`, `score`, `scale`, `as_of`, `factor_codes`, `requested_at` | | From the bureau |
| `status`: `party_id`, `state`, `consent_record_id`, `synced_to`, `cursor`, `erase_due_at` | | §3 |

## 3. States

### 3.1 Analysis of a party

```mermaid
stateDiagram-v2
  [*] --> off
  off --> building
  building --> ready
  ready --> building
  building --> erasing
  ready --> erasing
  erasing --> off
```

| From | To | When |
|---|---|---|
| — | `off` | No consent |
| `off` | `building` | `consent.given` for `insights` |
| `building` | `ready` | The history is processed |
| `ready` | `building` | Complete recalculation |
| `building`, `ready` | `erasing` | `consent.withdrawn`, expiry, or party closed or erased |
| `erasing` | `off` | All results are deleted |

No state is final: consent may be given again.

### 3.2 Budget and recurring payment

| Entity | From | To | When |
|---|---|---|---|
| Budget | — | `active` | Created |
| Budget | `active` | `paused` | By the customer |
| Budget | `paused` | `active` | By the customer |
| Budget | `active`, `paused` | `ended` | Deleted or end of a custom period; final |
| Recurring | — | `detected` | `INS-040` |
| Recurring | `detected` | `confirmed`, `dismissed` | By the customer |
| Recurring | `detected`, `confirmed` | `stopped` | No entry for two intervals |
| Recurring | `stopped` | `detected` | A new matching entry |

`dismissed` is final for that receiver and interval.

## 4. How it works

The module reads entries with `account.ListEntries` from its cursor, classifies each, updates sums and then forecasts. Upcoming items come from the interface `UpcomingSource` `{ListUpcoming(party, until)}`, declared here and implemented by the modules that hold schedules, bills and instalments. The forecast for day `t` is `B_t = B_0 + known income − known payments − t × d`, where `d` is the mean daily spending of the last 90 days without recurring payments. The band is `B_t ∓ 1.28 × s × √t`, where `s` is the standard deviation of daily spending; the factor gives an 80% band.

Example: balance 3,000.00, `d` = 100.00, `s` = 40.00, rent of 2,500.00 due in 5 days. Day 4: 2,600.00. Day 5: 0.00, band −114.49 to 114.49.

## 5. Requirements

### 5.1 Consent and privacy

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-001` | While `consent.Check` for `insights` does not answer yes, the module **MUST NOT** read history, calculate or store a result, and every operation except the explanation **MUST** answer `WLT-2350`. | S, I | High | WIP |
| `INS-002` | Without consent, the page **MUST** show what would be calculated, from which data and how to give consent, using example figures marked as examples. | E | Medium | WIP |
| `INS-003` | When consent is withdrawn or expires, the module **MUST** delete every classification, rule, budget, forecast, warning, score view and summary within `insight.eraseWithin` and publish `insight.resultsDeleted`. | I, F | High | WIP |
| `INS-004` | If deletion fails or the process stops, then the module **MUST** resume it, refuse all reading with `WLT-2350` meanwhile and alert staff when the time of `INS-003` is near. | F | High | WIP |
| `INS-005` | The module **MUST NOT** give results to lending, marketing or a partner unless the customer has given the separate consent that the use needs. | S | High | WIP |
| `INS-006` | For a party below `party.majorityAge`, the module **MUST** work only while the consent given by a guardian holds, and **MUST NOT** show a credit score. | S | High | WIP |
| `INS-007` | A principal **MUST** see only the own results; a request for another party's result **MUST** answer `WLT-0004`. | S | High | WIP |

### 5.2 Categories

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-010` | The module **MUST** give each entry one category of §15, chosen in the order: customer's rule for the receiver, movement type, merchant category, biller kind, payee, words of the label, else `other.uncategorised`. | U, P | Medium | WIP |
| `INS-011` | Own transfers, refunds, returns and reversals **MUST NOT** count as spending or income; a refund or reversal **MUST** reduce the category of the original in the period of the original. | U, P | Medium | WIP |
| `INS-012` | A cash withdrawal **MUST** have the category `cash.withdrawal`; the customer **MUST** be able to divide it by hand into parts whose sum is its amount, else `WLT-2353`. | U, P | Medium | WIP |
| `INS-013` | A correction **MUST** apply to the one entry or to all entries of the same receiver, past and future, as the customer chooses; a later automatic rule **MUST NOT** change a customer's choice. | U, I | Medium | WIP |
| `INS-014` | If two corrections of one entry arrive together, then the later-stored one with a current `etag` **MUST** win and the other **MUST** receive `WLT-0006`. | I | Low | WIP |
| `INS-015` | On a delivered test set, at least 90% of value **MUST** be assigned to the correct category; a new version of `insight.categoryRules` below that **MUST** be refused with `WLT-2356`. | U, I | Medium | WIP |
| `INS-016` | When a category is set or changes, the module **MUST** publish `insight.categoryAssigned` so that history shows the same category. | I | Low | WIP |
| `INS-017` | If an entry is delivered twice, out of order or in a new state, then the module **MUST** keep one classification and count it once; a `failed` entry **MUST** count as nothing. | P, F | Medium | WIP |

### 5.3 Views

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-020` | The module **MUST** show spending by month, category, sub-category and receiver, with the difference from the average of the three full months before. | U, E | Medium | WIP |
| `INS-021` | Where fewer than three full months exist, the module **MUST** show no average and say from which date a comparison is possible. | U | Low | WIP |
| `INS-022` | The module **MUST** show income and spending side by side, one set per currency, and **MUST NOT** convert or add currencies. | U, P | Medium | WIP |
| `INS-023` | The customer **MUST** be able to export the classified entries of up to 24 months as CSV; a text that starts like a spreadsheet formula **MUST** be written as text. | S, E | Medium | WIP |

### 5.4 Budgets

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-030` | A customer **MUST** be able to set budgets per category or total, per calendar month from a chosen day or per own period, at most `insight.maxBudgets`; a second active budget for the same category, currency and overlapping period **MUST** be refused with `WLT-2352`. | U, I | Medium | WIP |
| `INS-031` | When spending in a period first reaches 80% and first reaches 100% of the limit, the module **MUST** publish `insight.budgetReached` once per threshold, also when several entries arrive together. | P, I | Medium | WIP |
| `INS-032` | Where carry-over is chosen, the unused amount **MUST** be added to the next period, at most one period's amount; overspending **MUST NOT** be carried. | U, P | Low | WIP |
| `INS-033` | If a late correction moves spending after a threshold was announced, then the figures **MUST** change, and no second alert for that threshold and period **MUST** be sent. | U | Low | WIP |

### 5.5 Recurring payments and forecast

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-040` | When at least three payments to one receiver have similar intervals (weekly, monthly, yearly within `insight.intervalTolerance`) and amounts within `insight.amountTolerance`, the module **MUST** list them as recurring with the next expected date. | U, P | Medium | WIP |
| `INS-041` | When a recurring payment rises above the usual amount by more than `insight.priceRise`, the module **MUST** send one message with old and new amount. | U | Low | WIP |
| `INS-042` | The module **MUST** make for each account with owner right a forecast of 30 days as in §4, renewed at least daily and after a new entry. | U, I | Medium | WIP |
| `INS-043` | If a source of upcoming items or the balance does not answer, then the forecast **MUST** be marked as incomplete or old, name what is missing and send no warning. | F | Medium | WIP |
| `INS-044` | Where fewer than 30 days of history exist, the module **MUST NOT** forecast and **MUST** say when it will. | U | Low | WIP |
| `INS-045` | When the expected balance falls below `insight.lowBalance` on a day at least 2 days ahead, the module **MUST** publish `insight.balanceWarning` and send a message, at most one per account in 7 days. | U, P, E | Medium | WIP |
| `INS-046` | The module **MUST** compare each forecast with the real balance on days 7 and 30, keep the error and alert staff when the median error of a week exceeds `insight.forecastAlert`. | I | Low | WIP |

### 5.6 Score, summary and tips

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-050` | The module **MUST** ask `credit_bureau` `RequestReport` for a score only after `consent.Check` answers yes for `bureau_request`, else `WLT-2354`, and only as the customer's own view, which does not lower the score. | S, C | High | WIP |
| `INS-051` | A score **MUST** be shown with its scale, date, main factors in plain words, what helps, and the way to correct wrong data. | E | Medium | WIP |
| `INS-052` | The customer **MUST** be able to request `insight.scorePerMonth` free views per calendar month; more **MUST** be refused with `WLT-2355` and the last view shown. | U, I | Medium | WIP |
| `INS-053` | If the bureau does not answer in time, then the module **MUST** answer `WLT-2357`, keep the month's view unused and ask no second time for the same request. | F | Medium | WIP |
| `INS-060` | At the start of each year the module **MUST** offer a summary of the year by category and month, and **MUST** show months of expenses saved as savings and wallet balances divided by the average monthly spending of six months, with one decimal. | U | Low | WIP |
| `INS-061` | Tips **MUST** come from the rules of `insight.tipRules`, at most one new per week, dismissible, and **MUST NOT** advise on investments or products of others. | U, R | Low | WIP |
| `INS-062` | Texts of views, alerts and tips **MUST** state facts and **MUST NOT** judge the customer or the way money is spent. | R | Medium | WIP |

### 5.7 Operation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `INS-070` | The module **MUST** update results from new entries within `insight.syncInterval` and when a page is opened with older data, and **MUST** allow a complete recalculation that keeps customer corrections and budgets. | I, P | Medium | WIP |
| `INS-071` | Pages **MUST** answer within 300 ms at the 95th percentile on the reference installation. | L | Medium | SPEC |
| `INS-072` | If history cannot be read, then the module **MUST** show the last results with their time and retry. | F | Low | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `insight.GetOverview` | `customer` | State, explanation or summary | `session` |
| `insight.GetSpending` | `customer` | Views by month, category, receiver | `session` |
| `insight.SetCategory` | `customer` | Correct or divide | `session` |
| `insight.Export` | `customer` | CSV file | `session` |
| `insight.SetBudget`, `DeleteBudget`, `ListBudgets` | `customer` | Budgets | `session` |
| `insight.ListRecurring`, `SetRecurring` | `customer` | Confirm or dismiss | `session` |
| `insight.GetForecast` | `customer` | 30 days per account | `session` |
| `insight.GetCreditScore` | `customer` | Score view | `session` |
| `insight.GetYearSummary` | `customer` | Year, saved months, tips | `session` |
| `insight.DismissTip` | `customer` | Hide one own tip | `session` |
| `insight.Recalculate` | `system`, `staff` | Rebuild results of a party | `permission` |
| `insight.GetQuality` | `staff` | Share of corrected categories, result of the test set, forecast errors; nothing about a person | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `insight.categoryAssigned` | Category set or changed | Party ID, entry ID, category code |
| `insight.budgetReached` | 80% or 100% | Party ID, budget ID, threshold, amounts |
| `insight.balanceWarning` | Low balance expected | Party ID, account ID, date, expected amount |
| `insight.priceIncreased` | A recurring amount rose | Party ID, recurring ID, old and new amount |
| `insight.resultsDeleted` | Deletion finished | Party ID |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2350` | `CONSENT_REQUIRED` | No consent, or deletion running | What the service does, with the consent choice |
| `WLT-2351` | `NOT_READY` | Still building, or too little history | From when results are shown |
| `WLT-2352` | `BUDGET_CONFLICT` | Duplicate or too many budgets | The existing budget, or the largest number |
| `WLT-2353` | `SPLIT_INVALID` | Parts do not add up, or not a cash withdrawal | The amount that the parts must give |
| `WLT-2354` | `BUREAU_CONSENT_REQUIRED` | No consent for the bureau | The consent is needed to show the score |
| `WLT-2355` | `SCORE_LIMIT` | Views of the month used | The date of the next free view |
| `WLT-2356` | `RULES_BELOW_QUALITY` | Test set below 90% | — (configuration) |
| `WLT-2357` | `SCORE_UNAVAILABLE` | Bureau down or slow | The score is not available at the moment |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `insight.categoryRules`, `insight.tipRules` | delivered per country | within §15 | Country, Institution | Dated |
| `insight.eraseWithin` | 24 h | 1–24 h | Country, Institution | Four-eyes |
| `insight.syncInterval` | 15 min | 1 min–24 h | Institution | Live |
| `insight.maxBudgets` | 20 | 1–50 | Institution | Live |
| `insight.intervalTolerance` | 3 d | 1–7 d | Institution | Four-eyes |
| `insight.amountTolerance` | 15% | 1–50% | Institution | Four-eyes |
| `insight.priceRise` | 2% | 0–20% | Institution, Customer | Live |
| `insight.lowBalance` | 0 | zero or more, per currency | Institution, Customer | Live |
| `insight.forecastAlert` | 20% of the balance | 5–100% | Institution | Live |
| `insight.scorePerMonth` | 1 | 0–12 | Country, Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.insight.view` | Read quality figures and forecast errors, without customer results | `insight.GetQuality` |
| `wallet.insight.recalculate` | Rebuild the results of a party | `insight.Recalculate` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `insights` / `home` | This month, budgets, next payments | signed in | No consent; building |
| `insights` / `spending` | Categories and receivers | signed in | Too little history |
| `insights` / `budgets` | Set and follow budgets | signed in | Limit reached |
| `insights` / `forecast` | 30 days and subscriptions | signed in | Incomplete; fewer than 30 days |
| `insights` / `score` | Credit score | signed in | No consent; view used; bureau down |
| `insights` / `year` | Yearly summary and tips | signed in | None |

**`home`.** Month total per currency with `MoneyText`, comparison, category chart, budget cards with progress, upcoming payments. Without consent: explanation cards and `ConsentCheckbox`.

**`spending`.** Tabs by month, category, receiver; `charts`; `TransactionListItem` rows; a bottom sheet to change the category with the choice "this entry" or "all of this receiver" and to divide cash; export button.

**`forecast`.** A line with a shaded band, the list of expected items, low-balance level, recurring payments with confirm and dismiss.

**USSD:** none.

## 12. Portal pages

Category and tip rules with test set result, forecast quality, recalculation: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `INS-001/a` | No consent | `insight.GetSpending` is called | `WLT-2350`; nothing is stored |
| `INS-003/a` | A party with 14 budgets and results | Consent is withdrawn at 10:00 | All are deleted by 10:00 the next day; history shows `other` |
| `INS-012/a` | A withdrawal of 500.00 | It is divided into 300.00 and 150.00 | `WLT-2353` |
| `INS-013/a` | Twelve payments to one shop as `shopping.general` | One is set to `food.groceries` for all | Twelve change; new ones follow |
| `INS-011/a` | A purchase of 200.00 in May, refunded in June | May and June are shown | May is 0.00 for it; June unchanged |
| `INS-031/a` | A budget of 1,000.00 with 750.00 spent | Two entries of 150.00 arrive together | One alert for 80% and one for 100% |
| `INS-032/a` | A budget of 1,000.00 with carry-over and 300.00 spent | The next month starts | The limit is 1,700.00 |
| `INS-040/a` | 99.00 to one receiver on 3 January, 4 February and 3 March | The third arrives | Monthly; next about 3 April |
| `INS-041/a` | Usual 99.00 | 120.00 is charged | One message with 99.00 and 120.00 |
| `INS-045/a` | The example of §4 with `lowBalance` 500.00 | The forecast runs | A warning for day 5; a second run that week sends none |
| `INS-043/a` | The lending source does not answer | The forecast is opened | Marked incomplete; no warning |
| `INS-052/a` | One view used on 2 May | A second is asked on 20 May | `WLT-2355` and the view of 2 May |
| `INS-053/a` | The bureau times out | The score is asked | `WLT-2357`; the month's view stays free |
| `INS-017/a` | An entry `pending`, then `failed` | Both are read | It counts as nothing |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Calculation on the server | Same result on every device and on weak phones | — |
| Withdrawal also deletes budgets and corrections | They reveal spending; a new consent starts clean | — |
| History is pulled by cursor; upcoming items come from an interface declared here | The module map gives no dependency on payment modules and `accounts` announces no new entries | Add an event to `accounts` |
| A second score view in a month is refused, not sold | The module takes no money | `insight.scorePerMonth` |
| The band is 80% from the spread of daily spending | Simple to explain and to measure | — |
| Refunds reduce the original period | The purchase did not happen | — |
| Every customer operation asks assurance level AL2 | The document names none; account history asks the same | Name a level in §6 |
| Only completed entries count in sums; a failed entry is final | A pending entry can still fail | — |
| A consent that is only barred (restriction, objection) refuses and keeps the results; withdrawn, expired or closed deletes; a silent answer refuses and deletes nothing | A restriction forbids use, deletion cannot be taken back | — |
| A consent record other than the one the analysis began with ends the analysis and deletes | An end that was not heard of must not leave old results | — |
| Staff is alerted when less than a quarter of `insight.eraseWithin` is left | "Near" has no number | — |
| `GetOverview` answers without consent; its amounts are marked as examples | It is the explanation of `INS-001` | — |
| The refusal of one budget too many names the largest number only, not the existing budget | A list shows the budgets | — |
| A budget counts from the period in which it was made; at most 24 past periods are computed again | Older figures are history of the account, not of the budget | — |
| A score factor is one of five codes (§16); a report with any other factor is not usable and the month's view stays free | `INS-062`: a closed list; the bureau is another part and names none | Add a code here, in `FACTOR_CODES` and in the database |
| `INS-062`: `modules/insights/tests/texts.rs` checks every text of the insights pages in every language against `modules/insights/judging.tsv`; a language without words fails | The requirement is about the texts | A review by a person who reads the language |
| Figures stand as lists, not as charts; export waits | The answer has no chart series and a file needs a function of the platform | Build the element from the platform's widget and test it on a device |


## 15. Category tree

| Main | Sub-categories |
|---|---|
| `income` | `salary`, `business`, `transfers_in`, `remittance`, `benefits`, `other_income` |
| `housing` | `rent`, `repairs`, `furnishings`, `household_goods` |
| `utilities` | `electricity`, `water`, `gas_fuel`, `internet`, `airtime_data` |
| `food` | `groceries`, `restaurants`, `takeaway`, `drinks` |
| `transport` | `public`, `taxi`, `fuel`, `vehicle`, `parking_tolls` |
| `shopping` | `clothing`, `electronics`, `personal_care`, `general` |
| `health` | `pharmacy`, `medical`, `insurance_health` |
| `education` | `school_fees`, `books`, `courses` |
| `family` | `childcare`, `support_sent`, `gifts`, `events` |
| `leisure` | `travel`, `entertainment`, `sport`, `subscriptions` |
| `giving` | `religious`, `charity`, `community_groups` |
| `finance` | `loan_repayment`, `savings`, `fees`, `taxes`, `insurance_other` |
| `cash` | `withdrawal` |
| `other` | `business_expense`, `government`, `transfers_out`, `uncategorised` |

A code is written as main and sub with a point, for example `food.groceries`. `income` sub-categories apply to incoming entries only.
| Each forecast figure is rounded to the nearest minor unit, half up; the spread is that of all days of the window, days without spending included | The document states no rounding; the example of §4 comes out to the cent | — |
| With less than 90 days of history the mean and spread are those of the days that exist | Days before the history are not days without spending | — |
| A payment is one of a recurring series when its amount is within `insight.amountTolerance`; only such payments are taken out of the daily spending | Other purchases at the same receiver stay spending | — |
| A recurring series begins with outgoing payments only; known income comes from the upcoming sources | §4 names payments | — |
| A forecast without all three sources (schedules, bills, lending) is incomplete, also where one is not joined | A source that is not there is not a source with nothing due | — |
| An item of another person, or of another currency than the account, marks its source as missing | Such a source is not believed | — |
| A price rise older than 35 days is stored as the usual amount without a message | History that is read late is not news | — |
| `insight.lowBalance` and `insight.priceRise` are the institution's only | No operation takes a customer's value | Add one to §6 |
| The error of a forecast is compared as a share of the real balance on that day | `insight.forecastAlert` is a percentage of the balance | — |
| A minor gets `WLT-0005` for a score, and no answer about the age refuses | §8 names no code; `INS-006` | Name a code in §8 |
| Showing the last view asks the same two consents as a new one | `WLT-2354` says the consent is needed to show the score | — |
| A view is reserved before the bureau is asked and counts while asked (two minutes) and once shown; an attempt without a usable answer counts for nothing, and its key is never asked again | `INS-052`, `INS-053` | — |
| Only the latest view keeps its figures | No more is needed to show the last view | — |
| A tip rule is one of two kinds, both about the person's own budgets and recurring payments; categories of `finance` and `income` have none | `INS-061`: no advice on investments or products | Add a kind |
| Months of expenses saved are given for the institution's currency only, and left out where six full months or one balance is missing | A part of the figures gives a wrong number | — |
| `insight.DismissTip` (`customer`, `session`) hides one tip of the own person for good; the week it was shown in still counts; a repeat answers the same; an unknown tip and one never offered answer `WLT-0004`; it needs the consent and its row goes with the results | Decided by the maintainer on 2026-12-26 (`INS-061`) | Change §6 |
| A rule about investments, loans or products of others is refused when the settings are read, by kind and category: the two kinds speak only of the own budgets and recurring payments, and no category under `finance` or `income` is allowed | Decided by the maintainer on 2026-12-26; loans and savings stand under `finance` (§15) | Add a kind |
| A tip that was offered is shown only while its rule is in `insight.tipRules` | Tips come from the dated rules only | — |
| A recalculation is asked under the person's consent and only drops the entries that the customer did not correct; views answer `WLT-2351` until the history is read again | Corrections and budgets stay (`INS-070`); a part of the history gives no sum | — |
| An opened overview or spending page reads at most two pages of older history, the job the rest; a person never read is left to the job | The page answers in time (`INS-071`) | — |
| `SetBudget` and `DeleteBudget` answer `WLT-2351` until the history is read to its end, and thresholds are judged only then | Their answer has no field that says a sum is partial (`INS-031`) | Add such a field |
| Staff figures count only analyses that are building or ready, from counts that the database keeps for each person | An ended consent is read by nobody (`INS-004`); no page reads every entry | — |
| The answers of consent, age and history are awaited no longer than other parts; after accounts are asked, consent is asked again before anything is answered | Silence is no yes, and a consent may end meanwhile (`INS-001`) | — |

## 16. Codes of texts

The module gives out codes and numbers, never free text (`INS-062`). Every text of an answer or event is one of these codes, a category of §15, an identifier, a day or time, or a receiver: the party ID that the customer paid, or a keyed hash for an outside receiver. The export file holds the same and the words `in`, `out`, `pending`, `completed`, `failed`, `plain`, `cash`, `own`, `undo`.

| Field | Codes | Neutral fact that the text states |
|---|---|---|
| `category` | §15 | The name of the category |
| `calculated` | `categories`, `spending_views`, `budgets` | Entries are sorted into categories; sums by month, category and receiver are shown; sums are set against limits that the customer chooses |
| `data_used` | `account_history` | The entries of the own accounts are read |
| `consent_purpose` | `insights` | The purpose to consent to |
| `missing` | `balance`, `schedules`, `bills`, `lending` | The balance, or the named source of coming payments, could not be read |
| `factor_codes` | `history`, `payment_record`, `amounts_owed`, `new_requests`, `kinds_of_credit` | The score takes in: the length of the record; whether payments were on time; the amounts owed; recent requests for credit; the kinds of credit used |
| `tip_codes`, `tip_code` | The codes of `insight.tipRules` | For a budget rule: the category is at least the named share of the spending of three months and has no budget. For a recurring rule: at least the named number of payments repeat |
| `kind`, `media_type` of the export | `insight_export`, `text/csv` | — |

A text for a code states its fact and no more. It does not judge the customer or the way money is spent: no words like "too much", "waste", "bad", "good", "should", "careless", "irresponsible", "excessive", "unnecessary" or "well done", and no comparison with other people.
