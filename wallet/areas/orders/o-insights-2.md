@w /home/user/wt/w7-01
# ORDER: insights: Recurring payments and forecast; Score, summary and tips; Operation and the plugin `insights` (W7-01.4, W7-01.5, W7-01.6). Side A
Worktree /home/user/wt/w7-01, branch work/w7-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/insights*.proto, wallet/backend/modules/insights, wallet/backend/fakes/insights-fake, registers and samples of this module, migrations 0305 to 0309, wallet/docs/modules/insights.md (status, "Decisions taken here"), wallet/notes/w7-01.md.
DO all, one commit each:
1. Recurring payments and forecast (INS-040..046).
2. Score, summary and tips (INS-050..062).
3. Operation and the plugin `insights` (INS-070..072).
0. First, a fix: the queries of sums and of the export cut silently at 100 000 and 500 000 rows (`month_sums.sql`, `spent.sql`, `export.sql`). A wrong sum is never shown: read one row more than allowed and refuse, or read in pages; with a test. The bounds of rows are named once.
Interface, consent, categories, views and budgets exist (note below). Fill the operations that answer `FeatureDisabled`; the list of later operations is empty at the end. The plugin and its pages are not yours.
Then: one joined test over a simulated year of entries (W7-01.7) below 20 s: recurring payments found, forecast with the example of §4 to the cent, sums equal to the entries, everything gone after the consent ends.
No floating point: means, spread and band in integer minor units with the rounding that the document states; the square root is an integer one. Every sum is checked against overflow.
The bureau is asked only with its own consent, counted against `insight.scorePerMonth` BEFORE the call by the database; no answer is WLT-2357 and never an invented score; the score itself is never stored longer than the document says and never logged. No score for a minor.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Personal data only as vault references, masked values and keyed hashes, as section 2 says; never in a log, error, Debug or event. Work fast: a whole part (SQL, code, tests) before its first run; no exploring beyond this file.
ATTACK in the tests: two score views at once with one left, a bureau that answers for another person, late or never; a forecast while the consent ends; entries that overflow; a recurring payment of another person; a source of upcoming items that is silent, slow or gives items of others; a recalculation by staff without the right or for a person without consent, and twice at once.
@note wallet/notes/w7-01.md
@pack modules/insights.md --sec 2.2,2.3,3.1,3.2,4,6,7,8,9,10,14 --req INS-040..046,INS-050..062,INS-070..072 --ops insight.ListRecurring,insight.SetRecurring,insight.GetForecast,insight.GetCreditScore,insight.GetYearSummary,insight.Recalculate
