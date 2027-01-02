# Reporting (`RPT`)

One place produces every report of the institution: finance, regulator, agents, merchants, risk, customers, operations and marketing. A report is a definition in configuration. The module reads the data of all modules through read models, ties financial figures to closed business days, keeps the calendar of regulatory returns and changes no data of another module.

| | |
|---|---|
| Module | `reporting` · prefix `RPT` · risk High |
| Depends on | Every module (read only), `configuration`, `connectors` |
| Used by | `migration`, the operations portal |
| Package and schema | `wallet/backend/modules/reporting`, package `report`, schema `report` in `core` |
| Errors | `WLT-2550` to `WLT-2599` |

The module runs in a process of its own in the part `staff` and reads a replica. Small reports are answered at once, large ones are produced by background tasks.

## 1. Scope

**In:** report definitions, data sets and their freshness, financial correctness, report runs and files, regulatory calendar and submission, suspicious-activity reports, general ledger export, management figures, warehouse extract, access rights to reports and columns.
**Out:** the calculation of balances, limits and fees (their owner modules), cases and decisions on money laundering (`risk`), exports of single customer records by staff (`operations`), the statements of customers (`accounts`).

## 2. Data

No field holds a name or other personal value in the schema `report`; data sets carry party IDs. Where a definition needs personal columns, the values are read from `parties` for a purpose while the file is written and are not stored.

### 2.1 Definition (document of the kind `reports`)

| Field | Type | Notes |
|---|---|---|
| `code`, `version` | text, integer | Version from `configuration` |
| `data_set` | code | §2.2 |
| `columns` | list | Field code, title by language, class |
| `filters` | list | Field, operator, value or parameter |
| `period` | `day`, `week`, `month`, `quarter`, `year`, `range` | |
| `grouping` | list | With sums and counts |
| `formats` | `csv`, `xlsx`, `pdf`, `xml` with template | |
| `schedule` | calendar rule or empty | |
| `receivers` | roles, connector or mail list of staff | |
| `class` | `open`, `confidential`, `secret` | |
| `owner` | role | |
| `kind` | `management`, `financial`, `regulatory`, `suspicious` | Decides the rules that apply |
| `checks` | list of check rules | For regulatory and financial |

### 2.2 Data set

| Field | Type | Notes |
|---|---|---|
| `code` | text | For example `movements` |
| `fields` | list | Name, type, meaning, class, `personal` marker |
| `fill` | `events`, `nightly`, both | |
| `freshness_class` | `operational`, `financial` | |
| `as_of` | instant and business date | Time up to which complete |
| `rebuild_at` | instant | Last complete rebuild |

### 2.3 Report run

| Field | Type | Notes |
|---|---|---|
| `id` | `rpt_` | |
| `definition_code`, `definition_version` | | Fixed at request |
| `parameters`, `period_from`, `period_to` | | |
| `requested_by` | `stf_` ID or `schedule` | |
| `state` | §3.1 | |
| `data_as_of` | instant | |
| `totals` | per currency | For financial |
| `file_ref`, `sha256`, `rows`, `expires_at` | | Encrypted file in object storage |
| `supersedes` | `rpt_` or empty | Correction |
| `difference_ref` | object | What changed against the superseded run |

The parts of a file lie in the object store ([W-0039](../adr/w-0039-encrypted-file-store.md)); `report.part` keeps for each the reference of the store and its digest. In the program a download is still refused, because it reads in the transaction of its request.

### 2.4 Submission

| Field | Type | Notes |
|---|---|---|
| `id` | `rpt_` of the run plus attempt number | |
| `obligation_code` | text | Entry of the calendar |
| `due_at` | instant | |
| `state` | §3.2 | |
| `change_id` | `chg_` ID | Signatures of the compliance officer and of the person who prepared it |
| `channel` | `connector`, `download` | |
| `receipt_ref`, `external_reference` | | |

### 2.5 Other records

| Record | Content |
|---|---|
| `download` | Run ID, staff ID, time, reason, client |
| `gl_delivery` | Business date, mapping version, control sum, state, receipt, attempts |
| `extract_waiting`, `extract_line`, `extracted` | What no extract holds yet, the lines taken for the next one, and what the extracts hold of each record |
| `warehouse_batch` | Date, data set, schema version, file, row count, hash, state |
| `sar_entry` | Number `STR` with year and counter, case ID, run ID, state, authorised group only |
| `deletion_list` | Pseudonym, date of erasure, delivered at |

