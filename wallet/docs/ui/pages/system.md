# Pages: System, Connectors, Migration

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [operations](../../modules/operations.md) §5.7, [connectors](../../modules/connectors.md), [identity](../../modules/identity.md), [migration](../../modules/migration.md).

These pages show the system as it describes itself. The judgement of the watch stands in the safety console and is not repeated here, because a taken part could make both look good.

### OP-120 State

`/system` · Overview · `wallet.ops.system.view`

| | |
|---|---|
| Reads | `ops.GetSystemState`, `connector.GetHealth` |
| Shows | Parts of the cell in their zones, in the arrangement of the [architecture](../../architecture.md), each with its state and age; service level; time of answer and success of the main operations as `BandChart`; schedules of today on a `DayRail`; configuration snapshot of each part; capacity left |
| Actions | Opens OP-121, OP-124 or OP-110; "Announce maintenance" OP-114 |
| Rules | A value without a source is "Not known, last value 14:02" with a dashed line, never green (`OPS-082`). The page needs no other module than `operations` to open |
| Phone | Parts as a list, disturbed ones first |

### OP-121 Jobs and events

`/system/jobs` · List · `wallet.ops.system.view`

| | |
|---|---|
| Reads | `ops.GetSystemState` |
| Filters | Module, state, kind (schedule, job, event), age |
| Columns | What it does in words, module, attempts, last error code, next attempt, since when |
| Actions | "Try again" `ops.RepeatJob` (`S1`), "Stop" `ops.StopJob` (`S1`) with `wallet.ops.system.repeat` |
| Rules | The row says what does not happen while the job stands still. Several rows can be repeated at once; the result is shown for each |

### OP-122 State of the sign-in

`/system/sign-in` · Overview · `wallet.identity.monitor`

| | |
|---|---|
| Reads | `identity.GetMonitor`, `connector.GetHealth` |
| Shows | Sign-ins and confirmations by hour against the usual band; refusals by cause; limits reached; PIN service with its key devices; keys with the day of their next change; delivery time of codes |
| Rules | No person, phone or number is on the page |

### OP-123 Connectors

`/connectors` · List · `wallet.connector.view`

| | |
|---|---|
| Reads | `connector.ListConnectors`, `connector.GetHealth` |
| Filters | Type, state, use, "credential ends within 30 days" |
| Columns | Name, type, version, state with reason, `Spark` of success and time, open calls, slots used, end of the credential |
| Actions | Opens OP-124 |

### OP-124 Connector

`/connectors/:id` · Record · `wallet.connector.view`

| | |
|---|---|
| Reads | `connector.ListConnectors`, `connector.GetHealth`, `connector.ListReports`, `connector.ListCalls` |
| Shows | `MinuteStrip` of 24 h for each operation; breakers with their reason; which services of customers depend on it; registration at the guard: version, build, exit, address, signed when; credentials by name, fingerprint and end; words of the outside system beside the own codes; history |
| Actions | "Pause" `connector.Pause` (`S0`) with `wallet.connector.operate`; "Open again" `connector.Resume` (`S3`); "New credential" `connector.RotateCredential` (`S3`) with `wallet.connector.credential`; "Publish a notice" OP-78 |
| Rules | "Pause" says how many payments wait and what customers see. A credential is never on the page; it is made in the gate. "Open again" shows the last test call and its answer |

### OP-125 Calls

`/connectors/calls`, `/connectors/calls/:id` · List · `wallet.connector.view`

| | |
|---|---|
| Reads | `connector.ListCalls`, `connector.GetCall`, `connector.OpenMessage` with `wallet.connector.message` |
| Filters | Movement reference, network reference, connector, operation, class of the result, time |
| Columns | Time, connector, operation in words, class, attempts, duration, reference |
| Shows | On opening: attempts one below the other with time, answer class and signature of the gate; the masked message after a reason |
| Actions | "Hand the result over again" `connector.RepeatHandOver` (`S1`) |
| Rules | The message is shown as plain text with the masked places marked. It is recorded who has read it |

### OP-126 Files and open items

`/connectors/files`, `/connectors/items` · List · `wallet.connector.view`

| | |
|---|---|
| Reads | `connector.ListFiles`, `connector.GetFile`, `connector.ListOpenItems` |
| Shows | Files on a calendar of the day: expected, arrived, read, refused; open items by kind and age |
| Columns | File or item, connector, expected at, state, lines, fault in words |
| Actions | "Bring a file" `connector.AddFile` (`S1`) with `wallet.connector.operate`; "Decide" `connector.DecideOpenItem` (`S1`, `S2`) |
| Rules | A refused file shows the first ten faults with their line and offers the text for the sender |

