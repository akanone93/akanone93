# Pages: Privacy, Reports, Audit

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [consent](../../modules/consent.md), [reporting](../../modules/reporting.md), [operations](../../modules/operations.md) §5.6 and §5.9.

### OP-94 Figures

`/figures`, `/figures/:page` · Overview · `wallet.report.figures`

| | |
|---|---|
| Reads | `report.GetFigures` |
| Shows | Pages for customers, payments, money held, income and cost, agents, merchants, loans. Each figure with its change, its age, and `Explain`: definition, source, filter, time |
| Filters | Period, region, channel, product; the same choice stays for all pages |
| Actions | A figure opens the next level of detail; "Export" OP-106 |
| Rules | A group of fewer than `report.minGroupSize` persons is combined with others and says so (`RPT-054`). Two charts with different units never share an axis |

### OP-95 Privacy requests

`/privacy/requests`, `/privacy/requests/:id` · Record · `wallet.consent.view`

| | |
|---|---|
| Reads | `consent.ListPrivacyRequests`, `consent.GetPrivacyRequest`, `consent.ListHolds` |
| Shows | List with type, deadline by law, state. For one request: identity check, grid of modules with "asked, delivered, failed", what must be kept with law and date, holds and open obligations, the text that the person will receive |
| Decisions | "Run", "Refuse", "Correct": `consent.DecidePrivacyRequest` (`S1`, `S2`) with `wallet.consent.request` |
| Rules | An erasure says in one list what disappears, what stays and until when, before two people sign it. The certificate opens from the finished request |

### OP-96 Legal holds

`/privacy/holds` · List · `wallet.consent.hold`

| | |
|---|---|
| Reads | `consent.ListHolds` |
| Columns | Subject masked, categories, order number, placed by, review date, state |
| Actions | "Place" `consent.PlaceHold` (`S1`); "Lift" `consent.LiftHold` (`S2`) |

### OP-97 Retention

`/privacy/retention` · Overview · `wallet.consent.view`

| | |
|---|---|
| Reads | `consent.GetRetentionReport` |
| Shows | Runs as a calendar; for one run a table of categories and modules: found, deleted, held, failed; rules in force with their law; oldest record that is still there although its time is over |
| Rules | A failed part names the module and the next attempt. The page offers no way to delete by hand |

### OP-98 Register of processing

`/privacy/register` · List · `wallet.consent.view`

| | |
|---|---|
| Reads | `consent.GetRegister` |
| Filters | Module, category, purpose, receiver, country |
| Columns | Data, purpose, legal basis, receivers, place, period |
| Actions | "Export for the authority" OP-106 |
| Rules | The register is made from the declarations of the modules; the page shows since which release each row exists |

### OP-99 Data incidents

`/privacy/incidents`, `/privacy/incidents/:id` · Record · `wallet.consent.incident`

| | |
|---|---|
| Reads | `consent.ListIncidents`, `consent.ListAffected` |
| Shows | Clock to the deadline of the authority; what was found, categories, number of persons, measures; text for the persons concerned in each language; state of the messages. If the incident comes from the watch, its number and the damage report of the console, named without a link |
| Actions | "Record" `consent.RecordIncident` (`S1`); "Continue" `consent.UpdateIncident` (`S1`): assessment, message to the authority, message to the persons, end |
| Rules | The list of persons opens with a reason and shows IDs; a message goes to all of them without any person reading the list |

### OP-100 Reports

`/reports` · List · `wallet.report.view`

| | |
|---|---|
| Reads | `report.ListReports` |
| Filters | Kind, class, owner, schedule, "failed", "blocked by a check" |
| Columns | Name, period, last run with state, freshness, schedule, class |
| Actions | "Run now" `report.RequestReport` (`S1`) with period and filters; opens OP-101 |
| Rules | A report of a class that the person may not read is not in the list: `confidential` needs `wallet.report.confidential`, `secret` needs `wallet.report.secret` |

### OP-101 Report run

`/reports/runs/:id` · Record · `wallet.report.view`

| | |
|---|---|
| Reads | `report.GetReport` |
| Shows | State; totals and checks with their result, each as a sentence; "Data as of"; digest of the file; run before with the difference; downloads |
| Actions | "Download" `report.DownloadReport` with a reason; "Stop" `report.CancelReport`; "Run again" `report.RequestReport` (`S1`) |
| Rules | A run that a check has blocked shows the two numbers that do not agree and the pages where each can be examined |

