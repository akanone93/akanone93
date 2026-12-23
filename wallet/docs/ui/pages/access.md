# Pages: Access of Staff

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [staff](../../modules/staff.md). Sign-in, own profile and open changes are in [own work](own-work.md).

### OP-135 Staff

`/access/people` · List · `wallet.staff.view`

| | |
|---|---|
| Reads | `staff.ListPeople` |
| Filters | State, unit, group, role, "one key only", "right not used for 60 days", "leaves within 30 days" |
| Columns | Name, staff number, unit, group, state, keys, roles, last use |
| Actions | Opens OP-136; "Invite" OP-137 with `wallet.staff.administer`; proposals of the directory as a list to accept or discard |

### OP-136 Member of staff

`/access/people/:id` · Record · `wallet.staff.view`

| | |
|---|---|
| Reads | `staff.GetPerson`, `staff.ListSessions` |
| Shows | State; keys with model, place and day of registration; assignments with scope and end on a line in time; rights as sentences ("may prepare adjustments up to the step"); conflicts; sessions; changes of the last twelve months |
| Actions | "Suspend at once" `staff.SuspendPerson` (`S0`), "End" `staff.EndPerson` (`S0`); "Resume" `staff.ResumePerson` (`S2`); "Give a role" `staff.AssignRole` (`S4`) with `wallet.staff.rights`; "Take a role away" `staff.EndAssignment` (`S0`); "Add a key" `staff.AddKey` (`S2`): the person signs with an active key, the administrator approves; "End a key" `staff.EndKey` (`S0`) |
| Rules | "Suspend at once" is the first action and needs no second person. Giving a role shows which rights are new, which conflict, and when the role ends by itself |

### OP-137 Invite

`/access/invite` · Steps · `wallet.staff.administer`

| | |
|---|---|
| Reads | `staff.ListRoles` |
| Steps | Person from the directory; unit and group; roles with end; signatures `staff.InvitePerson` (`S2`); meeting in person: document compared, two keys registered, first sign-in; `staff.ActivatePerson` (`S2`) |
| Rules | The invitation contains no link that gives access. The meeting is confirmed by an administrator, not by the new person |

### OP-138 Roles and rights

`/access/roles`, `/access/roles/:code` · Record · `wallet.staff.view`

| | |
|---|---|
| Reads | `staff.ListRoles` |
| Shows | Roles with number of holders; a grid of roles and areas with "reads", "prepares", "signs", "stops"; pairs that never meet; rights that nobody used for 90 days; actions that only one person could sign |
| Actions | "New role", "Change" `staff.PutRole` (`S4`) with `wallet.staff.rights` |
| Rules | The grid is made from the signed list that the parts use, not from the draft. "Only one person could sign" is a warning, because the work stops when this person is ill |

### OP-139 Review of rights

`/access/review` · List · `wallet.staff.review`

| | |
|---|---|
| Reads | `staff.ListReviews` |
| Columns | Person, right in words, last use, given by, ends at, decision |
| Actions | "Still needed", "Take away" `staff.DecideReview` |
| Rules | Rights that were not used stand first and are marked with "Take away" as the proposal. There is no "Confirm all" |

### OP-140 Emergency access

`/access/emergency`, `/access/emergency/:id` · Record · every signed-in person

| | |
|---|---|
| Reads | `staff.ListEmergencies` |
| Shows | Running access with procedure, person, cell, time left as a ring; record of each step while it happens; open checks; earlier ones |
| Actions | "Ask" `staff.RequestEmergency` (`S3`) with `wallet.staff.emergency_request`: one procedure of the list, reason, time; "Approve" `staff.ApproveEmergency` (`S3`) with `wallet.staff.emergency_approve`; "Check afterwards" `staff.CheckEmergency` (`S2`) |
| Rules | While an access runs, a bar on every page of all administrators says who has it and why |

### OP-141 Tools

`/access/tools` · List · `wallet.staff.clients`

| | |
|---|---|
| Reads | `staff.ListClients` |
| Columns | Name, purpose, address, groups that may sign in, last use, state |
| Actions | "Enter", "Change" `staff.PutClient` (`S4`), "End" `staff.PutClient` (`S2`) |
| Rules | The page says that a tool learns only who somebody is, never a right of the wallet system |
