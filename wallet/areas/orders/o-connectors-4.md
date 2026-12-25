@w /home/user/wt/w1-06
# ORDER: simulator of outside systems and the conformance suite, with the rest of the module connectors (W0-08.1, W1-06.10, W1-06.11 and parts 5 and 6 of connectors-3). Side A
Worktree /home/user/wt/w1-06 (branch feat/w1-06), workspace folder wallet/backend. HALF-FINISHED: read the note first.
OWNS: wallet/backend/tools/wallet-sim (new), wallet/backend/tools/conformance (new), wallet/backend/kit/connector (new, the SDK), wallet/backend/modules/connectors, wallet/backend/fakes/connectors-fake, registers and samples of this module, migrations 0193 and 0194, wallet/docs/modules/connectors.md (status, "Decisions taken here"), status rows of the listed requirements elsewhere, wallet/notes/w1-06.md. wallet/proto/connector is read; a gap there is named in the note, not filled.
DO all, one commit each, the module first:
1. Rest of the module: `suite::run` against the real module with a bench for all operations, report cases with real signatures made in the bench; `code_unmapped` closes by itself when a translation arrives; trace ID on every attempt (`CNX-080`); the deadline of the caller on a stored call (`CNX-030`).
2. SDK (left column of contract §13.4): what every connector program does alike: envelope, answer classes, repeats and enquiries, manifest, time limits, masked record, reading a file in a process of its own. A new connector of a known type needs only its own folder (`QLT-054`), shown by one sample connector in the tests.
3. `wallet-sim`: frame with one simulated clock, seed and control interface (contract §9, `VER-031`, `VER-032`), scenarios that act only on matching requests, every connection and message recorded before it is read, also refused ones; the dishonest system of §9.2; the types `payment_network`, `core_banking` and `message_delivery` completely, every other type with its good answer and its refusals, driven by the tables of connector-types.md and not by copied code. It refuses everything marked `live` (`CNX-092`).
4. Conformance suite (contract §12): runs against any connector with its gate through traits, all cases of §12.2, §12.3 for the three types; a missing case fails as a failed one does; the report signed in the form `connector-report-v1` that the module checks; `CNX-103`: tries money through every operation registered without money, and messages whose amount, currency, destination or reference differ from the permit.
A test shows that the module takes the report of a good sample connector and refuses that of a sample connector with one planted fault, for at least eight different faults.
ATTACK in the tests: a connector that knows that it is tested and behaves well only then (other order, other times, other references); one that answers for another request; a repeat that pays twice; a late answer after an enquiry said no; an answer of 100 MB, without an end or with a false length; a file that names another file; a simulator address in `live`; a suite whose cases were left out.
@pack contracts/connectors.md --sec 6,8.1,9,9.1,9.2,9.3,9.4,12.1,12.2,12.3,12.4,13.3,13.4
@pack modules/connectors.md --req CNX-030,CNX-057,CNX-080,CNX-090,CNX-092,CNX-093,CNX-100,CNX-103
@pack testing.md --req VER-031,VER-032,VER-110
@pack quality.md --req QLT-054
@note wallet/notes/w1-06.md
@lines wallet/docs/contracts/connector-types.md 1,164
@lines wallet/docs/contracts/connector-types.md 387,417
