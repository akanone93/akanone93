@w /home/user/wt/w7-02
# ORDER: trust: Reports of fraud: opening and first steps; Reports of fraud: money kept at the receiver, end; Abuse, privacy and faults (W7-02.7, W7-02.8, W7-02.10). Side A
Worktree /home/user/wt/w7-02, branch work/w7-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/trust*.proto, wallet/backend/modules/trust, wallet/backend/fakes/trust-fake, registers and samples of this module, migrations 0294 to 0296, wallet/docs/modules/trust.md (status, "Decisions taken here"), wallet/notes/w7-02.md.
DO all, one commit each:
1. Reports of fraud: opening and first steps (TRS-050..055, TRS-059, TRS-060).
2. Reports of fraud: money kept at the receiver, end (TRS-056..058, TRS-061).
3. Abuse, privacy and faults (TRS-080..085).
Everything but this is built and green; read the note first and use what is there (once, keys, ports, sweep, claim of steps, stage of the suite).
4. Own commit, last: `suite::run` against the real module for EVERY operation that is built, not only the first 8; what a sample has as fixed ID or time is staged by a statement, as wallet/backend/modules/support/tests/server/interface.rs does it. Worlds are made ahead beside the test with `kit_jobs::Tasks` as there; the test stays below 120 s. A finding that shows a fault is repaired, not listed.
Pages are the app's; a row that only a page can fulfil stays SPEC, and the note says so. What other modules answer comes through the ports; an absent answer is never a yes. Money is never moved, kept or returned here: `risk`, `movement`, `support` and `cards` are asked, each once, with a key that a repeat uses again.
In the database: one case and one dispute for each lost payment, also when the report comes twice, at the same moment, or from two persons of a company; an amount is kept only with every condition of 4.6, never more than the reported payment, with an end; after two false reports in 12 months a report keeps nothing; the steps "at once" are saved with the report and repeated, what was never tried first.
The receiver never learns who reported, in no answer, event, error, log or time. What the person wrote is personal data: sealed, never in a log, error or event.
Staff report for a caller only after `support` has proved the caller; staff never for themselves or a relative (ask the port).
ATTACK in the tests: a report on a payment of somebody else, of the future, already returned or already reported; the same report twice and at the same moment; a report that keeps the money of an honest receiver, more than the payment, longer than the end, or again after a false report; a receiver who asks who it was; a withdrawal by another person or after the decision; joined cases with one and the same reporter counted twice; staff without proof of the caller; reading the report of another person; every part silent; a crash between saving and asking; closing with an open report; each service level.
@note wallet/docs/module-howto.md
@note wallet/notes/w7-02.md
@pack modules/trust.md --sec 2.5,3.3,4.5,4.6,6,7,8,9,17 --req TRS-050..055,TRS-059,TRS-060,TRS-056..058,TRS-061,TRS-080..085 --ops trust.ReportFraud,trust.AddToReport,trust.WithdrawReport,trust.GetReport,trust.ListReports,trust.ReportFor,trust.ListObligations,trust.CloseAll
