@w /home/user/wt/w2-03
# ORDER: identity: Passkeys, business portal and USSD (W2-03.11). Side A
Parts 1 to 4 are built and green; read the note first. Worktree /home/user/wt/w2-03, branch work/w2-03, workspace folder wallet/backend.
OWNS: wallet/proto/wallet/v1/identity*.proto, wallet/backend/modules/identity, wallet/backend/fakes/identity-fake, registers and samples of this module, migrations 0080 to 0089 (no number is free: add at the end of 0089, change a rule where it stands), wallet/docs/modules/identity.md (status, "Decisions taken here"), wallet/notes/w2-03.md.
DO all, one commit each:
0. First, own commit: the refused writes in tests/flows/approvals.rs ("What is stored stays") are checked by the expected error of the database, as tests/database.rs does, not by any error.
1. Passkeys, business portal and USSD (PRF-022, IDN-025, IDN-084, IDN-090..094, IDN-110..113).
Protection and faults (IDN-120..125) are the next order.
Leave the approval by PIN and `check_sealed_pin` as they are. Which proof is enough for what stands in section 16 and is not yours to change, nor who may call an operation: what the declaration refuses stays refused. No library that is not in wallet/backend/Cargo.toml.
Reading the CBOR attestation of a passkey stands behind one method of `Outside` that refuses by default; everything around it (origin, site, challenge used once, counter, person, signature check with `aws-lc-rs`) is built and tested here. A question to the maintainer about the library is open: do not add one.
ATTACK in the tests: a passkey of another site, origin or person; a challenge used twice or old; a counter that goes back or stands still; a web code scanned by another person or twice; a USSD session taken over by another number, reused or sent without the key of the gateway; a payer code asked over USSD for another person; a child or a blocked person; a flood of sign-ins; the PIN service or the watch without an answer is never a yes.
@note wallet/docs/module-howto.md
@note wallet/notes/w2-03.md
@api wallet/backend/modules/identity
@pack modules/identity.md --sec 2.6,2.7,2.9,3.6,4.8,4.9,4.10,15,16 --req IDN-025,IDN-084,IDN-090..094,IDN-110..113 --ops identity.AddPasskey,identity.RemovePasskey,identity.ScanWebCode,identity.StartUssdSession,identity.VerifyUssdPin
