@w /home/user/wt/w3-05
# ORDER: operations: Access and rights of the request; Search; Customer view; Actions on a customer; Queues: items, claims, hand-over; Queues: order, deadlines, decisions, statistics (W3-05.1, W3-05.2, W3-05.3, W3-05.4, W3-05.5, W3-05.6). Side A
Worktree /home/user/wt/w3-05, branch work/w3-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/operations*.proto, wallet/backend/modules/operations, wallet/backend/fakes/operations-fake, registers and samples of this module, migrations 0280 to 0289, wallet/docs/modules/operations.md (status, "Decisions taken here"), wallet/notes/w3-05.md.
DO all, one commit each:
1. Access and rights of the request (OPS-001..006).
2. Search (OPS-010..012, OPS-017, OPS-018).
3. Customer view (OPS-013..016, OPS-019, OPS-020).
4. Actions on a customer (OPS-030..036).
5. Queues: items, claims, hand-over (OPS-040..044).
6. Queues: order, deadlines, decisions, statistics (OPS-045..051).
This module has no interface yet: first commit = the declarations in wallet/proto from the module document, registers, samples, then `python3 ../scripts/orders/new-module.py operations 280`; module and fake pass the suite, `suite::run` also runs against the real module, operations of later steps answer `FeatureDisabled`. Other modules are reached only through traits of this module; the tests have own implementations.
ATTACK in the tests: staff searches without a reason or a right, or pages through all customers; a masked value guessed through search, counts or errors; staff opens or changes the own account or that of a relative; a claim taken over by two at once; a decision after the claim ended; the maker approves; a queue item whose source does not answer shown as settled; more views in an hour than allowed.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/operations.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,3.1,3.2,3.3,3.4,4 --req OPS-001..006,OPS-010..012,OPS-017,OPS-018,OPS-013..016,OPS-019,OPS-020,OPS-030..036,OPS-040..044,OPS-045..051 --ops ops.SearchCustomers,ops.DeclareStaffLink,ops.OpenCustomer,ops.CloseCustomer,ops.GetCustomerSection,ops.RevealValue,ops.ListViews,ops.PrepareAction,ops.RejectAction,ops.ApproveAction,ops.ListQueue,ops.GetItem,ops.ClaimItem,ops.ReleaseItem,ops.HandOverItem,ops.EscalateItem,ops.CommentItem,ops.LinkItems,ops.ReturnItem,ops.GetQueueStats,ops.TakeNext,ops.DecideItem,ops.ApproveDecision
