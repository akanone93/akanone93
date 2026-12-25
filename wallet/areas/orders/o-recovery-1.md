@w /home/user/wt/w4-07
# ORDER: recovery, part 1: continuity file and its foreign reader, replay by proof, comparison, losses (W4-07.3 to .6). Side W
Worktree /home/user/wt/w4-07, branch work/w4-07. New workspace wallet/recovery (as wallet/watch: own Cargo.toml with the lints, own Cargo.lock, own database for the state of a run). It shares with the others only wallet/proofs and reads the archive with `wallet-verify` (wallet/watch); the reader of the continuity file is written in Go or Python with the standard library alone, in wallet/recovery/reader, and shares no code with anything.
OWNS: wallet/recovery, wallet/docs/recovery.md (status, "Decisions taken here"), status rows of the listed requirements elsewhere, wallet/notes/w4-07.md (new, from TEMPLATE.md).
DO all, one commit each:
1. Continuity file (`RCV-016`): form as the document describes it, written from the books of the watch, sealed and signed; the description alone is enough to read it. The foreign reader checks signature, sums and completeness and lists what is to be paid to whom; a test pays out from it once and refuses the second time.
2. Replay (`RCV-005`, `RCV-007`): from the archive, only movements with a genuine proof, exactly once, with old ID, time, reference and state, into an empty engine of a new cell through a port; goes on after an interruption where it stopped; at least 2,000 a second in a measurement on this machine, given as measured, not as RI-1.
3. Comparison (`RCV-006`, `QLT-035`): every account and every sum against the books of the watch; one unit of difference keeps the cell closed; every exit stays closed until two different staff have signed its comparison with the outside system.
4. Losses and changes without proof (`RCV-008`, `RCV-009`): money that left without a proof is a loss of the institution and lowers no wallet; phone, PIN, address, limit and consent changed without a proof are undone, and the person is on the list to be asked at the next sign-in.
5. Clean room (`RCV-004`): the plan of a rebuild as data: what is taken, from where and with which check; anything from the old cell that was not compared is refused.
Archive, engine, keys and outside systems stand behind traits; tests use folders and test keys, and one test the real migrations of the ledger as target. Libraries only from wallet/supply-chain/approved.toml.
ATTACK in the tests: an archive with a missing, doubled, reordered or changed entry; a movement with the proof of another; an old backup presented as new; a root of another cell; a run stopped at every step and started again; two runs at once; a continuity file with one amount changed, shortened, or opened with an old key; a staff signature given twice by the same person; a loss that somebody books to a customer.
@pack recovery.md --sec 1,3,4,4.1,8,10,11,12 --req RCV-004..009,RCV-016
@pack quality.md --req QLT-032,QLT-035
@pack contracts/proofs.md --sec 11,12
@note wallet/notes/w1-10.md
@api wallet/proofs
@api wallet/watch/verify