## 3. States

### 3.1 Report run

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> running
  queued --> cancelled
  running --> ready
  running --> blocked
  running --> failed
  running --> cancelled
  blocked --> queued
  ready --> expired
  failed --> queued
```

| From | To | When |
|---|---|---|
| — | `queued` | `report.RequestReport` or a schedule |
| `queued` | `running` | A task takes it |
| `running` | `ready` | Checks passed and the file is stored |
| `running` | `blocked` | A financial total differs from the ledger, or a check rule fails |
| `running` | `failed` | An error after the last attempt |
| `queued`, `running` | `cancelled` | By the requester or an administrator |
| `blocked`, `failed` | `queued` | Repeated after correction |
| `ready` | `expired` | After `report.fileLifetime`, except submitted files |

`cancelled` and `expired` are final.

### 3.2 Submission

| From | To | When |
|---|---|---|
| — | `open` | The calendar creates the obligation |
| `open` | `prepared` | A run is `ready` and attached |
| `prepared` | `approved` | The compliance officer approves this file hash |
| `prepared` | `open` | Returned for correction |
| `approved` | `sending` | `report.SubmitReport` |
| `sending` | `submitted` | A receipt is stored |
| `sending` | `approved` | Sending failed; repeated later |
| `open`, `prepared`, `approved`, `sending` | `overdue` | `due_at` passed |
| `overdue` | `submitted` | Sent late, with a reason |

`submitted` is final; a correction is a new obligation linked to it.

## 4. How it works

Events fill the operational read models; a nightly job after the day closing rebuilds the financial ones from the tables of the owner modules through their interfaces. A run takes the definition version and the data set at a stated time, writes the file, computes totals and, for financial reports, compares them with the ledger before release.

## 5. Requirements

### 5.1 Definitions and data sets

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-001` | Every report **MUST** come from a definition of the kind `reports` with the fields of §2.1, changed only through the life cycle of `configuration`. | I, C | High | WIP |
| `RPT-002` | If a definition names an unknown field, a column above the class of the definition, or a format without its template, then the check **MUST** refuse it with `WLT-2550`. | U | Medium | WIP |
| `RPT-003` | The installation **MUST** deliver all definitions of §14, and a country pack **MUST** be able to add the regulator's with templates and check rules. | I, U | Medium | WIP |
| `RPT-004` | Every data set **MUST** have documented fields with type, meaning and class, and every run **MUST** state `data_as_of`. | C, U | Medium | WIP |
| `RPT-005` | Operational data sets **MUST** be at most `report.freshness` behind; financial data sets **MUST** be filled from closed business days only. | I, L | High | WIP |
| `RPT-006` | If a data set is older than its limit, then the module **MUST** show the age on the report and, for financial and regulatory reports, refuse the run with `WLT-2551`. | F | High | WIP |
| `RPT-007` | An event received twice or out of order **MUST** leave the read model as if each arrived once in order. | P, F | High | WIP |
| `RPT-008` | A read model **MUST** be rebuildable from the tables of the owner modules without stopping reports, and a nightly comparison of counts and sums **MUST** alert on a difference. | I, F | High | WIP |
| `RPT-009` | The module **MUST NOT** change data of another module. | S, U | High | WIP |

