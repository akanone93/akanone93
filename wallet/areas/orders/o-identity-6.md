@w /home/user/wt/w2-03
# ORDER: identity: Blocking and roles; Approval: waiting times, change of number, browser; Change of the PIN; Payer codes; Passkeys, business portal and USSD; Recovery: proofs, waiting, objection; Recovery: personal presence, completion, children; Protection and faults (W2-03.6, W2-03.8, W2-03.9, W2-03.10, W2-03.11, W2-03.12, W2-03.13, W2-03.14). Side A
HALF-FINISHED: the branch holds the beginning of this order: parts 1 to 3 are written, 5 tests are red, the rest is not begun. Read the note first, get everything green, keep what is right, go on from there.
Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, migrations 0080 to 0089, wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
1. Blocking and roles (IDN-056, IDN-060..062).
2. Approval: waiting times, change of number, browser (IDN-075, IDN-076, IDN-079).
3. Change of the PIN (IDN-009).
4. Payer codes (IDN-080..084).
5. Passkeys, business portal and USSD (PRF-022, IDN-025, IDN-090..094, IDN-110..113).
6. Recovery: proofs, waiting, objection (IDN-100..102, IDN-104, IDN-105, IDN-107).
7. Recovery: personal presence, completion, children (IDN-103, IDN-106, IDN-130).
8. Protection and faults (IDN-120..125).
Rows that already have WIP in the module document are built: only complete them. Leave the approval by PIN and `check_sealed_pin` as they are (another helper relies on them). Which proof is enough for what stands in section 16 and is not yours to change.
ATTACK in the tests: recovery started for somebody else, also from an old phone, with a stolen number or by a helper of the bank alone; the waiting time shortened; an objection that comes at the last second; a payer code used twice, after its end, for another shop or a higher amount, or guessed; a passkey of another site or person, a counter that goes back; a USSD session taken over by another number; a child or a blocked person; many recoveries at once.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-03.md
@api wallet/backend/modules/identity
@pack modules/identity.md --sec 2.6,2.7,2.9,3.6,3.7,4.8,4.9,4.10,4.11,15,16 --req IDN-056,IDN-060..062,IDN-075,IDN-076,IDN-079,IDN-009,IDN-080..084,IDN-025,IDN-090..094,IDN-110..113,IDN-100..102,IDN-104,IDN-105,IDN-107,IDN-103,IDN-106,IDN-130,IDN-120..125 --ops identity.SwitchRole,identity.BlockAccess,identity.UnblockAccess,identity.ChangePhone,identity.ChangePin,identity.CreatePayerCode,identity.CancelPayerCode,identity.RedeemPayerCode,identity.AddPasskey,identity.RemovePasskey,identity.ScanWebCode,identity.StartUssdSession,identity.VerifyUssdPin,identity.StartRecovery,identity.StopRecovery,identity.GetRecovery,identity.DecideRecovery,identity.ConfirmPerson,identity.CompleteRecovery,identity.ExpectPerson,identity.SetConfirmer,identity.ListConfirmers,identity.ListSecurityEvents,identity.GetMonitor,identity.GetSecurityState
