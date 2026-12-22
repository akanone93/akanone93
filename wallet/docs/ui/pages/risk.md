# Pages: Risk and Fraud

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [risk](../../modules/risk.md), [trust](../../modules/trust.md).

Cases of the kinds `aml` and `insider` and reports of suspicion exist only for holders of their right. For everybody else no page, number, search, count, error or empty place says that there is something ([risk](../../modules/risk.md) `RSK-084`).

### OP-84 Risk today

`/risk` · Overview · `wallet.risk.view`

| | |
|---|---|
| Reads | `risk.ListCases`, `risk.GetRuleQuality`, `trust.GetWarningReport` with `wallet.trust.view`, `connector.GetHealth` with `wallet.connector.view` |
| Shows | Decisions per minute by answer as `BandChart`, with the usual share as band; missing decisions; held payments with the time left as a ring; cases by kind and deadline; age of the screening lists; rules that cause a jump, by name |
| Actions | "Next held payment" OP-03; "Look at the rule" OP-88 |
| Rules | A jump over `risk.surgeFactor` is a hatched field in the chart with the rules that cause it (`RSK-035`) |

### OP-85 Cases

`/risk/cases` · List · `wallet.risk.view`

| | |
|---|---|
| Reads | `risk.ListCases` |
| Filters | Kind, state, deadline, assigned to me, linked, result |
| Columns | Kind in words, subject masked, amount concerned, reasons, deadline, state, who works on it |
| Actions | Opens OP-86; for the lead "Assign" `risk.AssignCase` with `wallet.risk.lead`; "Open a case" `risk.OpenCase` (`S1`) |

### OP-86 Case

`/risk/cases/:id` · Record · `wallet.risk.view`

| | |
|---|---|
| Reads | `risk.GetCase`, `risk.GetDecision`, `risk.GetPartyRating`, `risk.FindListEntries`, `trust.GetReport` with `wallet.trust.view`, `movement.Get` with `wallet.movement.view` |
| Shows | What happened, in one sentence; reasons as sentences with the figure and the usual value of this customer; time line of the facts used; `LinkWheel` with payees, phones and outlets in common; road of the money with kept amounts as hatched parts; evidence with source; linked cases; for a fraud report the answers of the customer and the messages to both sides |
| Decisions | Results of the kind in [risk](../../modules/risk.md) §4.6: `risk.DecideCase` (`S1`, `S2`, `S3`), with measures that can go with them |
| Actions | "Ask the customer" `risk.RequestInformation` (`S1`), "Stop asking" `risk.CloseInformationRequest`; "Add evidence" `risk.AddEvidence`; "Link" `risk.LinkCases`; "Give back" `risk.ReturnCase`; "Keep the amount longer" `risk.KeepAmount` (`S2`), "Free the amount", "Return it to the payer" `risk.ReleaseAmount` (`S2`, `S3`) |
| Rules | The text to the customer is the neutral one of the module and is shown before it is sent. A decided case cannot be changed; "New information" opens a linked case (`RSK-097`). What a rule needs to work, such as a threshold, is shown only with `wallet.risk.rules` |

### OP-87 Risk view of a party

`/customers/:id/risk` · Record · `wallet.risk.view` and an open customer view

| | |
|---|---|
| Reads | `risk.GetPartyRating`, `risk.ListCases`, `risk.GetDecision`, `risk.FindListEntries`, `trust.GetProtection` with `wallet.trust.view` |
| Shows | Rating with its parts as `Waterfall` of points, review date, who accepted it; decisions of 90 days as a strip; list entries; warnings shown and answered; own protection of the customer |
| Actions | "Raise the rating" `risk.SetRating` (`S0`), "Accept or lower" `risk.SetRating` (`S2`) with `wallet.risk.rating`; "Screen again" `risk.Screen` (`S1`); "Put on a list" OP-89 |
| Rules | The page is not linked from the customer view for persons without the right, and leaves no gap there |

### OP-88 Rules

`/risk/rules`, `/risk/rules/:id` · Editor · `wallet.risk.rules`

