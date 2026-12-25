@w /home/user/wt/w6-05
# ORDER: marketplace: interface of the module; Partners; Mini apps, review and rollout; Stopping (W6-05.1, W6-05.2, W6-05.3). Side A
Worktree /home/user/wt/w6-05, branch work/w6-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/marketplace*.proto, wallet/backend/modules/marketplace, wallet/backend/fakes/marketplace-fake, registers and samples of this module, migrations 0330 to 0339, wallet/docs/modules/marketplace.md (status, "Decisions taken here"), wallet/notes/w6-05.md.
DO all, one commit each:
1. The interface of the whole module by `wallet/docs/interfaces-howto.md`, then the skeleton with `python3 ../scripts/orders/new-module.py marketplace 330`. Module and fake pass the suite; `suite::run` also runs against the real module; operations of later steps answer `FeatureDisabled`.
2. Partners (MKT-001..006).
3. Mini apps, review and rollout (MKT-010..012, MKT-014..019).
4. Stopping (MKT-020..022).
Rows about pages of the app or the host get what this module has to refuse or to state; the page itself is not built, and the row stays WIP with that said in the note.
Other modules (`parties`, `merchants`, `business`, `consent`, `operations`, `movement`) are reached only through traits of this module; the tests have own implementations. This module moves no money and holds no customer data of its own: a partner sees `customer_no` only.
A partner is a stranger who may be hostile, and so is the code of its mini app.
ATTACK in the tests: a partner that reads or changes the records, versions, keys or test area of another; a version changed after its review, or whose digest is that of another version; the same person as submitter, reviewer and second reviewer; a review decided for an older version; an address list with a wildcard, an IP address, a port, user information, another scheme, mixed scripts or an upper-case twin; a mini app that is opened, asks for data or a payment after a stop, also at the same moment; a rollout made faster by changing the clock, the version or the share, or a customer who falls out of a larger share; a restart by one person or by the one who stopped; a suspended partner that applies again under the same organisation; a test key used for live data; a health report that a competitor uses to stop a mini app; figures below `market.stopMinCalls`.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/marketplace.md --sec 2.1,2.2,2.9,3.1,3.2,4,6,7,8,9,10 --req MKT-001..006,MKT-010..012,MKT-014..019,MKT-020..022
