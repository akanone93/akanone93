@w /home/user/wt/w1-10
# ORDER: the watch, part 3: real records, signals to the outside, lifting, decoys and second look, damage report (W1-10.7 to .9). Side W
Worktree /home/user/wt/w1-10, own workspace wallet/watch. It shares with the other workspaces only wallet/proofs and the definitions in wallet/proto; it uses no code of the modules it watches and no crate of wallet/backend/kit (SAF-060).
HALF-FINISHED: read the notes first. The interface (rows of the generator) and the sign-in to the console (SAF-064, SAF-066) are NOT part of this order: the maintainer decides who may call; work without them, as before.
OWNS: wallet/watch, wallet/proofs/receiver, wallet/backend/kit/record (only item 2), wallet/docs/modules/watch.md (status, "Decisions taken here"), status rows of the listed requirements elsewhere, wallet/notes/w1-10.md. Own migrations inside wallet/watch.
DO all, one commit each:
1. Records as proofs.md §11.2 has them and as kit/record writes them: all members and kinds, strictly read, a stream per chain `<instance>.<module>`, marks, the gap and the false hash as findings. A test holds bytes that kit/record really wrote (a file of examples made by a test of kit/record and compared there), so that both sides cannot drift apart.
2. Signals to `server.monitoringTarget` leave from the watch and from nowhere else (security.md §5, SCR-121): move `Forwarder` and the OCSF form out of kit/record into wallet/watch; kept at least 72 h, delivered in order, a repeat is marked. A part has no way to the monitoring any more; its limits of the chain come from the registry of settings, not from a default of the migration.
3. Lifting (SAF-033, SAF-034, SAF-037): two staff signatures, or the evidence of the person from a phone whose key was active before the stop, never before the named time; checked by the watch and by every part again in `Receiver`.
4. Decoys and second look, server side only (SAF-040 to 046): kinds and numbers, change every 30 days, stop within 5 s, nothing in a program, log, count or time tells a decoy from a real entry; digest and text of a change computed from its complete content out of the change stream only; `GetVerdicts` says only the two words.
5. Damage report (SAF-050 to 052, RCV-003): for a part, instance, key, person of staff, build or time; the last minute up to which everything fits; the persons concerned by class of data, as IDs; complete within 15 min for 30 days, with a measurement on a smaller set and its growth.
ATTACK in the tests: a record with one member more, another kind, a name or a line break in a field; a part that sends the records of another; a chain begun again; monitoring away for four days; a stop lifted with a key that was added after the stop, with the signature of one person twice, or before its time; a taken part that asks which entries are decoys, by counts, errors or time; a change shown in another form than it is signed; a report that leaves out a period because its records are missing, instead of saying so.
Archive, key service and outside connections stand behind traits. Libraries only from wallet/supply-chain/approved.toml.
@pack modules/watch.md --sec 2.1,2.4,2.5,4.6,4.7,4.8,4.9,4.10,15 --req SAF-033,SAF-034,SAF-037,SAF-040..046,SAF-050..052,SAF-060..063 --ops watch.PutRecords,watch.RequestLift,watch.ProposeLift,watch.SignLift,watch.ListChanges,watch.GetChange,watch.StartReport,watch.GetReport,watch.GetVerdicts
@pack contracts/proofs.md --sec 11,12 --req PRF-010,PRF-012
@pack security.md --sec 5 --req SCR-120..122
@pack recovery.md --req RCV-003
@note wallet/notes/w1-10.md
@note wallet/notes/w0-07.md
@api wallet/backend/kit/record
@api wallet/proofs
