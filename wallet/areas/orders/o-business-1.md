@w /home/user/wt/w6-04
# ORDER: business: Company account; Users (W6-04.1, W6-04.2). Side A
Worktree /home/user/wt/w6-04, branch work/w6-04, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/business*.proto, wallet/backend/modules/business, wallet/backend/fakes/business-fake, registers and samples of this module, migrations 0340 and 0341, wallet/docs/modules/business.md (status, "Decisions taken here"), wallet/notes/w6-04.md.
DO all, one commit each:
1. Company account (BUS-001, BUS-002, BUS-004, BUS-007).
2. Users (BUS-003, BUS-005, BUS-006, BUS-008, BUS-009).
0. FIRST, own commit, as fast as possible, others wait for it: the interface of the WHOLE module (sections 6 to 10, all 79 requirements in mind) after wallet/docs/interfaces-howto.md: `business.proto`, `business_events.proto`, samples, `cases.json`, both crates with `python3 wallet/scripts/orders/new-module.py business 0340`, fake green, register of consent and of settings. The document alone says who calls and with which approval; what it does not settle is refused and named as a question.
Then parts 1 and 2 in the real module, together with the base that all later parts stand on, each in a file of its own: the one place that decides whether a user may do something (state of company and user, right by name, account scope, `max_amount`, technical user; deny by default, asked again inside the transaction that writes), ports, once, sealed values, audit record. Later parts are built by three helpers at the same time in their own files: keep lib.rs, module.rs and server.rs as thin lists. Operations of later orders are refused with `FeatureDisabled` from ONE list per later part in the interface test and named in the note; the database holds only tables of these parts.
`company.user` is held by every active user, `company.owner` belongs to relations and can never be given. A right that no row of §10.2 names is refused.
What other modules answer comes through traits of ports with a stand-in in the tests; the real side refuses until it is joined, and an absent answer is never a yes. Never change another module.
Every change has one answer for each key (pattern: wallet/backend/modules/marketplace/src/once.rs) and `step_boundary` before every commit and every call outside (RULES, STOPS); one test stops each flow of several steps at every boundary and repeats it.
Names, free text, addresses, account numbers are personal data: vault references, masked values and keyed hashes only, as section 2 says; never in a log, error, Debug or event.
Work fast: write a whole part (SQL, code, tests) before its first run; no exploring beyond this file and the named patterns.
`suite::run` against the real module for the built operations, as wallet/backend/modules/marketplace/tests/server/interface.rs does it.
ATTACK in the tests: a user of another company, a removed, suspended or invited user, a user without the right or beyond the account scope or the amount, the last administrator removed or two removals at once, a user who raises the own rights, an invitation used twice or by another person or after its end, one administrator who plays both, a reset by one member of staff, the module role writing a right, a state or an owner past the guards.
@note wallet/docs/interfaces-howto.md
@note wallet/docs/module-howto.md
@pack modules/business.md --sec 1,2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,2.9,2.10,2.11,2.12,3.1,3.2,3.3,3.4,3.5,3.6,3.7,4.1,4.2,6,7,8,9,10,14 --req BUS-001,BUS-002,BUS-004,BUS-007,BUS-003,BUS-005,BUS-006,BUS-008,BUS-009 --ops business.ListAccounts,business.GetAccount,business.SetAccountStatus,business.ListUsers,business.AddUser,business.ChangeUser,business.RemoveUser,business.SuspendUser,business.AcceptInvitation,business.ResetAdministrator
