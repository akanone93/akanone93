@w /home/user/wt/w7-01
# ORDER: insights: Consent and privacy; Categories; Views and budgets (W7-01.1, W7-01.2, W7-01.3). Side A
Worktree /home/user/wt/w7-01, branch work/w7-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/insights*.proto, wallet/backend/modules/insights, wallet/backend/fakes/insights-fake, registers and samples of this module, migrations 0300 to 0304, wallet/docs/modules/insights.md (status, "Decisions taken here"), wallet/notes/w7-01.md.
DO all, one commit each:
1. Consent and privacy (INS-001..007).
2. Categories (INS-010..017).
3. Views and budgets (INS-020..033).
0. First, own commit: the interface of the WHOLE module (sections 6 to 10) after wallet/docs/interfaces-howto.md: `insights.proto`, `insights_events.proto`, samples, `cases.json`, both crates with `python3 wallet/scripts/orders/new-module.py insights 0300`, fake green. The document alone says who calls and with which approval; what it does not settle is refused and named as a question.
Then parts 1 to 3 in the real module. Operations of the later order (recurring payments, forecast, score, year summary, recalculation) are refused with `FeatureDisabled` from one list and named in the note; the database holds only the tables of these parts.
Consent is asked for each request and for each step of the calculation, never remembered as a yes; no answer is a no. The deletion wins every race: a calculation that runs while the consent ends writes nothing afterwards, held by the database (a number of the consent that rises with each end). Nothing that this module moves is money: it reads entries through a port only.
The rules of categories are data of the country packs: no name of a shop, bank or country in code. Page rows (INS-002) are `WIP` only for the part the server gives; the page is not yours.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key (pattern: wallet/backend/modules/marketplace/src/once.rs) and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Names, free text, addresses, account numbers are personal data: vault references, masked values and keyed hashes only, as section 2 says; never in a log, error, Debug or event.
Work fast: write a whole part (SQL, code, tests) before its first run; no exploring beyond this file and the named patterns.
`suite::run` against the real module for the built operations, as wallet/backend/modules/marketplace/tests/server/interface.rs does it.
ATTACK in the tests: a person reads or changes results, budgets or categories of another; reading during the deletion; consent that ends in the middle of a run, a consent service that is silent; a deletion that stops at every step; entries delivered twice, late or out of order; a refund; a division whose parts do not add up or overflow; too many budgets at once; a CSV cell that begins a formula; a minor whose guardian withdrew; the module role writing results for a person without consent.
@note wallet/docs/interfaces-howto.md
@note wallet/docs/module-howto.md
@pack modules/insights.md --sec 1,2.1,2.2,2.3,3.1,3.2,4,6,7,8,9,10,13,14,15 --req INS-001..007,INS-010..017,INS-020..033 --ops insight.SetCategory,insight.GetQuality,insight.GetOverview,insight.GetSpending,insight.Export,insight.SetBudget,insight.DeleteBudget,insight.ListBudgets
