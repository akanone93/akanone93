@w /home/user/wt/w6-05
# ORDER: marketplace: Offers; Points and coupons (W6-05.8, W6-05.9). Side A
Worktree /home/user/wt/w6-05, branch work/w6-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/marketplace*.proto, wallet/backend/modules/marketplace, wallet/backend/fakes/marketplace-fake, registers and samples of this module, migrations 0336 and 0337, wallet/docs/modules/marketplace.md (status, "Decisions taken here"), wallet/notes/w6-05.md.
DO all, one commit each:
1. Offers (MKT-070..076).
2. Points and coupons (MKT-080..093).
The interface and 40 requirements exist (note below); fill the operations of these parts that answer `FeatureDisabled` now, and the coupons that are refused with `WLT-2221`. Referrals, `market.RotateKey`, closing and the partner pages belong to the next order: leave them.
Money of a grant, a coupon or points moves only through `movement` with a key of its own; the budget of an offer is reserved in the database before a movement is asked for and freed only by its known end. An offer can never pay beyond its budget or twice for one event, also with many events at once. A balance of points is the sum of its lots, never negative, held by the database.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key (pattern: wallet/backend/modules/marketplace/src/once.rs) and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Names, free text, addresses, account numbers are personal data: vault references, masked values and keyed hashes only, as section 2 says; never in a log, error, Debug or event.
Work fast: write a whole part (SQL, code, tests) before its first run; no exploring beyond this file and the named patterns.
Take the operations out of the list `LATER` of tests/server/interface.rs as they are built.
ATTACK in the tests: the last money of a budget asked for by many at once, one event delivered twice, points redeemed twice at the same moment or beyond the balance or after their end, a coupon used by another person, twice, or for another partner, an offer changed by one member of staff alone or raised after its approval, a movement whose answer never comes, a partner who sees who used an offer, a person without marketing consent, the module role writing a budget, a lot or a grant past the guards.
@note wallet/notes/w6-05.md
@pack modules/marketplace.md --sec 2.6,2.7,2.8,3.5,4,5.8,6,7,8,9,10,14 --req MKT-070..076,MKT-080..093 --ops market.ListOffers,market.PutOffer,market.PauseOffer,market.ListAllOffers,market.GetOfferReport,market.GetPoints,market.RedeemPoints
