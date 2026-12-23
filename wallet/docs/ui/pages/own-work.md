# Pages: Own Work

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [operations](../../modules/operations.md), [staff](../../modules/staff.md).

### OP-01 Sign-in

`/sign-in` · Sign-in · nobody signed in

| | |
|---|---|
| Reads | `staff.BeginSignIn`, `staff.FinishSignIn`, `staff.RenewToken` |
| Shows | Name and environment of the institution, one button "Sign in with your key", service level if it is not `normal`, open maintenance notices. Nothing else: no field, no name of a person, no hint whether a person is known |
| Actions | "Sign in with your key" → the browser asks for the key with a check of the person → OP-02, or the page that was asked for |
| Rules | The browser makes the session key before the first request and cannot export it. The pass is renewed with this key while the person works; after `staff.idleLife` the page is locked and the key is asked again. "Lost your key?" opens a text: use the second key, or go to an administrator in person. It has no form and no telephone number of a help desk |
| Faults | "The key was not accepted" for every reason that `WLT-2751` covers; "This computer is not managed by the institution"; `staff` not reachable: "Sign-in is not possible at the moment. Stopping is possible in the safety console" |
| Phone | Same page. A managed phone with its authenticator counts as a key |

### OP-02 Today

`/` · Overview · every signed-in person

| | |
|---|---|
| Reads | `ops.GetDay`, `ops.GetQueueStats`, `ops.GetSystemState`, `staff.ListChanges`, `ledger.ListDays`, `ledger.GetProof`, `wallet.GetSafeguarding`, `settlement.ListPositions`, `report.GetFigures`, `config.GetInstitution` |
| Shows | The blocks of the table below, in this order, each only with its right. A person without any of these rights sees the queues, announcements and the checklist |
| Actions | Every block opens the page behind it. "Prove now" at the proof line starts `ledger.RunProof` (`S0`) for holders of `wallet.ledger.prove` |
| Rules | The line of light needs all parts proven and none older than its interval (`UIX-010`). A part that the person may not open still shows its state, without an amount |
| Faults | Each block fails alone, with "Not known, last value" and its time |
| Phone | Queues first, then the proof line, then the figures |

| Block | Content | Right | Opens |
|---|---|---|---|
| Announcement | Text; "Read" where it must be acknowledged | — | — |
| Proof line | Ledger, safeguarded money, networks, cards, float of agents | `wallet.ledger.view` | OP-44, OP-49, OP-47 |
| Business day | `DayRail` with opening, schedules, settlements, cut-offs, closing, maintenance | — | OP-44 |
| Waiting for me | Own claimed items with deadline; queues of the own skills with number and oldest item; changes that need a signature | — | OP-03, OP-05 |
| Figures | Payments per minute against the usual band, success rate, new customers, money held | `wallet.report.figures` | OP-32, OP-94 |
| Where the money went | `Waterfall` of customer money from yesterday to now | `wallet.ledger.view` | OP-41 |
| Disturbed | Connectors, billers and jobs that are not healthy, with age | `wallet.ops.system.view` | OP-120 |

### OP-03 Work

`/work`, `/work/:kind`, `/work/:kind/:item` · Workbench · `wallet.ops.queue.work` or `wallet.ops.queue.approve`

| | |
|---|---|
| Reads | `ops.ListQueue`, `ops.GetItem`, and for the open item the operations of its kind (table below) |
| Shows | Queue with filter by kind, state and "Mine", oldest first within one priority; case; surroundings with history, links and comments; decision dock |
| Actions | "Take the next one" `ops.TakeNext`; "Take this one" `ops.ClaimItem`; "Put back" `ops.ReleaseItem`; "Hand over" `ops.HandOverItem`; "Raise" `ops.EscalateItem`; "Comment" `ops.CommentItem`; "Link" `ops.LinkItems`; answers of the kind through `ops.DecideItem` (`S1`); second person: `ops.ApproveDecision` (`S2`) or "Send back" `ops.ReturnItem` |
| Rules | The answers can be used only after the item has been taken. An item of another person can be read, not decided. An item that the person may not have (`OPS-046`) is not in the list. After a decision the next item opens; "Undo" does not exist, because a signature cannot be taken back |
| Faults | Claim lost after `ops.claimIdleTimeout`: "This item went back to the queue after 30 min. The draft was kept". Decided by somebody else: the answer of `WLT-0006` with role and time |
| Phone | Queue and case are two pages. The dock stays at the lower edge |

