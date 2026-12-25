@w /home/user/wt/w0-09
# ORDER: crash test: step boundaries, stop and loss at every one of them (W0-09.2), with the flow of a payment as first case. Side T
Worktree /home/user/wt/w0-09, branch work/w0-09, workspace folder wallet/backend.
OWNS: wallet/backend/tools/crash (new), wallet/backend/kit/flow (only the register of boundaries, additive), wallet/docs/testing.md (status, "Decisions taken here"), wallet/notes/w0-09.md (new, from TEMPLATE.md). The modules `movement`, `ledger`, `wallets` belong to another session: read and run them, do not change them. A fault that is found there goes into the note with a test that shows it, and in the report.
DO all, one commit each:
1. Step boundaries (`VER-050`): one function of the kit registers a boundary; a step that writes or sends without one fails the build (a check over the sources, with a list of the flows that still lack them, that may only get shorter).
2. Crash test (`VER-051`, `VER-052`): stops the process for real (a child process with SIGKILL, not a dropped future) at every registered boundary of a flow, starts it again, and compares: an outcome that is possible without a stop, every invariant of §5.3, every outside effect once. A boundary without a run fails.
3. Second stop during recovery, and loss of database, guard, connector and key service in place of the stop (`VER-053`); the guard, the PIN service and the connector are played by small doubles with a memory of what they did.
4. The flow of a payment from the request to the end (`movement` with the real `ledger` and `wallets`): all boundaries it has; where the code registers none yet, the harness takes every statement that commits and every call to another part as one.
5. Planted faults: at least six variants of the sample flow with one fault each (effect before the record, record without the effect, repeat with a new number, forgotten release of held money, wrong order after recovery, lost answer taken as a refusal) that the test must find; one that is not found is a fault of the test.
A normal run takes less than a minute and stops at a spread of boundaries; the full run is a second target. Libraries only from wallet/supply-chain/approved.toml.
@pack testing.md --sec 4.2,5.2,5.3,6.1 --req VER-050..053
@pack modules/movement.md --sec 3,3.1,4
@api wallet/backend/kit/flow
@api wallet/backend/modules/movement
@lines wallet/backend/modules/movement/tests/server/kill.rs 1,140
