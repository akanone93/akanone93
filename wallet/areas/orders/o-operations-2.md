@w /home/user/wt/w3-05
# ORDER: operations: Audit log; Customer view; Actions on a customer; Queues: items, claims, hand-over; Queues: order, deadlines, decisions, statistics (W3-05.8, W3-05.3, W3-05.4, W3-05.5, W3-05.6). Side A
Worktree /home/user/wt/w3-05, branch work/w3-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/operations*.proto, wallet/backend/modules/operations, wallet/backend/fakes/operations-fake, registers and samples of this module, migrations 0280 to 0289, wallet/docs/modules/operations.md (status, "Decisions taken here"), wallet/notes/w3-05.md.
DO all, one commit each:
1. Audit log (OPS-070..078).
2. Customer view (OPS-013..016, OPS-019, OPS-020).
3. Actions on a customer (OPS-030..036).
4. Queues: items, claims, hand-over (OPS-040..044).
5. Queues: order, deadlines, decisions, statistics (OPS-045..051).
HALF-FINISHED: declarations, search, `Put`, `Withdraw`, `ClaimItem` and `TakeNext` are committed; read the note first. Rows with `WIP` are built: only complete them. The audit log comes first, because every other step writes into it: append only, chained, the role of the module can neither change nor remove an entry, and an operation whose entry cannot be written does not happen.
FIRST, own commit: a repeated search key with other content is refused (`WLT-0007`); a refused claim writes `ops.accessRefused`; `WLT-2510` names the role.
Other modules are reached only through traits of this module; the tests have own implementations. LAST, own commit: `suite::run` against the real module.
ATTACK in the tests: an entry of the audit log changed, removed, inserted or read without the right; a view without a reason or after the hourly limit; staff opens the own record, that of a relative or a protected one; an action with a permission that was taken away in between; the maker approves; two persons decide one item at the same moment; a decision after the claim ended; an item handed to somebody without the right; a source that does not answer shown as settled; a masked value guessed through errors or counts.
@note wallet/docs/module-howto.md
@note wallet/notes/w3-05.md
@api wallet/backend/modules/operations
@pack modules/operations.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,3.1,3.2,3.3,3.4,4 --req OPS-070..078,OPS-013..016,OPS-019,OPS-020,OPS-030..036,OPS-040..044,OPS-045..051 --ops ops.ListAudit,ops.VerifyAudit,ops.OpenCustomer,ops.CloseCustomer,ops.GetCustomerSection,ops.RevealValue,ops.ListViews,ops.PrepareAction,ops.RejectAction,ops.ApproveAction,ops.ListQueue,ops.GetItem,ops.ClaimItem,ops.ReleaseItem,ops.HandOverItem,ops.EscalateItem,ops.CommentItem,ops.LinkItems,ops.ReturnItem,ops.GetQueueStats,ops.TakeNext,ops.DecideItem,ops.ApproveDecision
