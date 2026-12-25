@w /home/user/wt/w8-01
# ORDER: migration, part 3: launch in waves, change of mode, leaving (W8-01.8, W8-01.9). Side A
Worktree /home/user/wt/w8-01, branch work/w8-01, workspace folder wallet/backend. HALF-FINISHED: read the note first; it names what is built.
OWNS: wallet/proto/wallet/v1/migration*.proto, wallet/backend/modules/migration, wallet/backend/fakes/migration-fake, registers and samples of this module, the next free migrations 0350 to 0359, wallet/docs/modules/migration.md (status, "Decisions taken here"), wallet/notes/w8-01.md.
DO all, one commit each:
1. Waves (`MIG-070..077`): plan, launch list with signed points, opening only after the wave before is `done` and the named role decided, members by a stable hash of party and region, shortest duration, watched figures (`WLT-2611`), stop and resume of the rollout.
2. The switch asks the waves: `Settings::switch_open` goes, and `StartSwitch` lets in only a customer whose wave is open, for every caller; a stopped rollout lets in nobody new and throws nobody out.
3. Change of mode and leaving (`MIG-080..082`): full export with control sums, sealed for the institution; deletion only after retention and the confirmation of two; `WLT-2612`, `WLT-2613`.
4. `suite::run` for the eight and two operations without `FeatureDisabled`.
ATTACK in the tests: a wave opened without its signed list, by one person who signs twice, or while a figure is over its limit; a clock set forward to end a wave early; a customer of a later wave who comes early, also through staff or by a changed region; two staff who open two waves at once; a change of mode with open money or with one unit of difference; an export opened by the wrong receiver or with a missing part; a deletion before the time, or of a customer whose money still moves; a list point signed for another institution.
@pack modules/migration.md --sec 2.4,2.5,3.2,3.3,15 --req MIG-065,MIG-070..077,MIG-080..082 --ops migration.StartSwitch,migration.ListWaves,migration.GetWave,migration.GetLaunchList,migration.SignLaunchPoint,migration.PlanWave,migration.AdvanceWave,migration.ResumeRollout,migration.StopRollout,migration.StartFullExport,migration.ConfirmDeletion
@note wallet/notes/w8-01.md
@api wallet/backend/modules/migration
