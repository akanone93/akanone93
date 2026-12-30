@w /home/user/wt/w7-02
# ORDER: trust: Overview; Emergency stop: setting; Emergency stop: ending (W7-02.1, W7-02.2, W7-02.4). Side A
Worktree /home/user/wt/w7-02, branch work/w7-02, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/trust*.proto, wallet/backend/modules/trust, wallet/backend/fakes/trust-fake, registers and samples of this module, migrations 0290 to 0294, wallet/docs/modules/trust.md (status, "Decisions taken here"), wallet/notes/w7-02.md.
DO all, one commit each:
1. Overview (TRS-001..004).
2. Emergency stop: setting (TRS-010..016, TRS-021, TRS-022, SCR-083).
3. Emergency stop: ending (TRS-017..020).
0. First, own commit: the interface of the WHOLE module (sections 6 to 10) after wallet/docs/interfaces-howto.md: `trust.proto`, `trust_events.proto`, samples, `cases.json`, both crates with `python3 wallet/scripts/orders/new-module.py`, fake green. The document alone says who calls and with which approval; what it does not settle is refused and named as a question.
Then parts 1 to 3 in the real module. Operations of later orders (protections, trusted persons, warnings, reports, notices) are refused by the real module and listed by name in the note; the database holds only the tables of these parts.
SCR-083 and the pages are the app's, not yours. Pattern for ports, steps that are repeated and sweeps: wallet/backend/modules/support/src/dispute_sweep.rs with queries/dispute_outbox_due.sql: what was never tried goes first, so stuck steps never hold up new ones.
What other modules answer comes through one trait of ports that refuses until it is joined; an absent answer is never a yes. But setting a stop never waits for one: it is saved first, the steps run beside each other and are repeated, and only a lift needs answers. The evidence of a lift is handed to `risk` and `watch` unchanged; this module never calls it good for them.
The stop code: only a keyed hash, shown once, never in a log, error, event or repeat of the answer. The numbers and addresses of persons are personal data.
`suite::run` against the real module for the built operations, as wallet/backend/modules/support/tests/server/interface.rs does it; that test stays below 60 s: one database, prepared by statements.
ATTACK in the tests: a lift by a new or cooling phone, with evidence for another person, stop or time, twice, or without the second member of staff; a stop during a lift and at the same moment as the lift acts; the stop code guessed, used after its end or for something else, and the same answer and work for a wrong number, code or data; a flood of stops from one address; a step that never succeeds; a crash after saving; a stop at each service level; reading or lifting the stop of another person.
@note wallet/docs/interfaces-howto.md
@note wallet/docs/module-howto.md
@pack modules/trust.md --sec 1,2.1,2.2,3.1,4.1,4.2,4.3,4.7,6,7,8,9,10,18 --req TRS-001..004,TRS-010..016,TRS-021,TRS-022,TRS-017..020 --ops trust.GetSecurityOverview,trust.PutOffPoint,trust.SetEmergencyStop,trust.GetEmergencyStop,trust.CreateStopCode,trust.EndStopCode,trust.KeepStop,trust.LiftEmergencyStop
