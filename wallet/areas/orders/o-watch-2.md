@w /home/user/wt/w1-10
# ORDER: the watch, part 2: what the first part left out or built weaker than the document (W1-10.1 to .6). Side W
Worktree /home/user/wt/w1-10, own workspace wallet/watch (exists). It shares with the other workspaces only wallet/proofs and the definitions in wallet/proto; it uses no code of the modules it watches (SAF-060).
HALF-FINISHED: read the note first. The interface (rows of the generator) is NOT part of this order: the maintainer decides who may call; work without it, as before.
OWNS: wallet/watch, wallet/backend/kit/db (only the additive part of 1), wallet/proto/wallet/v1/watch*.proto, wallet/backend/modules/watch and fakes/watch-fake (generated), registers and samples of the watch, wallet/docs/modules/watch.md (status, "Decisions taken here"), wallet/notes/w1-10.md. Own database with own migrations 0001 and up inside wallet/watch.
DO all, one commit each:
1. The proofs that the watch needs. `kit.sealed_proofs` is assumed and written by nobody: build the writing side in kit/db (table, function, rights, tests), so that a module hands over the sealed proof in the same transaction as its cause; a completed movement without one is a finding. What `movement` must call stands as one line under "Needs from the other area" in wallet/areas/people.md AND as a line in your report; do not edit `movement`.
2. Verdicts as strict as the document: signature of marks, allowed releases of `shown`, rows for each cause, proofs with a PIN and from USSD, reversals by their own definition (a correct reversal is `proven`, a wrong one a finding), definitions of exits. What cannot be proven stays `not yet proven` and is never counted as proven.
3. SAF-004, SAF-018, SAF-025, the second delivery as a signed statement.
4. Stop orders complete: SAF-030, SAF-032 (all of section 15), SAF-035, orders of a level, and PRF-010 on the receiving side as a small crate in wallet/proofs or beside it that every part can use: checks signature, cell, scope, number and end; an old order never replaces a newer one; without contact longer than the limit the part goes to its safe level.
5. A fault in one transaction stops the whole stream today: keep that no cover is given, but name the finding and let the other streams go on. Cover for a large cell in batches.
Archive, key service and outside connections stand behind traits; the tests use a folder and test keys. Libraries only from wallet/supply-chain/approved.toml.
ATTACK in the tests: a ledger line changed, removed, added late or put back with an old copy of the database; a payment without proof; a record that is missing, comes twice, in the wrong order or from another part; `tap` is stopped or fed slowly and nobody notices; a root that does not follow from the one before; a stop order without signature, for another cell or lifted by the part it stops; the watch itself is away: no cover is given.
@pack modules/watch.md --sec 2.1,2.2,2.3,2.4,2.5,2.6,4.1,4.2,4.3,4.4,4.5,4.6,4.7 --req SAF-001..005,SAF-010..019,SAF-020..025,SAF-030..036,SAF-060..066 --ops watch.PutRecords,watch.PutRoot,watch.PutChanges,watch.ListMovements,watch.GetDay,watch.GetVerdicts,watch.GetRoots,watch.VerifyRange,watch.WatchOrders,watch.ConfirmOrder,watch.RequestStop,watch.Stop,watch.GetState,watch.ListFindings
@pack recovery.md --req RCV-014
@pack contracts/proofs.md --req PRF-010
@lines wallet/docs/interfaces-howto.md 1,200
@api wallet/proofs
@note wallet/notes/w1-10.md
