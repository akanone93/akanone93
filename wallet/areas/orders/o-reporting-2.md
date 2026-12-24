@w /home/user/wt/w7-05
# ORDER: reporting: Definitions and data sets; Correctness; Runs, files and rights; Returns to authorities (W7-05.1, W7-05.2, W7-05.3, W7-05.4). Side A
Worktree /home/user/wt/w7-05, branch work/w7-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/reporting*.proto, wallet/backend/modules/reporting, wallet/backend/fakes/reporting-fake, registers and samples of this module, migrations 0310 to 0319, wallet/docs/modules/reporting.md (status, "Decisions taken here"), wallet/notes/w7-05.md.
DO all, one commit each:
1. Definitions and data sets (RPT-001..009).
2. Correctness (RPT-010..014).
3. Runs, files and rights (RPT-020..028).
4. Returns to authorities (RPT-030..036, RPT-059).
HALF-FINISHED: interface, registers, samples, fake, the check of definitions, the read model and the database rules of runs and returns are committed. The note names what is missing: build it in its order, all of it: the operations themselves first, so that `suite::run` runs against the real module. `registers/settings/risk.json` is not yours. Then: Module and fake pass the suite, `suite::run` also runs against the real module, operations of later steps answer `FeatureDisabled`. Data of other modules arrives by their events and through traits of this module; nothing leaves to a real authority. No country in the code: formats and dates of returns are data of the configuration.
ATTACK in the tests: a report without a source shown as complete or as zero; the same event counted twice or in the wrong order; a figure changed after the approval or after sending; the maker approves; a return sent twice or after a stop; a file fetched by somebody without the right or by its ID; personal data in a report that does not declare it; a definition that reads what it may not or never ends; two reports of the same day that differ.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/reporting.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,4 --req RPT-001..009,RPT-010..014,RPT-020..028,RPT-030..036,RPT-059 --ops report.ListReports,report.RequestReport,report.CancelReport,report.GetReport,report.DownloadReport,report.ListObligations,report.GetSubmission,report.PrepareSubmission,report.ApproveSubmission,report.SubmitReport
@note wallet/notes/w7-05.md
@api wallet/backend/modules/reporting
