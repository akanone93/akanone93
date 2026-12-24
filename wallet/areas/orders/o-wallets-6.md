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
@note wallet/docs/module-howto.md
@note wallet/notes/w1-03.md
@api wallet/backend/modules/wallets
@pack modules/wallets.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,2.7,2.8,3.1,3.2,3.3,3.4,4.1,4.2,4.3,4.4,4.5 --req WAL-001..011,WAL-030..036,WAL-040..043,WAL-050..055,WAL-060..067,WAL-070..090,WAL-091,WAL-092 --ops wallet.Open,wallet.AnswerInvitation,wallet.SetRestriction,wallet.LiftRestriction,wallet.SetHolders,wallet.PutStatement,wallet.GetSafeguarding,wallet.RunSafeguarding,wallet.Reactivate,wallet.Claim,wallet.DecideClaim,wallet.ReleaseHandOver,wallet.ListUnclaimed,wallet.GetUnclaimed,wallet.ReleaseEstate,wallet.GetEstate,wallet.Close,wallet.ListObligations,wallet.CloseAll
