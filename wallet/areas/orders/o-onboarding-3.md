@w /home/user/wt/w2-06
# ORDER: onboarding: the real module behind its interface. Side A
Everything is built and green; read the note first. Worktree /home/user/wt/w2-06, branch work/w2-06, workspace folder wallet/backend.
OWNS: wallet/backend/modules/onboarding, wallet/backend/fakes/onboarding-fake, registers and samples of this module, wallet/docs/modules/onboarding.md ("Decisions taken here"), wallet/notes/w2-06.md.
DO, one commit each:
1. `suite::run` against the real module for every built operation with a `Bench`, as wallet/backend/modules/trust/tests/server/interface.rs does it (one database put back by statements before each sample). The test stays below 90 s.
2. A finding that shows a fault of the module is repaired. The same key with the same content gives the first answer, with other content `WLT-0007`, also for two at once. Never store an answer with a code or secret.
3. What remains stands in tests/server/suite.txt with one reason each, as wallet/backend/modules/identity/tests/flows/suite.txt does; an answer where a sample refuses only with the name of the test that proves the refusal elsewhere. Correct a sample only where the document contradicts it, and name it in the note.
No caller, permission or approval changes; no test is weakened.
@note wallet/notes/w2-06.md
