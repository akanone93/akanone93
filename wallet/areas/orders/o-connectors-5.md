@w /home/user/wt/w1-06
# ORDER: the conformance suite of connectors, with what the SDK and the simulator still lack for it (W1-06.10, W1-06.11). Side A
Worktree /home/user/wt/w1-06 (branch feat/w1-06), workspace folder wallet/backend. HALF-FINISHED: read the note first; module, core of the SDK and frame of `wallet-sim` exist.
OWNS: wallet/backend/tools/{wallet-sim,conformance}, wallet/backend/kit/connector, wallet/backend/modules/connectors (only what the suite proves to be wrong), wallet/docs/modules/connectors.md (status, "Decisions taken here"), status rows of the listed requirements elsewhere, wallet/notes/w1-06.md. wallet/proto/connector is read; a gap there is named in the note, not filled.
DO all, one commit each, in this order; a commit after every working part:
1. The suite `tools/conformance` (contract §12) with traits for connector, gate and simulator: every case of §12.2 as data with its number; a missing case fails as a failed one does; the report signed in the form `connector-report-v1` that the module checks, and a test in which the module takes it.
2. `CNX-103`: money through every operation registered without money, and messages whose amount, currency, destination or reference differ from the permit; the simulator proves by its record that nothing arrived.
3. A good sample connector passes; at least eight sample connectors with one planted fault each fail, each at the case that names its fault.
4. SDK: `Configure`, health, callbacks, files and statements, as far as the cases need them.
5. §12.3 for `payment_network`, `core_banking` and `message_delivery`.
ATTACK in the tests: a connector that knows that it is tested and behaves well only then (other order, times and references in each run, from the seed); one that answers for another request; a repeat that pays twice; an answer without an end; a suite whose cases were left out, or whose report was made for another build.
@pack contracts/connectors.md --sec 6,8.1,12.1,12.2,12.3,12.4,13.4
@pack modules/connectors.md --req CNX-100,CNX-101,CNX-103
@pack testing.md --req VER-110
@note wallet/notes/w1-06.md
@api wallet/backend/kit/connector
@api wallet/backend/tools/wallet-sim
