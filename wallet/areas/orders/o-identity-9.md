@w /home/user/wt/w2-03
# ORDER: identity: Protection and faults (W2-03.14). Side A
Everything but this is built and green; read the note first. Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, migrations 0080 to 0089 (no number is free: add at the end of 0089, change a rule where it stands), wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
1. Protection and faults (IDN-120..125).
2. The operations that are still refused although the document settles them; the rest by name in the note.
3. `suite::run` against the real module, as wallet/backend/modules/wallets/tests/server/interface.rs does it. What it finds is corrected in the module; what stays open stands in an exact list with its reason.
Who may call an operation, PIN, sessions, signing and approvals stay as declared; no new library.
ATTACK in the tests: a flood of sign-ins from one place and against one person, also spread out; the PIN service, risk or the watch without an answer is never a yes; a security event with a secret or personal data; a monitor that names a person.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-03.md
@api wallet/backend/modules/identity
@pack modules/identity.md --sec 4.11,15 --req IDN-120..125 --ops identity.ListSecurityEvents,identity.GetMonitor,identity.GetSecurityState
