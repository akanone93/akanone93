@w /home/user/wt/w1-08
# ORDER: staff: faults of the review, the rows left over, the suite against the real module. Side A
Rights, changes, emergency access and clients are built and green; read the note first. Worktree /home/user/wt/w1-08, branch work/w1-08, workspace folder wallet/backend.
OWNS: wallet/backend/modules/staff, wallet/backend/fakes/staff-fake, registers and samples of this module, migrations 0115 to 0119 (0111 to 0114 may still be changed where a rule stands in them), wallet/docs/modules/staff.md (status, "Decisions taken here"), wallet/notes/w1-08.md.
DO all, one commit each:
1. Faults, each with a test that goes red without the correction:
   a) `assignment_text` joins units and places with a comma and lines with a line break: `{"a,b"}` and `{a,b}` give the same signed text, so an assignment can be signed in one form and carried out in a wider one. Every text whose digest is signed (role, assignment, emergency, client) gets a form in which two different contents never give the same bytes (for example the text of a `jsonb` array); values with control characters are refused.
   b) `staff.emergency.reason` lies there in clear; the reason of a change is sealed. Seal it the same way and compare a hash where the text is compared.
   c) `assign_role` and `put_client` are longer than 60 lines: divide them by meaning.
2. Rows, each only what this module can do, the rest named in the note: STF-023 (the notice 14 days before an unused right ends), STF-037 (the list and every notice carry no link, no text of the preparer outside the reason), STF-040 (the steps of an emergency access as added rows that never change), STF-042 (shown to the head of the unit), STF-015 (own records and declared relatives, as far as a change names whom it concerns), STF-051 (an assistant only reads, never beyond its person, each read recorded). A row that needs an operation, an event or a caller that the interface does not have stays SPEC and is a question.
3. STF-027: a test that compares `staff.action` and `staff.known_right` with the permission tables of the module documents and with the declared operations of the caller `staff`; every difference is listed by name in the note, none is silently added.
4. `suite::run` against the real module, as wallet/backend/modules/wallets/tests/server/interface.rs does it. The bench puts genuine signatures of test keys into the requests. What the suite finds is corrected in the module, never in the suite; what cannot pass is named, not skipped silently.
How the first administrators of a new cell are set up and the form of the signed key list are open questions of the maintainer: leave both refused.
@note wallet/docs/module-howto.md
@note wallet/notes/w1-08.md
@api wallet/backend/modules/staff
@pack modules/staff.md --sec 2.6,2.7,4.4,4.5,4.6,4.7,4.8,15 --req STF-015,STF-020..027,STF-037,STF-040..042,STF-050..052 --ops staff.RequestEmergency,staff.CheckEmergency,staff.ListEmergencies,staff.ListChanges
