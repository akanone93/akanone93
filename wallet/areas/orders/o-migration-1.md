@w /home/user/wt/w8-01
# ORDER: migration: Uses and runs; Files, checks and repeats; Matching persons; Objects; Opening balances (W8-01.1, W8-01.2, W8-01.3, W8-01.4, W8-01.5). Side A
Worktree /home/user/wt/w8-01, branch work/w8-01, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/migration*.proto, wallet/backend/modules/migration, wallet/backend/fakes/migration-fake, registers and samples of this module, migrations 0350 to 0359, wallet/docs/modules/migration.md (status, "Decisions taken here"), wallet/notes/w8-01.md.
DO all, one commit each:
1. Uses and runs (MIG-001..006).
2. Files, checks and repeats (MIG-010..016).
3. Matching persons (MIG-020..025).
4. Objects (MIG-030..038).
5. Opening balances (MIG-040..045).
This module has no interface yet: first commit = the declarations in wallet/proto from the module document, registers, samples, then `python3 ../scripts/orders/new-module.py migration 350`; module and fake pass the suite, `suite::run` also runs against the real module, operations of later steps answer `FeatureDisabled`. Other modules are reached only through traits of this module; the tests have own implementations. Money exists only through opening balances booked by the port to `movement` or `ledger` as the document says; nothing else creates a balance.
ATTACK in the tests: a file changed after its approval, cut off, with a wrong sum, delivered twice or with one line twice; a path or a name that leaves the folder; a packed file that grows without end; a line that would raise a right, a limit or a verification level; two persons matched to one, or one person with two old records and two balances; a run that stops in the middle and is started again, also twice at once; opening balances that do not equal the control total of the old system, in currencies with 0 and 3 decimals; a trial run that touches real data; personal data in a report of errors.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/migration.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,3.3,4 --req MIG-001..006,MIG-010..016,MIG-020..025,MIG-030..038,MIG-040..045 --ops migration.StartRun,migration.StartTrial,migration.ApproveRun,migration.ListRuns,migration.GetRun,migration.AcceptRun,migration.UploadFile,migration.CheckRun,migration.GetErrorFile,migration.GetQualityReport,migration.ListMatches,migration.LinkParty,migration.DecideMatch,migration.ResolveOldCode,migration.SignOpeningBalances
