@w /home/user/wt/w2-03
# ORDER: identity: Recovery: proofs, waiting, objection; personal presence, completion, children (W2-03.12, W2-03.13). Side A
Parts 1 to 4 are built and green; read the note first. Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, migrations 0089 (0080 to 0088 may not be changed), wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
1. Recovery: proofs, waiting, objection (IDN-100..102, IDN-104, IDN-105, IDN-107).
2. Recovery: personal presence, completion, children (IDN-103, IDN-106, IDN-130).
Leave the approval by PIN and `check_sealed_pin` as they are. Which proof is enough for what stands in section 16 and is not yours to change, nor who may call an operation: what the declaration refuses stays refused. No library that is not in wallet/backend/Cargo.toml.
The database keeps: the states and their order, the waiting time (its end never moves forward and completion before it is impossible), one open recovery for a person, who confirmed (never the person concerned, never the same twice), the end by an objection also in the last second, under the lock of the access. The waiting time comes from the settings; without a readable setting nothing completes. Starting must tell a stranger nothing about whether a person exists. A completed recovery ends sessions, phones, open approvals and payer codes in the same change.
ATTACK in the tests: recovery started for somebody else, also from an old phone, with a stolen number or by a helper of the bank alone; the waiting time shortened, also by writing as the role of the module; an objection at the last second and at the same moment as the completion; completion twice at once; a stop between the steps of the completion; the person who confirms is the applicant, a relative or the same as before; a child or a blocked person; many recoveries at once for one person, one phone, one outlet.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-03.md
@api wallet/backend/modules/identity
@pack modules/identity.md --sec 2.9,3.7,4.10,4.11,15,16 --req IDN-100..102,IDN-104,IDN-105,IDN-107,IDN-103,IDN-106,IDN-130 --ops identity.StartRecovery,identity.StopRecovery,identity.GetRecovery,identity.DecideRecovery,identity.ConfirmPerson,identity.CompleteRecovery,identity.ExpectPerson,identity.SetConfirmer,identity.ListConfirmers
