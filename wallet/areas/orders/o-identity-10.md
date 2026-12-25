@w /home/user/wt/w2-03
# ORDER: identity: risk, signals, stops (rest of W2-03.14). Side A
Everything but this is built and green; read the note first. Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, migrations 0080 to 0089 (no number is free: add at the end of 0089, change a rule where it stands), wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
1. IDN-122: `Outside::allows` becomes the question of `risk.Decide` at each moment of §4.9, with the answers `allow`, `challenge`, `hold`, `refuse` and no answer, and each has the effect of the table; no answer in time follows `risk.missingAnswer` and is never `allow`.
2. IDN-124: a stop order for a person, a key and a wider scope, and the service levels `safe`, `read_only` and `closed` (`WLT-0018`, `WLT-0017`), asked through `Outside`; an unknown answer refuses what gives access, and never refuses blocking, removing or stopping.
3. IDN-123: the signals that the note names as not written, each in the transaction of its change.
4. IDN-120: the limit for a network address and the word to `risk`, as far as the declaration carries them; what it does not carry stays SPEC and is a question.
Who may call an operation, PIN, sessions, signing and approvals stay as declared; no new library.
ATTACK in the tests: risk silent, late or with an unknown word at each moment; `challenge` answered with a weaker proof or for another session; a stop that comes between the proof and the token; a level that changes during a sign-in; a block while everything outside is silent; a signal lost when the change is rolled back or doubled on a repeat; a signal with a number or a secret.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-03.md
@pack modules/identity.md --sec 4.9,4.11,15 --req IDN-120,IDN-122..124 --ops identity.ListSecurityEvents
