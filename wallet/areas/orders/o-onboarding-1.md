@w /home/user/wt/w2-06
# ORDER: onboarding: Journeys and saving; Phone check and levels; Identity check; Duplicates, screening, review and activation (W2-06.1, W2-06.2, W2-06.3, W2-06.4). Side A
HALF-FINISHED: the branch holds the beginning of this order: the code is in and its tests are green, the suite of the fake is red, status and decision rows are missing. Read the note first, get everything green, keep what is right, go on from there.
Worktree /home/user/wt/w2-06, branch work/w2-06, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/onboarding*.proto, wallet/backend/modules/onboarding, wallet/backend/fakes/onboarding-fake, registers and samples of this module, migrations 0150 to 0159, wallet/docs/modules/onboarding.md (status, "Decisions taken here"), wallet/notes/w2-06.md.
DO all, one commit each:
1. Journeys and saving (ONB-001..008).
2. Phone check and levels (ONB-010..018).
3. Identity check (ONB-020..030).
4. Duplicates, screening, review and activation (ONB-031..042).
ATTACK in the tests: going on with the application of another person; a code guessed or used twice; the same document for two persons; a wallet opened before the screening has answered; no answer counted as a yes; the same step sent twice at once; the reviewer approves his own relative or his own application; a stop between two steps.
@note wallet/docs/module-howto.md
@lines wallet/docs/interfaces-howto.md 1,200
@pack modules/onboarding.md --sec 2.1,2.2,2.3,2.4,2.5,3.1,3.2,4,15 --req ONB-001..008,ONB-010..018,ONB-020..030,ONB-031..042 --ops onboarding.Start,onboarding.SubmitStep,onboarding.GetApplication,onboarding.Resume,onboarding.CancelApplication,onboarding.PutJourney,onboarding.ListJourneys,onboarding.GetRequirements,onboarding.StartUpgrade,onboarding.OpenImage,onboarding.DecideApplication,onboarding.ListApplications
@note wallet/notes/w2-06.md
