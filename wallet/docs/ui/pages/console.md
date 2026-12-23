# Pages: Safety Console

The console is not a part of the operations portal. It has its own address, its own sign-in, its own frame and its own copy of the kit ([extensions](../portal-ui-extensions.md) §5 and §17.6), and it works while the cell and its portals are down. Rules behind the pages: [watch](../../modules/watch.md), [guard](../../modules/guard.md), [recovery](../../recovery.md).

Who gets in (`SAF-066`):

| Person | Pages |
|---|---|
| Group `safety` | All |
| Group `guard` | SC-04, SC-10, SC-11 |
| Staff of the cell with a right that approves an action of the classes `S3` or `S4` | SC-04, with the changes that this person may sign |

The navigation shows only the pages that the person may open.

What differs from the common behaviour in [operations portal](../operations-portal.md):

- Every value comes from the watch and its archive, or from the guard. If one of them does not answer, its field says so; nothing is taken from the cell instead.
- Persons appear only as IDs. The console holds no name, phone number or picture (`SAF-063`).
- "Stop something" stands at the same place on every page, also on a phone.
- There is no find box, no message of the kind "please sign soon", and no way to come here by a link.

### SC-01 Now

`/` · Safety · `wallet.watch.view`

| | |
|---|---|
| Reads | `watch.GetState`, `watch.ListFindings`, `guard.GetState` |
| Shows | Service level as `LevelScale` with since when and why; one sentence: "Everything proven up to 14:32:05"; findings that are open, highest first; active stops; exits against their caps; delay of each source as `MinuteStrip`; state of the second place; known weaknesses of the cell |
| Actions | "Stop something" SC-02; "Narrower level" `watch.Stop` (`S0`); "Wider level" `watch.ProposeLift` (`S3`, `S4` up to `normal` after a confirmed finding) |
| Rules | A calm page is dark and nearly empty. Light appears only for "proven", colour only for a finding |
| Phone | Level, findings, stop button; the rest below |

### SC-02 Stop

`/stop` · Safety · `wallet.watch.stop`

| | |
|---|---|
| Reads | `watch.GetState`, `watch.GetRecovery` |
| Shows | What can be stopped, from small to large: person, account, key, connector, exit, part, module, build, cell. For the choice: what stops, what goes on, how many payments are under way, who will be called. Below it the active stops with order number, time, confirmed by which parts and after how many milliseconds |
| Actions | "Stop" `watch.Stop` (`S0`) with a reason from a short list or an own text; "Prepare the lift" `watch.ProposeLift` (`S3`), "Sign the lift" `watch.SignLift` (`S3`) with `wallet.watch.lift` |
| Rules | At most two presses and the reason. No second person, no long text, no question "Are you sure". A stop of a person is marked with the own stop of the person, which staff lift only together with a check (`SAF-037`). A lift shows the finding that led to the stop and is not offered while `watch.liftWait` runs |
| Faults | A part that does not confirm is named with "Is being cut off at the network" and the time |

### SC-03 Findings

`/findings`, `/findings/:id` · Safety · `wallet.watch.view`

| | |
|---|---|
| Reads | `watch.ListFindings`, `watch.GetState` |
| Shows | List by severity and age. For one finding: a sentence that says what does not fit; evidence on one time line with the records of both sides as `TraceLanes`; part, instance, build, key; what software has already done; findings of the same instance; what the [breach analysis](../../breach-analysis.md) says this part could do |
| Decisions | "This is real", "This has an explanation": `watch.DecideFinding` (`S1`) with `wallet.watch.decide` and a reason; "Close" after the measures |
| Rules | An explanation names a record, not an opinion. Dismissing a finding of the highest severity needs `watch.ProposeLift`, because it ends a stop. "This is real" starts the damage report by itself |

### SC-04 Second look

`/changes`, `/changes/:id` · Change · every person who may sign one of the changes; `wallet.watch.second_look` for all of them

| | |
|---|---|
| Reads | `watch.ListChanges`, `watch.GetChange` |
| Shows | Changes that need a signature here, by the time they end. For one change: every field that changes with old and new value, computed in the console from the complete content; amounts written out in words as well; digest in groups; signatures given, with time and origin; evidence as a list of digests; what the watch knows itself: "No money ever went to this account", "Third request of this person this month"; for class `S4` the time left to object |
| Decisions | "Sign" `watch.SignChange` (`S1`), "Object" `watch.ObjectChange` (`S1`). A person of the group `safety` is offered only "Object" |
| Rules | The console shows no title, text or picture that a portal has made. The reason appears as its code; the text of the person who asks stays in the portal, because it can name a customer. Persons, accounts and files appear with the ID that the portal shows beside the name. If the old value of the content differs from the value that the watch knows, then the field is marked and signing is not offered |
| Phone | Reading and objecting are possible; signing needs the security key, on a phone as well |

### SC-05 Money

`/money`, `/money/:id` · Safety · `wallet.watch.view`

| | |
|---|---|
| Reads | `watch.ListMovements`, `watch.GetDay`, `guard.GetPermit` with `wallet.guard.view` |
| Shows | Movements by verdict per minute: proven as light, waiting as hatching, unproven amber, false red. Lists of the unproven and the false ones with the check that failed. The day: own sums of the watch, ledger and statements in three columns |
| Filters | Verdict, class, exit, amount range, time |
| Rules | One movement shows each check as a sentence with its evidence. The amount that would be lost if everything unproven were false stands at the top |

