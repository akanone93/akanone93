@w /home/user/wt/w3-06
# ORDER: support: Complaints: receiving, dates, answers; Complaints: reopening, compensation, causes (W7-03.1, W7-03.2). Side A
Worktree /home/user/wt/w3-06, branch work/w3-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/support*.proto, wallet/backend/modules/support, wallet/backend/fakes/support-fake, registers and samples of this module, migrations 0274 to 0276, wallet/docs/modules/support.md (status, "Decisions taken here"), wallet/notes/w3-06.md.
DO all, one commit each:
1. Complaints: receiving, dates, answers (SUP-040..046).
2. Complaints: reopening, compensation, causes (SUP-047..051).
3. What of the general rows belongs to complaints (SUP-084, SUP-085, SUP-086, SUP-087, SUP-090); a row whose other half is disputes stays SPEC and the note says so.
The interface of the whole module, conversations, calls and notices are built and green: read the note first, do not build them again. Disputes are the next order: refused, no tables for them, but steps, evidence, files and deadlines are built so that a dispute can use them.
Dates are counted in business days of the calendar of the country, from the settings; without a calendar a date is refused, never guessed. The clock of a complaint never stops and no write can move a date later; the database enforces it. The steps of a case are only added.
Compensation is asked from the owner of the money through a port and never booked here; it needs the persons that the document names; an unknown answer is neither paid nor refused, and a repeat never pays twice.
What the document leaves open about access is refused and named as a question.
Built operations pass `suite::run`.
ATTACK in the tests: a complaint of another person read, withdrawn or reopened; a date moved later, also as the module's own role; a holiday, a weekend and a change of the year in between; an answer by staff who decided the case before or are concerned; a reopening after its time or a second time; compensation above the limit, twice, or with one person; a legal right refused because of the number of cases; a file or note with a secret; a hold or an open case during deletion.
@note wallet/docs/module-howto.md
@note wallet/notes/w3-06.md
@pack modules/support.md --sec 2.5,3.2,4,7,8,9,10 --req SUP-040..046,SUP-047..051,SUP-084..087,SUP-090 --ops support.OpenComplaint,support.WithdrawComplaint,support.GetComplaint,support.OpenComplaintFor,support.RegisterComplaint,support.AnswerComplaint,support.Escalate,support.ReopenComplaint,support.ListOwnCases,support.RecordRootCause
