@w /home/user/wt/w1-05
# ORDER: the first complete payment, from sign-in to the booking, with every real part. (step 2 of 2) Side A
HALF-FINISHED: the branch holds the beginning of this order: the story of the first payment runs once; clippy, the workspace check, the fault cases and the make target are open. Read the note first, get everything green, keep what is right, go on from there.
Worktree /home/user/wt/w1-05, branch work/w1-05, workspace folder wallet/backend.
OWNS: wallet/backend/modules/movement (not src/interface), wallet/backend/modules/identity, wallet/backend/modules/pin (only what part 1 needs), a new test crate wallet/backend/tests/payment (member of the workspace, `publish = false`; tell the check in kit/db/tests/server/workspace.rs about the folder if it asks), wallet/docs/modules/{movement,identity}.md (status, "Decisions taken here"), wallet/notes/w1-05.md.
DO all, one commit each (PRF-015 and the postings through `WalletProvider` are done):
1. The crate `payment`: one real database with the migrations of all modules, real ledger, wallets, pricing-limits, movement, identity, pin, parties and configuration, no fake except the hardware of the phone and the sender of messages. Adapters fill the ports `Configuration`, `Directory`, `PinCheck` of movement from the real modules; they belong to the crate as code that the later program takes over. The story as one test that reads like a story: two new customers, phone registered, sign-in, wallet opened and filled by a staff movement or the nearest thing that exists, quote with fee, approval with PIN, payment, both balances, both histories, sum of the ledger zero, evidence stored. The PIN service is the real one: `wallet/guard/pin` (crate `wallet-pin`, path dependency into the other workspace) behind an adapter of `PinApi` over `PinService`, with its own pool, keys and database as in `tests/support` of that crate; the check in kit/db/tests/server/workspace.rs gets the folder `tests/payment` with exactly this one named exception for `tokio-postgres`. A first PIN is set with `PinService::set_pin`.
2. The same with everything that goes wrong: wrong PIN three times, the same request twice at once, limit reached, phone removed between quote and approval, person blocked, program killed between any two steps, 200 payments side by side among 10 customers. Afterwards: no money made or lost, each payment once or not at all.
3. `make wallet-first-payment` in mk/ runs the story and prints what happened in at most 25 plain lines.
@note wallet/notes/w1-05.md
@note wallet/notes/w1-03.md
@pack contracts/proofs.md --req PRF-004,PRF-007,PRF-015
@pack modules/movement.md --req MOV-010..018,MOV-050..058
@api wallet/backend/modules/movement
@lines wallet/backend/modules/wallets/src/provider/first.rs 1,140
@api wallet/backend/modules/identity
@api wallet/backend/modules/wallets
@api wallet/backend/modules/parties
@api wallet/backend/modules/configuration