### SC-06 Evidence

`/evidence` · Safety · `wallet.watch.view`

| | |
|---|---|
| Reads | `watch.GetRoots`, `watch.VerifyRange` |
| Shows | Calendar of the roots: made, signed by the second place, checked by `wallet-verify`; chains that belong to one minute; one record with its way to the root |
| Actions | "Check this range" `watch.VerifyRange`; "Take along for an auditor": file with roots, signatures, public keys and the program that checks them |
| Rules | A missing signature of the second place is shown with its age from the first minute |

### SC-07 Damage report

`/reports`, `/reports/:id` · Safety · `wallet.watch.report`

| | |
|---|---|
| Reads | `watch.GetReport` |
| Shows | Progress while it is made. The result in the order of [recovery](../../recovery.md) §3: last minute that can be believed; what the taken part did, changed, read, signed and sent; movements by verdict with sums; persons concerned as a number and as a list of IDs; what remains safe and why; proposals: narrower level, stop, new keys, restore |
| Actions | "Make a report" `watch.StartReport` (`S1`) for a part, a time and a finding; "Hand over the persons concerned" gives the list to the page of data incidents by its number |
| Rules | Every sentence of the report has its evidence behind it. What cannot be known is written as "Cannot be known", with the reason |

### SC-08 Recovery

`/recovery` · Steps · `wallet.watch.view`

| | |
|---|---|
| Reads | `watch.GetRecovery`, `watch.GetReport` with `wallet.watch.report` |
| Steps | 1 Close · 2 Preserve · 3 New place · 4 New roots · 5 Restore · 6 Replay by proof · 7 Compare · 8 Open, each with responsible person, clock against its target, checks, evidence and approval `watch.ConfirmStep` (`S3`, `S4`) |
| Rules | A step can be confirmed only when its checks have passed; the page names what is missing. Replay shows applied, left out and waiting movements with sums, and the comparison with the own bookkeeping, which must be equal to the last unit. The text for customers at each step stands beside it |
| Phone | Reading and calling the responsible persons |

### SC-09 Drills

`/drills` · Safety · `wallet.watch.drill`

| | |
|---|---|
| Reads | `watch.ListDrills` |
| Shows | Plan of the year; for each drill what was tried, time to notice, time to stop, time to go on, each against its target, with the course over the last drills |
| Actions | "Plan", "Start" `watch.StartDrill` (`S2`) |
| Rules | A running drill is marked on every page of the console, so that nobody takes it for real or the reverse |

### SC-10 Guard policy

`/policy` · Change · `wallet.guard.view`

| | |
|---|---|
| Reads | `guard.GetPolicy` |
| Shows | Caps, waiting times and silences in force, each with its hard bound as `CapBar`; proposal with `Diff`; signatures; time from which it acts; new administrators of the guard while they wait; what the largest loss of the [breach analysis](../../breach-analysis.md) would be before and after |
| Actions | "Propose" `guard.ProposePolicy` (`S3`, `S4` if it loosens), "Sign" `guard.SignPolicy` (`S3`, `S4`), "Object" `guard.ObjectPolicy` with `wallet.guard.policy` |
| Rules | Only administrators of guard and PIN service can sign. A value outside its hard bound cannot be entered |

### SC-11 Exits

`/exits` · Safety · `wallet.guard.view`

| | |
|---|---|
| Reads | `guard.GetState`, `guard.ListRefusals`, `watch.GetState` |
| Shows | Each exit with its use in the last minute, hour and day against the cap; state of the cover; refusals by reason and time; worst case of the [breach analysis](../../breach-analysis.md) for this institution beside the traffic of today (`BRC-011`) |
| Actions | "Stop this exit" SC-02 |
| Rules | A refusal is not a fault of the guard. The page groups refusals of one cause into one line with their number and the parts that asked |

### SC-12 Sign-in

`/sign-in` · Sign-in · nobody signed in

| | |
|---|---|
| Reads | `watch.BeginSignIn`, `watch.FinishSignIn` |
| Shows | The hatched band with "Safety", name of the institution and environment, service level as the watch knows it, age of the own list of keys, one button "Sign in with your key" |
| Actions | "Sign in with your key" → the browser asks for the key with a check of the person → the page that was asked for, otherwise SC-01, for the group `guard` SC-10, for approvers of the cell SC-04. "Sign out" stands in the frame of every page: `watch.EndSession` |
| Rules | The page works while the cell, its staff module and its portal are stopped (`SAF-064`). Who may not open any page is refused here with the same sentence as a wrong key. A session of the operations portal does not count here, nor the reverse. The key is bound to this address, so that a page that imitates the console gets no answer that is good here. Nobody is sent to this page by a link: the address stands on a card at the place of work |
| Faults | "The key was not accepted" for every reason. If the copy of the list of keys is older than 24 h, then the page names its age, and the sign-in still works (`SAF-065`) |
| Phone | Same page. A managed phone with its authenticator counts as a key |