| | |
|---|---|
| Reads | `config.GetVersion`, `config.ListVersions`, `risk.GetRuleQuality` |
| Shows | Rules by pack with mode, outcome, hits, share confirmed, share false. One rule as a sentence that can be read aloud, beside its form: conditions, thresholds, outcome, reason; one example that matches and one that does not |
| Actions | "Try on the last 30 days" `risk.TrialRules`; "Run silently" `risk.StartSilentRun`, `risk.StopSilentRun`; "Save as draft" `config.PutDraft` with `wallet.risk.rules`; "Send for release" `config.Submit` (`S2`, `S4`), signed with `wallet.risk.approve_rules`; "Return to the version before" `config.Rollback` (`S2`) with `wallet.config.activate` |
| Rules | The trial shows customers affected, value, overlap with other rules, and ten examples without names. Signing is not offered before the silent run is ready (`WLT-1702`). A rule that loosens is marked by the page itself, from the comparison of both versions |

### OP-89 Lists

`/risk/lists` · List · `wallet.risk.view`

| | |
|---|---|
| Reads | `risk.FindListEntries` |
| Filters | List (block, allow, watch), kind of subject, owner, ends within 14 days, "waits for a second person" |
| Columns | Subject as kind and masked value, list, reason, owner, since, ends, state |
| Actions | "Enter" `risk.PutListEntry` (`S1`), "Confirm" `risk.ConfirmListEntry` (`S2`), "End" `risk.EndListEntry` (`S1`) with `wallet.risk.lists` |
| Rules | An account number is typed in full, checked and never shown again. An entry without an end cannot be saved |

### OP-90 Screening

`/risk/screening` · List · `wallet.risk.screening`

| | |
|---|---|
| Reads | `risk.ListCases`, `connector.GetHealth` with `wallet.connector.view` |
| Shows | Lists with version, time of the last update and number of entries; run after the last update with its progress and result; remembered false matches that end soon; cases of the kind `screening` |
| Columns | Person masked, list, class of the match, cause, deadline |
| Actions | Opens OP-86, where `MatchTable` compares person and entry |

### OP-91 Reports of suspicion

`/risk/suspicion`, `/risk/suspicion/:id` · Record · `wallet.risk.aml`

| | |
|---|---|
| Reads | `risk.ListSuspicionReports`, `risk.GetSuspicionReport`, `report.GetSubmission` with `wallet.report.suspicious` |
| Shows | Deadline by law first; persons, movements, grounds and reasoning in the form of the authority; way of the report: prepared, approved, sent, receipt; the chosen way for further payments: go on, hold each, restrict |
| Actions | "Prepare for sending" `report.PrepareSuspiciousReport` (`S1`) with `wallet.report.suspicious`; "Approve" `risk.ApproveSuspicionReport` (`S2`) |
| Rules | The page is not in the navigation of persons without the right. Every opening is recorded and listed for the auditor. Printing and copying carry the staff number |

### OP-92 Links of staff

`/risk/staff-links` · List · `wallet.risk.insider`

| | |
|---|---|
| Reads | `risk.ListStaffLinks`, `risk.ListCases` |
| Columns | Staff number, declared by the person or found, kind of relation, number of parties, since |
| Actions | "Enter", "End" `risk.PutStaffLink` (`S2`) |
| Rules | Names appear only after opening one row with a reason. A search over the parties of staff is not possible here |

### OP-93 Fraud reports, warnings and notices

`/risk/fraud`, `/risk/fraud/notices` · Overview · `wallet.trust.view`

| | |
|---|---|
| Reads | `trust.ListReports`, `trust.GetReport`, `trust.GetWarningReport` |
| Shows | Reports by kind and day, amount kept in time and amount that was gone; time from the payment to the report; warnings by week: shown, stopped, went on, and later reported; notices with their text |
| Actions | "Publish a notice" `trust.PublishFraudNotice` (`S2`), "Over" `trust.EndFraudNotice` (`S1`) with `wallet.trust.notice`; "Report for a caller" `trust.ReportFor` (`S1`) with `wallet.trust.report` |
| Rules | A new notice shows its preview on the first page of the app and on USSD, in every language, before it can be signed. It never describes the fraud in a way that teaches it |