What the case shows, for each kind of queue:

| Kind | Case, from top to bottom | Surroundings | Answers |
|---|---|---|---|
| `identity_review` | Reasons; pictures (`onboarding.OpenImage`); comparison of typed, read and official data; checks; duplicates found | Channel, phone, earlier attempts | Approve, refuse, ask again: `onboarding.DecideApplication` |
| `recovery_review` | Case of recovery, proofs with result, missing ones, reasons of `risk`; new phone, place | Security events of 90 days, last contact | Allow, refuse: `identity.DecideRecovery` |
| `held_movements` | Amount, payer, payee, time left; reasons in words; facts of the decision; name check; warning and its answer | Earlier payments to this payee, `LinkWheel`, protection of the customer | Release, reject, ask the customer: `risk.DecideCase`, `risk.RequestInformation` |
| `aml_alerts` | Pattern with period and sums; movements as a table and a calendar; explanation of the customer | Rating, relations, earlier cases | As [risk](../../modules/risk.md) §4.6 |
| `screening_hits` | `MatchTable` of person and list entry; list, version, kind of entry | Remembered false matches, payment concerned | False match, true match: `risk.DecideCase` |
| `unknown_movements` | Road of the money up to the open point; calls with time and answer; statement if it has arrived | Same connector: other open calls | Completed, failed, keep waiting: `movement.Resolve` |
| `reconciliation` | Three sides next to each other, difference in words, proposals of the rules | Same source and day | Match, correct, write off: `settlement.ResolveException` |
| `complaints` | Text of the customer, movement, steps so far, deadline by law | Earlier complaints, templates | Answer, reject, compensate: `support.AnswerComplaint` |
| `disputes` | Movement, answers of both sides, evidence, deadline of the network | Other disputes of both sides | Accept, reject, ask: `support.DecideDispute` |
| `loan_review` | All inputs of the decision, documents, reasons, exposure, history on one page (`LND-110`) | Income as seen by the bank, other loans | Offer, refuse, ask: `lending.DecideApplication` |
| `hardship` | Situation in the words of the customer, schedule now, options with their schedule | Contacts, arrears | Grant, refuse, ask: `lending.DecideHardship` |
| `agent_review` | Application, moved outlet or disputed hand-over with evidence | Visits, class, float | `agent.DecideApplication`, `agent.DecideOutletMove`, `agent.DecideHandOver` |
| `merchant_review` | Business, owners, name and category, site, risk of the category | Same owner elsewhere | `merchant.DecideApplication`, `merchant.ApproveName` |
| `partner_review` | Contract, data protection, addresses, checklist of the version | Health, complaints | `market.DecidePartner`, `market.ReviewVersion` |
| `privacy_requests` | Request, identity, parts by module, legal reasons to keep | Holds, open obligations | Run, refuse, ask: `consent.DecidePrivacyRequest` |
| `fraud_reports` | Report with steps, kept amounts, both sides, messages | Notices about the same fraud | Confirmed, not confirmed, false report, ask: `risk.DecideCase` |
| `migration_exceptions` | Two records side by side, sure and unsure attributes | Run and file | Link, keep separate, reject: `migration.DecideMatch` |

### OP-04 Queues of the team

`/work/team` · Overview · `wallet.ops.queue.manage`

| | |
|---|---|
| Reads | `ops.GetQueueStats`, `ops.ListQueue` |
| Shows | One row for each kind: waiting, taken, oldest, red and amber, time to decision against its goal as `BandChart`; people on shift with their skills and number of taken items, in the order of the alphabet |
| Actions | "Hand over" `ops.HandOverItem`; "Raise" `ops.EscalateItem`; skills of a person through the configuration kind `queues` (OP-109) |
| Rules | No ranking of persons and no figures of a person that others can see (`OPS-051`) |
| Phone | Cards for each kind |

