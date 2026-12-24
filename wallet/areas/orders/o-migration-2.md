@w /home/user/wt/w8-01
# ORDER: migration: Speed, pause and rollback; Sign-in and parallel use; Launch in waves; Change of mode and leaving (W8-01.6, W8-01.7, W8-01.8, W8-01.9). Side A
Worktree /home/user/wt/w8-01, branch work/w8-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/migration*.proto, wallet/backend/modules/migration, wallet/backend/fakes/migration-fake, registers and samples of this module, migrations 0350 to 0359, wallet/docs/modules/migration.md (status, "Decisions taken here"), wallet/notes/w8-01.md.
DO all, one commit each:
1. Speed, pause and rollback (MIG-050..054).
2. Sign-in and parallel use (MIG-060..068).
3. Launch in waves (MIG-070..077).
4. Change of mode and leaving (MIG-080..082).
HALF-FINISHED: uses, runs, files, checks, matching, objects and opening balances are built; read the note first.
FIRST, own commit, attacks that the first part did not test: a file changed after the approval or after its check; one line twice in one file and in two files; a line that would raise a right, a limit or a verification level above what the target allows; two persons matched to one party, and one person with two old records and two balances; opening balances in a currency with 0 and one with 3 decimals; a trial that reaches a real wallet, party, message or connector; personal values in a report of errors, a log or an event; the update of an earlier line (MIG-014); the purge after a run ends. Whatever turns out wrong is mended.
The 11 tests take 57 s: find out why; a slow path of the module (a query for each line, a missing index) is a fault, because MIG-050 asks for speed.
SECOND, own commit: the queue `migration_exceptions` through a trait, `migration.historyMonths`, the calls of `resume`, `finish` and `purge` as one function that a program runs, safe with two instances; MIG-044 and MIG-038 completely.
ATTACK in the tests of the new steps: a rollback after customers have already moved money; a pause in the middle of a posting; the first sign-in of a moved customer by somebody who knows only the old number, an old password or a leaked file; one person active in the old and the new system who spends the same money twice; a wave started without its signed launch point, by one person, or for more customers than allowed; a customer of a later wave let in early; a change of mode with open money; leaving with data of another institution.
@note wallet/docs/module-howto.md
@note wallet/notes/w8-01.md
@api wallet/backend/modules/migration
@pack modules/migration.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,3.3,4 --req MIG-050..054,MIG-060..068,MIG-070..077,MIG-080..082 --ops migration.PauseRun,migration.ResumeRun,migration.RollbackRun,migration.StartSwitch,migration.GoBack,migration.ListWaves,migration.GetWave,migration.GetLaunchList,migration.SignLaunchPoint,migration.PlanWave,migration.AdvanceWave,migration.ResumeRollout,migration.StopRollout,migration.StartFullExport,migration.ConfirmDeletion