### 5.2 Correctness

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-010` | A financial report **MUST** name the business days it covers and **MUST** be refused with `WLT-2552` while any of them is not `closed`. | I | High | WIP |
| `RPT-011` | A financial report **MUST** state the totals of the ledger for its scope, and if its own totals differ by one minor unit, the run **MUST** become `blocked`, not be released and alert the finance controller. | I, P | High | WIP |
| `RPT-012` | The same definition version, parameters and closed days **MUST** give a byte-identical file. | P, I | High | WIP |
| `RPT-013` | A change after release **MUST** be a new run that supersedes the old one, with the difference per line shown; the old file **MUST** stay. | I | High | WIP |
| `RPT-014` | Amounts **MUST** be written with the decimals of the currency and never rounded across currencies; totals **MUST** be per currency. | U | High | WIP |

### 5.3 Runs, files and rights

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-020` | A request above `report.syncMaxRows` **MUST** run as a background task on a replica with bounded memory, and **MUST NOT** raise the latency of payments above target. | L, F | High | WIP |
| `RPT-021` | At most `report.concurrentRuns` large runs **MUST** run per institution; further ones **MUST** wait in order. | I | Medium | WIP |
| `RPT-022` | The requester **MUST** be able to cancel a queued or running run, and **MUST** be told when it is ready or failed. | E | Low | WIP |
| `RPT-023` | A crash of a task **MUST** lead to a repeat of the run, with at most `report.maxAttempts`, and **MUST NOT** leave a partial file readable. | F | High | WIP |
| `RPT-024` | A repeated request with the same definition version, parameters and data time **MUST** return the existing run. | I | Medium | WIP |
| `RPT-025` | Files **MUST** be encrypted, expire after `report.fileLifetime` and every download **MUST** be recorded with person and time. | S, I | High | WIP |
| `RPT-026` | The rights on a report and on each column **MUST** be checked at request and at download; a missing right **MUST** refuse with `WLT-2553`. | S | High | WIP |
| `RPT-027` | Personal columns **MUST** need the matching right and a reason, be limited by PTY-043 and be recorded in the audit log. | S | High | WIP |
| `RPT-028` | A scheduled report **MUST** be sent only to receivers who hold the rights at the time of sending; others are removed and the owner told. | S, I | High | WIP |

### 5.4 Regulatory returns

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-030` | The module **MUST** create each obligation of the calendar with its due time from the country pack and the institution. | U, I | High | WIP |
| `RPT-031` | A submission **MUST** pass the check rules before approval; a failed rule **MUST** be shown with the line and **MUST** block approval with `WLT-2554`. | U, E | High | WIP |
| `RPT-032` | A submission **MUST** be approved by the compliance officer, who **MUST** differ from the preparer, on the file hash; a changed file **MUST** need a new approval. | S, I | High | WIP |
| `RPT-033` | An approved file **MUST** be sent through `report_delivery`, or downloaded with proof of hand-over, and the receipt **MUST** be stored. | C, E | High | WIP |
| `RPT-034` | If sending fails or no receipt arrives, then the module **MUST** repeat with the same reference so that the authority receives it once, and alert after `report.sendAlertAfter`. | F, C | High | WIP |
| `RPT-035` | The module **MUST** remind the owner `report.reminderBefore` the due time, mark `overdue` after it, publish `report.overdue` and alert the compliance officer. | I | High | WIP |
| `RPT-036` | A sent report and its receipt **MUST** be kept for `report.retention` and **MUST NOT** be removed earlier. | S | High | WIP |
| `RPT-059` | Where `taxes.residenceReports` names a report, the module **MUST** make it from the confirmed declarations of tax residence and the balances of the period, and **MUST** list customers whose declaration is missing or contradicts their place. | U, I | High | WIP |
| `RPT-060` | What arrives after the extract of its day was made **MUST** go into the next extract, marked with its own day. The sum over all extracts **MUST** equal the ledger. | P, F | Medium | WIP |
| `RPT-061` | The module **MUST** offer the definitions `cash_transactions`, `risk_assessment`, `rating_changes`, `alert_service`, `tricked_refunds` and `suppliers`. The report of cash above the threshold of the pack **MUST** be prepared by itself in time for `aml.cashReportDays`. | I, U | High | WIP |
| `RPT-062` | Where `fees.yearlyStatement` is on, each customer **MUST** get once a year a statement of all fees, taxes and interest by service. Its sums **MUST** equal the ledger. | P, E | Medium | WIP |

### 5.5 Suspicious-activity reports

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-040` | A suspicious-activity report **MUST** be prepared only from a case of `risk`, have its own number series without gaps and the class `secret`. | I, S | High | WIP |
| `RPT-041` | It **MUST** be visible only to the authorised group; other persons **MUST** receive `WLT-0004` for it, and **MUST NOT** find it in lists, searches, counts, exports, notices or the audit views. | S | High | WIP |
| `RPT-042` | No event, message, customer view or log **MUST** show that a report exists or was asked for. | S | High | WIP |