### OP-05 Changes

`/changes` · List · every signed-in person

| | |
|---|---|
| Reads | `staff.ListChanges` |
| Filters | Waiting for me, prepared by me, waiting time runs, ended; module; class in words |
| Columns | Title made by the module, what is needed ("One more signature", "Second look in the safety console", "Acts on 23 Dec 14:00"), state, prepared at, ends at |
| Shows | Only changes that the person may sign, object to, or has prepared |
| Actions | Opening the change. No row has a button that signs (`STF-037`) |
| Rules | The person who prepared a change is named on its own page only, in the row of the signatures |

### OP-06 Change

`/changes/:id` · Change · the right that the class and the operation of the change ask for

| | |
|---|---|
| Reads | `staff.GetChange`, and the present value from the module that acts |
| Shows | Title, `NeedNote`, `StateTrack`; `Diff` of all values that change, computed in the page; fingerprint; `Impact` where the module has a trial; checks; `Quorum`; reason; documents |
| Actions | "Sign" and "Object" open the `SignSheet`: `staff.SignChange` (`S1`), `staff.ObjectChange` (`S1`); "Withdraw" `staff.WithdrawChange` (`S1`) for the person who prepared it |
| Rules | Order of the page is fixed: what, effect, proof, who, why. The reason of the requester stands last and is marked as their text. If the class is `S3` or `S4`, then the page says "One signature is given in the safety console" without a link |
| Faults | `WLT-2755` as text beside the button; `WLT-2756` closes the sheet; `WLT-2758` shows the time at which it acts |

### OP-07 Shift

`/shift` · Overview · `wallet.ops.daily`

| | |
|---|---|
| Reads | `ops.GetDay` |
| Shows | Checklists of the own roles with time due; notes of the shift before; announcements of the last 14 days |
| Actions | "Sign the checklist" `ops.SignChecklist` (`S1`); "Write a note" `ops.WriteShiftNote`; "Read" `ops.AcknowledgeShiftNote`; "Announce" `ops.PublishAnnouncement` for holders of `wallet.ops.announce` with roles, time and "must be acknowledged" |
| Rules | A point "not done" needs a reason. A note is searched for telephone, card and identity numbers while it is written; the server refuses it with `WLT-2516` |

### OP-08 Own profile

`/profile` · Editor · every signed-in person

| | |
|---|---|
| Reads | `staff.GetPerson`, `staff.ListSessions` |
| Shows | Keys with model, place of registration and last use; sessions with computer, place and time; roles with scope and end; last 20 own actions; own and relatives' records as declared; saved filters `ops.ListFilters` |
| Actions | "End this session" `staff.EndSession`; "Key lost" `staff.EndKey` (`S0`), with the note that a new one is added in person; "Declare a relation" `ops.DeclareStaffLink`; filters: "Rename" `ops.PutFilter`, "Remove" `ops.EndFilter`; display: language, row height, motion, single keys on or off |
| Rules | A role that ends within 30 days is marked. Name, e-mail and unit are changed by the directory of the institution, not here |

### OP-09 Wall

`/wall` · Wall · `wallet.staff.display`

| | |
|---|---|
| Reads | `ops.GetSystemState`, `ops.GetQueueStats`, `ops.GetDay`, `ledger.GetProof` |
| Shows | Proof line over the whole width; `DayRail`; payments per minute against the usual band and success of each way out; queues with number waiting and the oldest item; disturbed parts; service level; time and environment in large type |
| Actions | "Start on this screen" `staff.StartDisplay` (`S1`), then no action at all |
| Rules | No person, no single payment, no name of staff. The screen has a session of its own that can read these four operations only (`STF-007`). A value older than twice its interval is hatched and names its time |
| Phone | Not offered |
