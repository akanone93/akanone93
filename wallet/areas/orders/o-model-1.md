@w /home/user/wt/w0-12-5
# ORDER: model-1: the independent money model and the random runs against the real engine. Side A
Branch work/model-1, workspace folder wallet/backend. No survey. 120 calls; use them. Commit each point. Compile one crate at a time.
Purpose: find ways in which money appears, vanishes, moves twice or goes below its floor. A fault found is worth more than a finished row: write the shortest sequence that shows it as a test, name it in the note and in your report, and repair it only if the repair is under 30 lines and changes no rule.
OWNS: new crate wallet/backend/tools/moneymodel (the model), new crate wallet/backend/tests/moneyrun (the runs), status columns of the rows below, wallet/notes/model-1.md. The modules ledger, wallets, movement, pricing-limits and parts/engine only for a repair as said above. NOT kit/*, tools/reqcheck, tools/testdata, other parts.
DO, in this order:
1. The model (VER-040; testing.md §5.1): plain code written from the documents alone; depends on no crate of ledger, movement, pricing-limits, wallets or kit-money. Its amounts are its own whole numbers. A test (cargo metadata) shows that it shares no crate of the four modules.
2. The steps of §5.2 that the native mode of `movement` serves today, each with the answer that the model expects; the list of what is not served yet stands in the note.
3. The runs against the real modules with the real database, composed as `parts/engine` composes them (`compose.rs`, its test `money.rs` shows the setup; risk and people are doubles of the test here): seeds, 1 to 32 actors at once, sequences up to 10,000 steps; default in `cargo test`: 300 steps with 8 actors, three fixed seeds, under 60 s; the long run by an environment variable. A failed run prints its seed and shortens itself to the smallest sequence that still fails (VER-041, VER-042).
4. After each run every invariant of §5.3 that the native mode can break, read from the tables by the test itself with its own SQL, not by functions of the modules.
5. Overlapping steps: an order must exist in which the model gives the same answers (VER-043); a search with a limit for groups of steps that really overlapped.
6. ARC-092: one recorded day played twice gives the same journals, states and events, byte for byte.
7. Run once with 10,000 steps and 16 actors and once with 32 actors on one wallet, and write seed, time and result into the note.
CHECK OF THE CHECK: five planted faults in a double of the ledger answer (a lost fee, a double booking, a hold not freed, a balance under its floor, a refund above the payment) must each be found by the runs; keep them as tests.
A row becomes `WIP` only when it is proven whole; else one line in the note.
@note wallet/notes/frame-19.md
@pack testing.md --sec 5 --req VER-040,VER-041,VER-042,VER-043
@pack architecture.md --req ARC-092
@lines wallet/backend/parts/engine/src/compose.rs 1,110
@lines wallet/backend/parts/engine/tests/e2e/composed.rs 1,141
@lines wallet/backend/parts/engine/tests/e2e/seed.rs 1,130
@lines wallet/backend/parts/engine/tests/e2e/money.rs 1,230