### 5.6 General ledger, figures and warehouse

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RPT-050` | After each day closing the module **MUST** map the day export of LED-085 with `report.glMapping` and deliver it through `general_ledger` with the control sum. | I, C | High | WIP |
| `RPT-051` | If an account code has no mapping or the mapped control sum differs, then the delivery **MUST NOT** be sent and **MUST** fail with `WLT-2555` and an alert. | U, I | High | WIP |
| `RPT-052` | A delivery **MUST** be repeated until a receipt, with the same date and file, so that a repeat has no second effect; an institution **MUST** be able to repeat a date. | F, C | High | WIP |
| `RPT-053` | Every management figure **MUST** be calculated exactly as defined in §15, and the same definition **MUST** be used on every page and report. The answer **MUST** carry definition, source, filter and time of the data for each figure. | U, C | Medium | WIP |
| `RPT-054` | Drill-down **MUST NOT** show a group of fewer than `report.minGroupSize` persons without the right for personal data, and small groups **MUST** be combined. | S, P | High | WIP |
| `RPT-055` | The warehouse extract **MUST** carry pseudonymous IDs, never party IDs or personal values, a schema version and a control sum per file. | S, C | High | WIP |
| `RPT-056` | On `consent.dataErased` the module **MUST** remove the person from read models and files still held and add the pseudonym to the deletion list sent with the next extract. | I | High | WIP |
| `RPT-057` | A schema change of the extract **MUST** only add fields within a version; a breaking change **MUST** be a new version with both delivered for `report.warehouseOverlap`. | C | Medium | WIP |
| `RPT-058` | If the receiver of the extract is unreachable, then batches **MUST** be kept and delivered in order when it returns, without gaps. | F | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `report.ListReports` | `staff` | Definitions and runs the person may see | `permission` |
| `report.RequestReport`, `CancelReport` | `staff`, `system` | Start or cancel a run | `permission+reason` |
| `report.GetReport`, `DownloadReport` | `staff` | State and file | `permission+reason` |
| `report.ListObligations`, `GetSubmission`, `PrepareSubmission` | `staff` | Calendar, one submission with its checks, preparation | `permission` |
| `report.ApproveSubmission` | `staff` | Compliance approval | `four-eyes` |
| `report.SubmitReport` | `staff` | Send or record hand-over | `permission` |
| `report.PrepareSuspiciousReport` | `staff` | From a risk case | `permission+reason` |
| `report.RepeatDelivery` | `staff` | General ledger or warehouse again | `permission+reason` |
| `report.ListDeliveries` | `staff` | Deliveries to general ledger and warehouse by day, with sums, receipt and state | `permission` |
| `report.GetFigures` | `staff` | Management pages | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `report.ready` | A run is ready | Run ID, definition code, requester |
| `report.blocked`, `report.failed` | A run was stopped or failed | Run ID, definition code, reason code |
| `report.submitted` | A receipt was stored | Run ID, obligation code, time |
| `report.overdue` | A due time passed | Obligation code, due time |
| `report.glDelivered` | A receipt for a day export | Business date, control sum |

Suspicious-activity reports publish no event (RPT-042).

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2550` | `DEFINITION_INVALID` | A definition fails its checks | — (staff) |
| `WLT-2551` | `DATA_NOT_CURRENT` | A data set is older than its limit | — (staff) |
| `WLT-2552` | `DAY_NOT_CLOSED` | A covered business day is open | — (staff) |
| `WLT-2553` | `REPORT_NOT_PERMITTED` | Missing right for report or column | — (staff) |
| `WLT-2554` | `CHECK_RULE_FAILED` | A regulatory check failed | — (staff) |
| `WLT-2555` | `GL_MAPPING_INCOMPLETE` | Missing mapping or control sum differs | — (staff) |
| `WLT-2556` | `FILE_EXPIRED` | The file has expired | — (staff) |
| `WLT-2557` | `SUBMISSION_STATE` | Approval or sending not possible in this state | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `report.definitions` | delivered set of §14 | valid definitions | Country, Institution | Four-eyes |
| `report.freshness` | 5 min | 1–60 min | Institution | Live |
| `report.syncMaxRows` | 5,000 | 100–50,000 | Installation | Restart |
| `report.concurrentRuns` | 3 | 1–20 | Installation | Restart |
| `report.maxAttempts` | 3 | 1–10 | Installation | Restart |
| `report.fileLifetime` | 30 d | 1–90 d | Institution | Four-eyes |
| `report.retention` | country value | not below the law | Country, Institution | Dated |
| `report.calendar` | country pack | dates and rules | Country, Institution | Dated |
| `report.reminderBefore` | 3 bd | 1–15 bd | Institution | Live |
| `report.sendAlertAfter` | 1 h | 5 min–24 h | Institution | Live |
| `report.glMapping` | none | every code of the chart | Institution | Four-eyes |
| `report.minGroupSize` | 10 | 10–1,000 | Country, Institution | Four-eyes |
| `report.warehouseMode` | `off` | `off`, `daily_files`, `stream` | Institution | Four-eyes |
| `report.warehouseOverlap` | 90 d | 30–365 d | Installation | Restart |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.report.view` | List and read `open` reports | `report.ListReports`, `RequestReport`, `CancelReport`, `GetReport`, `DownloadReport`; reports of the class `open` |
| `wallet.report.confidential` | Read `confidential` reports of the own area | The operations of `wallet.report.view` for the class `confidential` of the own area |
| `wallet.report.secret` | Read `secret` reports | The operations of `wallet.report.view` for the class `secret` |
| `wallet.report.personal` | Include personal columns, with a reason | Needed as well for `report.RequestReport` with personal columns |
| `wallet.report.finance` | Run financial reports and general ledger deliveries | `report.ListDeliveries`, `RepeatDelivery`; `report.RequestReport` for financial reports |
| `wallet.report.figures` | Management pages | `report.GetFigures` |
| `wallet.report.regulatory.prepare` | Prepare submissions | `report.ListObligations`, `GetSubmission`, `PrepareSubmission` |
| `wallet.report.regulatory.approve` | Approve submissions | `report.ListObligations`, `GetSubmission`, `ApproveSubmission` |
| `wallet.report.regulatory.send` | Send or record hand-over | `report.SubmitReport` |
| `wallet.report.suspicious` | The authorised group for suspicious-activity reports | `report.PrepareSuspiciousReport`, `GetSubmission`; the second only for these reports |

## 11. App pages

None. Customers receive statements from `accounts`.

## 12. Portal pages

- Report list, request, run state and download: [operations portal](../ui/operations-portal.md).
- Regulatory calendar, check results, approval and sending: [operations portal](../ui/operations-portal.md).
- Management pages with drill-down: [operations portal](../ui/operations-portal.md).
- General ledger deliveries, warehouse extract, suspicious-activity reports (authorised group only): [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `RPT-002/a` | A definition of class `open` with a `secret` column | It is checked | `WLT-2550` |
| `RPT-007/a` | The event of a completed movement of 250 arrives twice | The read model is filled | The sum counts 250 once |
| `RPT-010/a` | 14 December is still `closing` | A monthly balance report that covers it is run | `WLT-2552` |
| `RPT-011/a` | The read model lacks one journal of 100.00 | A day report is run | State `blocked`; the finance controller is alerted; no file is released |
| `RPT-012/a` | A closed month | The same report is run on two days | The two files have the same SHA-256 |
| `RPT-013/a` | A correction on the open day with a value date in a released month | The report is run again | A new run shows the line difference; the first file is unchanged |
| `RPT-023/a` | A task stops after half of 2,000,000 rows | Another takes the run | One complete file exists; the partial file is not readable |
| `RPT-026/a` | A marketing user without `wallet.report.personal` | A report with telephone numbers is requested | `WLT-2553` |
| `RPT-032/a` | A prepared return approved on hash A, then regenerated with hash B | `report.SubmitReport` is called | `WLT-2557`; a new approval is needed |
| `RPT-034/a` | The connector times out after the authority received the file | The module repeats | One receipt is stored; the authority holds one submission |
| `RPT-035/a` | A return due on 15 January is still `prepared` on 16 January | The check runs | `overdue`, `report.overdue` and an alert |
| `RPT-041/a` | A support lead asks for the run ID of a suspicious-activity report | `report.GetReport` is called | `WLT-0004`; it appears in no list or audit search of the lead |
| `RPT-051/a` | A new account code `4300` without mapping | The day is closed | `WLT-2555`; nothing is delivered |
| `RPT-054/a` | A drill-down to 6 persons without the right | The page is opened | The group is combined with others; 6 is not shown |
| `RPT-056/a` | A person erased today with a pseudonym in yesterday's extract | The next extract is produced | The pseudonym is in the deletion list |

## 14. Delivered definitions

Class: O open, C confidential, S secret. Country packs add the regulator's returns and their templates.

| Code | Area | Content | Period | Class |
|---|---|---|---|---|
| `trial_balance` | finance | Balances per account code and currency | day | C |
| `ledger_movements` | finance | Totals per movement type | day | C |
| `fee_income` | finance | Fees and taxes on fees by type | month | C |
| `fx_position` | finance | Open positions and margin | day | C |
| `safeguarding` | finance | Customer money against safeguarded money | day | C |
| `money_in_transit` | finance | Accounts 1200 and 2400 by age | day | C |
| `open_differences` | finance | Accounts 1900 and 2900 and exceptions | day | C |
| `adjustments` | finance | All adjustments with persons and reasons | day | C |
| `settlement_summary` | finance | Batches and payouts | day | C |
| `tax_due` | finance | Taxes to pay per tax | month | C |
| `unclaimed_money` | finance | Account 2600 and age | month | C |
| `loan_portfolio` | finance | Principal, arrears by age, write-offs | month | C |
| `savings_balances` | finance | Goals, deposits, groups, interest | month | C |
| `regulator_wallet_returns` | regulator | Wallet counts, balances and volumes, template of the country | month, quarter | C |
| `regulator_safeguarding` | regulator | Safeguarding evidence | day, month | C |
| `regulator_payments` | regulator | Payments by channel and route | month | C |
| `regulator_complaints` | regulator | Complaints, age, outcome | quarter | C |
| `regulator_fraud` | regulator | Fraud cases and losses | quarter | S |
| `suspicious_activity` | regulator | Report from a case | on demand | S |
| `cash_transactions` | regulator | Cash above the thresholds of the pack, by person and business | day | S |
| `tricked_refunds` | regulator | Payments made under deception: cases, amounts, refunds, shares, refusals by reason, times | quarter | S |
| `agent_network` | agents | Outlets, active, areas, status | week | C |
| `agent_cash` | agents | Cash-in, cash-out, float level and shortage | day | C |
| `agent_commission` | agents | Commission earned, paid, taken back | month | C |
| `agent_quality` | agents | Complaints, refused registrations, risk flags | month | C |
| `merchant_volume` | merchants | Payments, refunds, shops | day | C |
| `merchant_settlement` | merchants | Unsettled and reserve | day | C |
| `merchant_disputes` | merchants | Disputes and chargebacks | month | C |
| `risk_decisions` | risk | Allow, challenge, hold, refuse by rule | day | C |
| `risk_queue` | risk | Age and outcome of risk items | day | C |
| `screening_summary` | risk | Hits, true and false | month | C |
| `risk_assessment` | risk | Movements, customers and alerts by product, channel, area and rating | quarter | C |
| `rating_changes` | risk | Changes of ratings by reason and trigger | month | S |
| `alert_service` | risk | Alerts by severity, age and handling time; checks of outside models | month | C |
| `customer_growth` | customers | Registrations, levels, funnel | week | O |
| `customer_activity` | customers | Active customers by 30 and 90 days | month | O |
| `customer_closures` | customers | Closures and reasons codes | month | C |
| `dormant_wallets` | customers | Dormant and unclaimed wallets | month | C |
| `queue_service` | operations | Volume, age, breaches by kind | day | C |
| `system_health` | operations | Success rates, latency, connectors, failed jobs | day | O |
| `complaint_handling` | operations | Complaints, deadlines, reasons | month | C |
| `staff_access` | operations | Searches, views, exports by role | month | S |
| `suppliers` | operations | Outside systems with supplier, function, data, places and plan for leaving | on demand | C |
| `campaign_results` | marketing | Sent, delivered, read, effect | per campaign | C |
| `product_use` | marketing | Use by feature and channel | month | O |
| `points_and_offers` | marketing | Points issued, redeemed, offers used | month | C |

## 15. Figures

"Completed" counts movements in `completed`; refunded and reversed ones are netted where stated.

| Figure | Definition |
|---|---|
| Registered customer | Party with a wallet, state `active` or `restricted` |
| Active customer 30 d | Customer with at least one completed movement they started in the last 30 days |
| Active customer 90 d | The same for 90 days |
| Activation rate | New customers with a first completed movement within 30 days, divided by new customers |
| Active agent | Outlet with at least one completed cash movement in the last 30 days |
| Active merchant | Merchant with at least one payment received in the last 30 days |
| Payment count | Completed movements excluding own transfers and probes |
| Payment value | Sum of amounts of payment count, per currency |
| Success rate | Completed divided by completed plus failed and refused, excluding refusals for limits |
| Refusal rate | Refused divided by all movements started |
| Pending rate | Movements older than 1 h and not final, divided by all started |
| Average time to complete | Median and 95th percentile from `received` to `completed` |
| Cost per movement | Costs of code `5100` plus messaging and run costs, divided by payment count |
| Fee income | Credits less debits on code `4000` |
| Net revenue | Codes 4000, 4100, 4200 less 5000, 5100, 5300, 5500 |
| Float | Sum of code `2100` at day end |
| Float shortage rate | Outlets refused a cash-out for float, divided by outlets with a cash-out |
| Customer money | Sum of codes 2000, 2010, 2020, 2030, 2050, 2200, 2210, 2300, 2600 |
| Open points | Balance of code `2700` |
| Money in transit | Balance of code `1200` |
| Share of arrears | Principal of loans with a payment 30 days or more late, divided by principal outstanding |
| Loss rate of loans | Written-off principal in 12 months divided by average principal |
| Fraud loss rate | Confirmed fraud losses divided by payment value |
| Complaint rate | Complaints per 1,000 active customers in 30 days |
| Complaints on time | Answered within the deadline, divided by due |
| Dispute rate | Disputes per 1,000 payments |
| Queue timeliness | Items decided before the deadline divided by items due |
| Support load | Conversations started per 1,000 active customers in a day |
| Message delivery rate | Delivered divided by sent |
| Availability | Share of time in which payment operations answered within target |

## 16. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| An operational data set is filled by the events of one module and by nobody else: `customers` by `parties`; `complaints` and `disputes` by `support`; `fraud` by `trust`; `risk_decisions`, `risk_items`, `screening`, `rating_changes` and `alerts` by `risk`; `queues` by `operations`; `points` by `marketplace`. A thing is counted once with its newest state, something that happened under the ID of its event; no record names a person. The other data sets stay empty until their owner sends | One owner can say when a data set is whole; two cannot | Mapping in the program `reporting` |
| Each of these modules says once a minute up to which time `reporting` has all its events. A delivery that waits or has failed, and a change that is still running, hold that time back. `RPT-005` and `RPT-006` measure the age of an operational data set from it | A quiet hour and a broken delivery look the same to the receiver; only the sender can tell them apart | `report.freshness` |
| A document `reports` says with `scheduled` that its report is made after each period, and with `due` how many days or business days after the period its return is owed; `covers` names the entry of `reporting.calendar` that it answers | The pack names duties in words; only a person can say which report does one. An entry that no report covers raises `reporting.CalendarOpen` | The documents `reports` of the release |
| A schedule makes one run for each period, also when the data changes later; what was due before the plan came into force is not owed by it | Newer data would else make a run at every pass; an old duty is known to nobody here | `queue_scheduled`, `obligations` |
| Cash that a person paid in and took out counts together, for one transaction or within a window of days; the window is a setting of the module, one week in the program, because the pack states none | `RPT-061`; amounts that are split must not hide | A key of the pack |
| A currency for which the pack states no threshold is reported whole; the report is due at the first moment (UTC) of its last day | `RPT-061`; stricter reading | A key of the pack |
| The report of cash is prepared without a person and without a reason, although a report with personal columns is otherwise never scheduled; nobody can take it out without right, reason and signature | `RPT-061` says "by itself" | — |
| The yearly statement waits until every day of the year is filled and its sums equal the ledger; a difference alerts staff and nothing is sent | `RPT-062` | — |
| Financial reports use only closed days | Figures that can still change cannot be reconciled | — |
| A financial difference blocks release completely | A nearly right figure is used as if right | Decision record |
| Suspicious-activity reports are answered with "not found" to others | A refusal would reveal that one exists | — |
| Groups below 10 are combined | Protects against identifying single persons | `report.minGroupSize` |
| Read models, not queries on the live tables | Payments must not slow down | Decision record |
| Returns are approved by the compliance officer | Legal duty rests there | Country pack |
| A submission is named by an identifier of its own before a run is attached | An open obligation has no run whose `rpt_` could name it | Document change in §2.4 |
| The same event sequence with other content changes nothing and is a conflict | One of the two is wrong, and neither can be trusted | — |
| A read model with more than 1,000 groups gives no totals | A part of the totals would look like all of them | — |
| An overdue submission is still prepared and approved before it is sent | §3.2 draws no step for it; without one a late return could leave unapproved | Document change in §3.2 |
| The database schema of the module is `report` | An event type begins with the name of its schema | — |
| `confidential` and `secret` are read from the signed permissions of the request; the own area comes from the module's staff interface, and an unknown area is refused | The operations declare neither permission, so the declaration cannot give them | Declare them on the operations |
| Each requester has a run of their own; all schedules share one | Only the requester cancels and is told (RPT-022); another person's run is not handed out | Document change in RPT-024 |
| Every report runs in the background and counts towards `report.concurrentRuns` | One way that is bounded in memory | Performance budget |
| Only `csv` and `xml` are written; a request for `xlsx` or `pdf` is refused | There is no writer for them; a wrong file is worse than none | Add a writer |
| A scheduled run names a schedule ID (`sch_`) as its requester, never carries personal columns and is sent to staff only | The requester is an entity ID; nobody gives a reason for a schedule | Document change in §2.3 |
| A data set of balances takes the last day of the period and never adds days | A sum of balances of several days is no figure | — |
| A run corrects an older one only if its bytes differ; an older run with other bytes cannot be attached or sent | Equal files correct nothing; a stale figure must not leave | — |
| A return is an unfiltered report | A part of the figures would be sent as the whole | Calendar entry that names the filter |
| An approved return whose report was corrected is prepared again, which removes the approval | §3.2 draws no step for it, and RPT-032 asks for a new approval | Document change in §3.2 |
| A return is `approved` again only if the first sending certainly did not leave; otherwise it stays `sending` and is repeated under the same reference | What is unknown stays unknown | — |
| The export limit of personal data is asked when the first part is fetched; the second person is judged by the owner of PTY-043 | The number of records is known then | — |
| The difference between two runs is stored per line; answers give the number of lines | No operation returns lines | Add an operation |
| The submission of a suspicious-activity report has the UUID of its run | Preparing answers with the run only, and no list may show the submission | Document change in §6 |
| Reports of suspicion stand in a table of their own; no run, list, count or file of the store holds one | Nothing that shows reports can show one by mistake | — |
| `ApproveSubmission` and `SubmitReport` of such a report also ask the staff interface for `wallet.report.suspicious`, of both approvers; others get `WLT-0004` | The operations declare the regulatory rights only | Declare the right on the operations |
| A member who is one of its parties or related to one gets `WLT-0004` | The person concerned must not learn of it (`RSK-092`) | — |
| Such a report leaves by the connector only and no operation shows its file | No operation that hands out files is open to the group | Document change in §10 |
| A sent return and its file are never removed while `report.retention` is not known | It may not be removed earlier than the law asks | Set `report.retention` |
| A pass of the jobs holds a lease of 10 minutes; every step is also safe without it | One instance works at a time | — |
| A day for the general ledger is blocked also if the ledger's control sum differs from the one computed here or the debits and credits of a currency differ | A posting that does not balance is wrong | — |
| Only figures of account balances and payment count and value of 30 days are given; balances take the balance that the ledger states | The other figures of §15 need data that the read models do not hold exactly | Add data sets |
| Small groups are combined for everybody | `report.GetFigures` proves no right for personal data | Declare `wallet.report.personal` on it |
| The extract leaves out the data set of tax residence, carries codes, amounts and keyed pseudonyms only, and takes a day once, after the night. A record that arrives or changes later goes with the next day's files, with its own day and the column `entry`: what was counted is `taken_back` with a negative amount and `counted` anew | Places of residence are personal; the plain sum of all lines is always that of the read model (`RPT-060`) | Document change in §4 |
| Lines of runs of an erased person are removed and those runs end; files that a return names and reports of suspicion stay | The law asks to keep them | — |
| `RPT-057`: `modules/reporting/extract.tsv` records the columns and a test refuses a removed or moved one within a version; a second version is delivered beside the first only once one exists | There is one version | With version 2 |
| A document of the kind `reports` is one definition, named by its code, with a field `version`. It may replace a delivered definition only with the same data set, kind and class; it holds no schedule yet | Who sees a report and which rules apply to it is no choice of a document (`RPT-001`, `RPT-003`) | Change of this table |
