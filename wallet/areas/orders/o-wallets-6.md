@w /home/user/wt/w1-03
# ORDER: wallets: Opening and owner; Restrictions; Joint wallets and wallets of minors; Safeguarded money; Unused wallets and unclaimed money; Death, closing and service levels; Replacement of a currency (W1-03.1, W1-03.3, W1-03.4, W1-03.5, W1-03.6, W1-03.7, W1-03.8). Side A
Worktree /home/user/wt/w1-03, branch work/w1-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/wallets*.proto, wallet/backend/modules/wallets, wallet/backend/fakes/wallets-fake, registers and samples of this module, migrations 0060 to 0069, wallet/docs/modules/wallets.md (status, "Decisions taken here"), wallet/notes/w1-03.md.
DO all, one commit each:
1. Opening and owner (WAL-001..011).
2. Restrictions (WAL-030..036).
3. Joint wallets and wallets of minors (WAL-040..043).
4. Safeguarded money (WAL-050..055).
5. Unused wallets and unclaimed money (WAL-060..067).
6. Death, closing and service levels (WAL-070..090).
7. Replacement of a currency (WAL-091, WAL-092).
Rows that already have WIP in the module document are built: only complete them. The provider stays as `movement` uses it; money moves only through the ledger as before.
FIRST, own commit: the consent of several owners for a joint wallet with `signing` `all`, so that a payment by a job, a mandate or a second person can carry it (now refused with WLT-1058); if `movement` must hand on something new, describe it in the note and keep the refusal.
ATTACK in the tests: opening a second wallet of a kind that may exist once, also at the same moment; money leaves a wallet that is restricted, closed, unclaimed or of a dead person; a joint owner takes money alone; a child spends beyond its rule or loses the guardian; safeguarded money smaller than what customers own; an unused wallet emptied without notice or trace; replacing a currency loses a unit; the role of the module changes the state of a wallet.
LEAD (wins over everything above it in this order): edit only inside wallet/. Commit on the branch of the worktree, do not push. End each commit message with exactly these two lines: `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_014sqvrY5pZg9L7JvvD7kxH9`. Limits and time limits come from settings or registers, never from constants. Money rules stand in the database and are tested as the role of the module, with direct SQL writes that must be refused. Mark a row WIP only if its code exists and runs; a row that is built in part stays SPEC and is named in the note. Access rights, signing, PIN, sessions, approvals, a new library: do not decide; keep it refused, name the question in the report. PTY-093, the purpose `permit` of IDN-078 and callers of consent.SubmitPart stay refused. Never retry a test into green, never `--no-verify`. Another module is hostile: check every answer of a port (owner, currency, amount, identity of the thing asked for). At most 100 calls; if the end comes earlier, commit what is green and say which parts are open.
The consent of several owners is an approval rule: build only what WAL-040..043 and the module document state word for word (each owner's own stored approval is checked, bound to exactly this payment: hash, amount, currency, wallet, time limit, used once). Where the documents leave open who may consent or how, keep WLT-1058 and name the question. Another helper uses the crate wallets in tests/payment at the same time: keep the public functions that movement calls compatible.
@note wallet/docs/module-howto.md
@note wallet/notes/w1-03.md
@api wallet/backend/modules/wallets
@pack modules/wallets.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,3.1,3.2,3.3,3.4,4.1,4.2,4.3,4.4,4.5 --req WAL-001..011,WAL-030..036,WAL-040..043,WAL-050..055,WAL-060..067,WAL-070..090,WAL-091,WAL-092 --ops wallet.Open,wallet.AnswerInvitation,wallet.SetRestriction,wallet.LiftRestriction,wallet.SetHolders,wallet.PutStatement,wallet.GetSafeguarding,wallet.RunSafeguarding,wallet.Reactivate,wallet.Claim,wallet.DecideClaim,wallet.ReleaseHandOver,wallet.ListUnclaimed,wallet.GetUnclaimed,wallet.ReleaseEstate,wallet.GetEstate,wallet.Close,wallet.ListObligations,wallet.CloseAll
