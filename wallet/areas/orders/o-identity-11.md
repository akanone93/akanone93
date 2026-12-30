@w /home/user/wt/w2-03
# ORDER: identity: the real module behind its interface. Side A
Everything but this is built and green; read the note first. Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
1. The 13 operations whose counts must stay after a refusal are declared as `EFFECT_ACTS` in the .proto (only the effect, steps and their comment change: no caller, permission or approval), registers written again, fake green.
2. The real module implements the generated trait for every built operation, by calling the functions that exist; no rule is moved or written twice. What is not built (`GetMonitor`, `SetPin` and the ones the note names) refuses.
3. `suite::run` against the real module with a `Bench`, as wallet/backend/modules/risk/tests/server/interface.rs does it. Findings that remain stand in a list with one reason each, as staff does in tests/server/suite.txt; a finding that shows a fault of the module is repaired, not listed, and none may be an answer where a sample refuses unless a named test proves the refusal elsewhere.
4. Correct a sample only where the document contradicts it, and name each in the note.
The interface test may not take longer than 60 s: one database, prepared once for each situation by statements, no new database for each case.
@note wallet/docs/interfaces-howto.md
@note wallet/notes/w2-03.md
@pack modules/identity.md --sec 6
