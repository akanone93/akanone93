@w /home/user/wt/w6-04c
# ORDER: business: Missing attack tests, software for files and lists, record, attention (W6-04). Side A
Worktree /home/user/wt/w6-04c, branch work/w6-04c, workspace folder wallet/backend. All parts of the module are joined there; nobody else builds in it now.
OWNS: wallet/backend/modules/business, wallet/backend/fakes/business-fake, wallet/proto/wallet/v1/business*.proto, registers and samples of this module, migrations 0340 to 0349, wallet/docs/modules/business.md (status, "Decisions taken here"), wallet/notes/w6-04c.md.
DO all, one commit each:
1. Tests that are missing; repair what they find: (a) stricter rules carried out at the same moment as the last vote: the order never leaves with too few persons; (b) a supplier removed or changed between check, approval and release; (c) the warning with both masked values on a line of a file (BUS-062); (d) one table test over ALL operations of the module that a company user may call: without the right, outside the accounts of the right, above the ceiling where money is named; (e) a new order at the same moment as `start_closure`, as a real race, many times; (f) company software of a suspended, a closing and a closed company; (g) a repeated and a changed signed call at once.
2. BUS-101 whole: `ApiUploadFile` through the same upload as a person (creator is the technical user, approvals by persons, never the content of a salary file in an answer) and `ListDeliveries` for software, only with that right.
3. BUS-114 whole: the actions of technical users in the record. BUS-116 whole: every code of the requirement; what comes from another part (sign-ins) through the trait that exists; an absent answer leaves its codes out and never fails the account.
BUS-003, 016, 019, 084, 085, 102 and 110 stay SPEC and refused (questions).
Use `require_in`, `Touches`, `Once` and the functions of the database that exist; never a second check of rights. Never change who may call an operation or the needed approval. Rules in the database, tested as the role of the module. No loop of queries. Run only your filter until the end.
@note wallet/notes/w6-04c.md
@pack modules/business.md --sec 2.3,2.9,1,4.1,4.2,8,9,10,14 --req BUS-062,BUS-101,BUS-114,BUS-116 --ops business.ApiUploadFile,business.ListDeliveries,business.GetAudit,business.GetAccount