### OP-127 Conformance

`/connectors/tests` · List · `wallet.connector.test`

| | |
|---|---|
| Reads | `connector.ListReports`, `connector.GetReport` |
| Columns | Connector, version, suite, passed, failed, when, by whom, used in `live` |
| Actions | "Run" `connector.StartConformance`, only in `test`; "Bring the report to live" `connector.ImportReport` |
| Rules | A failed case shows what was sent, what was expected and what came, side by side |

### OP-128 Migration runs

`/migration` · List · `wallet.migration.view`

| | |
|---|---|
| Reads | `migration.ListRuns` |
| Shows | Runs with use, environment, state, objects read, created, skipped, rejected, and the control sums of file and ledger |
| Columns | Name, use, environment, state, result, started, signatures |
| Actions | "New run" `migration.StartRun` (`S1`) with `wallet.migration.run`; opens OP-129; OP-130 to OP-133 stand beside it |

### OP-129 Migration run

`/migration/runs/:id` · Steps · `wallet.migration.view`

| | |
|---|---|
| Reads | `migration.GetRun`, `migration.GetErrorFile`, `migration.GetQualityReport` |
| Steps | Files with their digest `migration.UploadFile`; check `migration.CheckRun`; trial on a copy `migration.StartTrial` with the comparison old against new; signatures `migration.ApproveRun` (`S3`); run with progress and speed; comparison; opening balances `migration.SignOpeningBalances` (`S3`) with `wallet.migration.finance`; acceptance `migration.AcceptRun` (`S2`) |
| Actions | "Pause" `migration.PauseRun` (`S1`), "Continue" `migration.ResumeRun` (`S1`); "Go back" `migration.RollbackRun` (`S3`) with `wallet.migration.approve` |
| Rules | The totals of file, ledger and bank stand on one line; a difference of one cent stops the page at this step. "Go back" says until when it is possible and what remains |

### OP-130 Match proposals

`/migration/matches` · List · `wallet.migration.match`

| | |
|---|---|
| Reads | `migration.ListMatches` |
| Filters | State, sure or unsure, run |
| Columns | Two masked records, attributes that agree, attributes that do not, state |
| Actions | Opens the item of the queue `migration_exceptions` (OP-03); "Link by hand" `migration.LinkParty` (`S2`) |

### OP-131 Waves

`/migration/waves` · Overview · `wallet.migration.waves` or `wallet.migration.view`

| | |
|---|---|
| Reads | `migration.ListWaves`, `migration.GetWave` |
| Shows | Waves as steps with their share; for the open wave the watched figures as `BandChart` with the stop limit as a line; time left until the next one; customers switched, returned, not reached |
| Actions | "Stop the invitations" `migration.StopRollout` (`S0`) with `wallet.migration.stop`, always at the same place at the upper edge; "Plan" `migration.PlanWave` (`S2`); "Open the next wave" `migration.AdvanceWave` (`S3`); "Continue" `migration.ResumeRollout` (`S2`); one customer: `migration.StartSwitch` (`S1`), `migration.GoBack` (`S1`) with `wallet.migration.switch` |
| Rules | "Open the next wave" is disabled with the points of OP-132 that are missing |

### OP-132 Launch checklist

`/migration/launch` · List · `wallet.migration.view`

| | |
|---|---|
| Reads | `migration.GetLaunchList` |
| Filters | Area, role, wave, "missing", "mine" |
| Columns | Point, area, proof, role, needed from wave, signed by role and when |
| Actions | "Confirm with a proof" `migration.SignLaunchPoint` (`S1`) |
| Rules | A point without a stored proof cannot be confirmed. The page can be printed for the authority with all proofs as a list |

### OP-133 Leaving

`/migration/leaving` · Steps · `wallet.migration.leave`

| | |
|---|---|
| Reads | `migration.GetRun` |
| Steps | Written notice; full export `migration.StartFullExport` (`S3`) with counts, sums and digests; confirmation of the receiver; legal retention with its end for each kind of data; deletion `migration.ConfirmDeletion` (`S3`); certificate |
| Rules | Before the end of the legal retention the last step shows the date and cannot be used (`WLT-2613`) |
