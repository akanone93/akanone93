@w /home/user/wt/w1-08
# ORDER: staff: Rights and signed lists; Changes; Emergency access; Other tools and assistants (W1-08.4, W1-08.5, W1-08.6, W1-08.7). Side A
Worktree /home/user/wt/w1-08, branch work/w1-08, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/staff*.proto, wallet/backend/modules/staff, wallet/backend/fakes/staff-fake, registers and samples of this module, migrations 0110 to 0119, wallet/docs/modules/staff.md (status, "Decisions taken here"), wallet/notes/w1-08.md.
DO all, one commit each:
1. Rights and signed lists (STF-020..027).
2. Changes (STF-030..038, PRF-008).
3. Emergency access (STF-040..042).
4. Other tools and assistants (STF-050..052).
FIRST, own commit: the settings of this module are accepted only with signatures of persons who hold the right for it (roles exist after part 1); suspension after 45 days without sign-in also by a job, not only at the next attempt; `suite::run` against the real module.
Which class an action has, who may do it and how many persons it needs stand in sections 10 and 15 and are not yours to change; an action that is not listed is refused.
ATTACK in the tests: somebody gives a right to himself or through a second own person; two rights that nobody may hold together, also given at the same moment; a draft changed after the first approval; the same person approves twice, also with two keys; an approval by somebody who lost the right in between; a list of rights that is old, unsigned or put back; emergency access without an end, without a notice or used after its review was refused; an assistant that does more than its person may; the role of the module changes the history.
@note wallet/docs/module-howto.md
@note wallet/notes/w1-08.md
@api wallet/backend/modules/staff
@pack modules/staff.md --sec 2.3,2.5,2.6,2.7,4.2,4.3,4.4,4.5,4.6,4.7,4.8,15 --req STF-020..027,STF-030..038,STF-040..042,STF-050..052 --ops staff.PutRole,staff.AssignRole,staff.EndAssignment,staff.GetLists,staff.WatchLists,staff.ListReviews,staff.DecideReview,staff.ListRoles,staff.PrepareChange,staff.SignChange,staff.ObjectChange,staff.WithdrawChange,staff.ListChanges,staff.GetChange,staff.RequestEmergency,staff.ApproveEmergency,staff.CheckEmergency,staff.ListEmergencies,staff.PutClient,staff.ListClients
