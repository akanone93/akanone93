@w /home/user/wt/w7-05
# ORDER: reporting: Reports of suspicion; General ledger, figures and warehouse (W7-05.5, W7-05.6). Side A
Worktree /home/user/wt/w7-05, branch work/w7-05, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/reporting*.proto, wallet/backend/modules/reporting, wallet/backend/fakes/reporting-fake, registers and samples of this module, migrations 0310 to 0319, wallet/docs/modules/reporting.md (status, "Decisions taken here"), wallet/notes/w7-05.md.
DO all, one commit each:
1. Reports of suspicion (RPT-040..042).
2. General ledger, figures and warehouse (RPT-050..058).
HALF-FINISHED: definitions, runs, files, rights and returns are built; read the note first. FIRST, own commit: the job runner (`work`, `expire`, `schedule`, `obligations`, `resend`, `fill`, `compare`) as one function that a program calls, safe with two instances at once; the notice of RPT-028 repeated after a fault; `report.retention` read (RPT-036). No library for `xlsx` or `pdf` is approved: both stay refused.
A report of suspicion is the most secret thing here: only the persons that the document names learn that it exists.
ATTACK in the tests: somebody without the right learns of a report of suspicion by its number, a count, an error, the time of an answer, the audit log, an export or a message to the customer; the person concerned is staff; a report sent twice or changed after signing; a posting to the general ledger twice, in another period, with sums that do not balance, or left out without anybody noticing; an export to the warehouse with personal data or for another institution; figures of so few persons that they name one.
@note wallet/docs/module-howto.md
@note wallet/notes/w7-05.md
@api wallet/backend/modules/reporting
@pack modules/reporting.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,4 --req RPT-040..042,RPT-050..058 --ops report.PrepareSuspiciousReport,report.RepeatDelivery,report.ListDeliveries,report.GetFigures
