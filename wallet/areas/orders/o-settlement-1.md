@w /home/user/wt/w4-01
# ORDER: settlement: Agreements and payout accounts; Building a batch; Decision: with and without people; Payout and its outcomes (W4-01.1, W4-01.2, W4-01.3, W4-01.4). Side A
Worktree /home/user/wt/w4-01, branch work/w4-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/settlement*.proto, wallet/backend/modules/settlement, wallet/backend/fakes/settlement-fake, registers and samples of this module, migrations 0170 to 0179, wallet/docs/modules/settlement.md (status, "Decisions taken here"), wallet/notes/w4-01.md.
DO all, one commit each:
1. Agreements and payout accounts (STL-001..004).
2. Building a batch (STL-010..017).
3. Decision: with and without people (STL-020, STL-021, STL-026, STL-028).
4. Payout and its outcomes (STL-022..025, STL-027, STL-029..031).
Start: skeleton with `python3 ../scripts/orders/new-module.py settlement 170`. The folder wallet/areas/drafts/settlement holds the interface in an OLDER form (paths as in the repository): copy it to its place and bring the declarations to the present form. Module and fake pass the suite; `suite::run` also runs against the real module; operations of later steps answer `FeatureDisabled`. Other modules are reached only through traits of this module; the tests have own implementations.
Money leaves only through the port to `movement`; this module books nothing itself.
ATTACK in the tests: the same payout twice, also after a stop at every step; an unknown outcome sent again; a payout account changed shortly before the payout or by one person alone; a batch changed after its approval; fees larger than the amount; a refund after the batch was built; two workers build the same batch; rounding that loses or creates a unit; currencies with 0, 2 and 3 decimals.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/settlement.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,3.1,3.2,3.3,3.4,4 --req STL-001..004,STL-010..017,STL-020,STL-021,STL-026,STL-028,STL-022..025,STL-027,STL-029..031 --ops settlement.SetPayoutAccount,settlement.EndPayoutAccount,settlement.ListBatches,settlement.GetBatch,settlement.ExportBatch,settlement.ApproveBatch,settlement.HoldBatch,settlement.PreparePayOutNow,settlement.PayOutNow
