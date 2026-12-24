@w /home/user/wt/w3-05
# ORDER: operations: Adjustments; System pages, repeating and stopping; Emergency procedures and daily work; Exports, bulk actions and branch; Productivity (W3-05.7, W3-05.9, W3-05.10, W3-05.11, W3-05.12). Side A
Worktree /home/user/wt/w3-05, branch work/w3-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/operations*.proto, wallet/backend/modules/operations, wallet/backend/fakes/operations-fake, registers and samples of this module, migrations 0280 to 0289, wallet/docs/modules/operations.md (status, "Decisions taken here"), wallet/notes/w3-05.md.
DO all, one commit each:
1. Adjustments (OPS-060..069).
2. System pages, repeating and stopping (OPS-080..083).
3. Emergency procedures and daily work (OPS-090..094, QLT-044).
4. Exports, bulk actions and branch (OPS-100..106).
5. Productivity (OPS-110).
HALF-FINISHED: search, views, actions, queues and audit log are built; read the note first. FIRST, own commit: the bench for `suite::run` against the real module. Then a job that calls `sweep` and repeats actions (OPS-035), delivery of entries and of the head of the chain to the watch through a trait (OPS-071), entries of other modules (OPS-074), exports (OPS-076), a test of OPS-006 over all operations.
An adjustment moves money: only through the port to `movement`, with the approvals of its class, never by a direct booking. Other modules are reached only through traits of this module; the tests have own implementations.
ATTACK in the tests: an adjustment split into many small ones to stay below the limit of the second approval; maker, approver and receiver are one person or relatives; an adjustment approved for one amount and booked with another, or booked twice after a lost answer; a repeat or a stop from the system pages without the right; a bulk action with a line that the person may not touch, or changed after the approval; an export that is larger than allowed, or read by another person; a formula inside an exported table; an emergency procedure that stays open after its end.
@note wallet/docs/module-howto.md
@note wallet/notes/w3-05.md
@api wallet/backend/modules/operations
@pack modules/operations.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,3.1,3.2,3.3,3.4,4 --req OPS-060..069,OPS-080..083,OPS-090..094,OPS-100..106,OPS-110 --ops ops.ListAdjustments,ops.GetAdjustment,ops.PrepareAdjustment,ops.WithdrawAdjustment,ops.EnterAmount,ops.ApproveAdjustment,ops.RejectAdjustment,ops.GetSystemState,ops.RepeatJob,ops.StopJob,ops.SignChecklist,ops.WriteShiftNote,ops.AcknowledgeShiftNote,ops.PublishAnnouncement,ops.GetDay,ops.ConfirmPresence,ops.ListExports,ops.GetExport,ops.RequestExport,ops.DownloadExport,ops.ListBulk,ops.GetBulk,ops.PrepareBulk,ops.ApproveBulk,ops.ListFilters,ops.PutFilter,ops.EndFilter
