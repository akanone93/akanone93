@w /home/user/wt/w6-04
# ORDER: business: Security, closing, owner (W6-04.14). Side A
Worktree /home/user/wt/w6-04, branch work/w6-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/business*.proto, wallet/backend/modules/business, wallet/backend/fakes/business-fake, registers and samples of this module, migrations 0348 and 0349, wallet/docs/modules/business.md (status, "Decisions taken here"), wallet/notes/w6-04.md.
DO all, one commit each:
1. Security, closing, owner (BUS-110..122).
All other parts are built and merged. Then: 2. `suite::run` over every operation, no list of later operations is left except what the document refuses. 3. One joined test in tests/server: a company from its opening to its closing (users, rules, a payment with two approvers, a file, an invoice paid, a closing that waits for what is open). 4. Merge equal helpers of the parts into one place where they were written twice, files below 500 lines.
A closing is refused while anything is open, asks every part, and an answer that does not come is not a yes.
The base: `require_in` (access.rs) decides inside the transaction that writes. Every operation that touches money or an account ALWAYS passes `Touches` with wallet AND amount (without them scope and ceiling are not checked); a list or a reading shows only objects of the accounts that the right of the person covers, and one outside them is answered like one that does not exist. The tables of who may call an operation (§6, §10) are never changed. One test for each of your operations: user without the right, outside the scope, above the ceiling.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Personal data only as vault references, masked values and keyed hashes, as section 2 says; never in a log, error, Debug or event. Work fast: a whole part (SQL, code, tests) before its first run; no exploring beyond this file.
ATTACK in the tests: a closing by a user who is no owner, during a running file, at the same moment as a new order; a suspended company that still pays; a restore by one member of staff; the yearly review missed; sign-ins of a user of another company; an audit record changed or deleted by the module role.
@note wallet/notes/w6-04.md
@pack modules/business.md --sec 2.12,3.1,1,2.3,4.1,4.2,7,8,9,10,14 --req BUS-110..122 --ops business.GetAudit,business.ListSignIns,business.ConfirmUsers,business.RequestClosure,business.ListObligations,business.Close