### OP-102 Regulatory calendar

`/reports/calendar` · List · `wallet.report.regulatory.prepare`, `wallet.report.regulatory.approve` or `wallet.report.regulatory.send`

| | |
|---|---|
| Reads | `report.ListObligations` |
| Shows | Twelve months as lanes, one for each authority; each submission as a mark with its state: open, prepared, approved, sent, overdue |
| Filters | Authority, state, next 30 days |
| Actions | Opens OP-103 |

### OP-103 Submission

`/reports/submissions/:id` · Change · `wallet.report.regulatory.prepare`, `wallet.report.regulatory.approve` or `wallet.report.regulatory.send`

| | |
|---|---|
| Reads | `report.GetSubmission`, `report.GetReport` |
| Shows | Obligation with law and due date; checks; preview in the form of the authority; difference to the last period; `StateTrack`; receipt |
| Actions | "Prepare" `report.PrepareSubmission`; "Approve" `report.ApproveSubmission` (`S2`); "Send", "Record the hand-over" `report.SubmitReport` with the reference and the receipt |
| Rules | A figure that differs from the last period by more than the check allows needs a sentence of explanation, which is kept with the submission |

### OP-104 Deliveries to the bank's books

`/reports/deliveries` · List · `wallet.report.finance`

| | |
|---|---|
| Reads | `report.ListDeliveries` |
| Shows | `CalendarHeat` for general ledger and warehouse: delivered, confirmed, refused, missing |
| Columns | Business date, target, version of the mapping, control sums of both sides, receipt, state |
| Actions | "Deliver again" `report.RepeatDelivery` (`S1`) |
| Rules | A refused delivery shows the text of the receiving system as plain text and the rows it names |

### OP-105 Bulk actions

`/bulk`, `/bulk/:id` · Steps · `wallet.ops.bulk` or `wallet.ops.export.approve`

| | |
|---|---|
| Reads | `ops.ListBulk`, `ops.GetBulk` |
| Steps | Action from the permitted ones; file, read and checked in the page; result of the check for each row; effect in numbers and money; signatures; course and result for each row |
| Actions | "Send for signatures" `ops.PrepareBulk` (`S1`); "Sign" `ops.ApproveBulk` (`S2`, `S3` above `staff.personsStep` persons) |
| Rules | The signature covers the digest of the file. A file with one wrong row is not accepted as a whole; the wrong rows can be downloaded with their reason |

### OP-106 Exports

`/exports`, `/exports/:id` · List · `wallet.ops.export` or `wallet.ops.export.approve`

| | |
|---|---|
| Reads | `ops.ListExports`, `ops.GetExport` |
| Columns | What, filter in words, rows, personal columns (yes or no), reason, state, ends at, downloads |
| Shows | On opening: columns, number of persons, who approves, digest of the file |
| Actions | "Ask for an export" `ops.RequestExport` (`S2`, `S3`; without personal columns one signature); "Download" `ops.DownloadExport` |
| Rules | "Export" on another page opens this form with its filter filled in. Personal columns are not chosen beforehand. The page says that every file carries the staff number and is deleted after `ops.exportFileLifetime` |

### OP-107 Audit log

`/audit` · List · `wallet.ops.audit.view`

| | |
|---|---|
| Reads | `ops.ListAudit`, `ops.VerifyAudit` |
| Filters | Period, staff number, customer ID from an open view, action, page, result (done, refused), class |
| Columns | Time, staff number and role, action in words, subject, reason, class, result |
| Shows | Line with the state of the chain: "Unbroken from 1 Jan 2026 to now. Confirmed at the second place 14:32". On opening of an entry: before and after, digest, minute and root that contain it |
| Actions | "Check this period" `ops.VerifyAudit`; "Export" with `wallet.ops.audit.export` through OP-106 (class `S3`) |
| Rules | The search of the auditor is itself an entry. Entries that need a special right are left out without a sign, and the page shows no running numbers (`OPS-078`) |

### OP-108 Announcements

`/announcements` · List · `wallet.ops.announce`

| | |
|---|---|
| Reads | `ops.GetDay` |
| Columns | Text, roles, from, until, read by how many |
| Actions | "Announce" `ops.PublishAnnouncement` |
| Rules | A text with a telephone, card or identity number is refused while typing |
