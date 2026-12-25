@w /home/user/wt/w3-06
# ORDER: support: Disputes: opening, evidence, protection; Disputes: other side, decision, result; Disputes opened by the system (W7-03.3, W7-03.4, W7-03.5). Side A
Worktree /home/user/wt/w3-06, branch work/w3-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/support*.proto, wallet/backend/modules/support, wallet/backend/fakes/support-fake, registers and samples of this module, migrations 0277 to 0279 (0270 to 0276 may still be changed where a rule stands in them), wallet/docs/modules/support.md (status, "Decisions taken here"), wallet/notes/w3-06.md.
DO all, one commit each:
1. Disputes: opening, evidence, protection (SUP-060..065, SUP-091, SUP-092).
2. Disputes: other side, decision, result (SUP-066..070).
3. Disputes opened by the system (SUP-071..075).
0. First, own commit, faults of the review, each with a test that goes red without the correction: a) a refused handling by an excluded person (SUP-049) is recorded in the database in its own transaction, not only alerted; b) the kept answers of keys (`support.request`) hold words of a case: what they hold goes when the case or conversation is deleted, and a repeat after that has still no second effect; c) `support.reopen` stands in the database as the window that the settings gave when the complaint was answered, not only as 90 days.
4. What remains of the general rows, as far as this module can: SUP-083 to SUP-090; a row that needs an operation or a caller that the interface does not have stays SPEC and is a question.
Everything but disputes is built and green: read the note first, use the steps, dates, files and compensation of complaints, do not build them again.
A result of a dispute is carried out only by the owner of the money, asked through a port: this module never books, an unknown answer is neither paid nor refused, a repeat never pays twice. A provisional credit needs the persons that the document names. The database enforces dates, states, persons and that one movement has one open dispute.
Functions of the program without an operation (`assigned`, `compensate` and others) get no caller and no right here: named as a question.
Built operations pass `suite::run`. The tests of the module take three minutes: keep each new one short and share the setup.
ATTACK in the tests: a dispute about the movement of another person or one already disputed, also at the same moment; evidence of the other side read by a person who may not; a decision by somebody who prepared it, is concerned or decided before; an appeal after its time or a second time; a result carried out twice, for more than the movement, or after a crash half-way; an event from another module that is repeated, late or names an unknown movement; a date moved later as the module's own role; a legal right refused because of the number of cases.
@note wallet/docs/module-howto.md
@note wallet/notes/w3-06.md
@pack modules/support.md --sec 2.6,3.3,4,7,8,9,10,15 --req SUP-049,SUP-060..065,SUP-091,SUP-092,SUP-066..070,SUP-071..075,SUP-083..090 --ops support.WatchNotice,support.GetDispute,support.OpenDispute,support.WithdrawDispute,support.EndNotice,support.AppealDispute,support.AnswerDispute,support.DecideDispute
