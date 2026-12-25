@w /home/user/wt/w1-06
# ORDER: connectors, part 3: registration for `live`, reports, lists, targets, calendar (W1-06.9, module side of W1-06.10 and .11). Side A
Worktree /home/user/wt/w1-06 (branch feat/w1-06), workspace folder wallet/backend. HALF-FINISHED: read the note first.
OWNS: wallet/proto/wallet/v1/connectors*.proto, wallet/backend/modules/connectors, wallet/backend/fakes/connectors-fake, registers and samples of this module, migrations 0190 to 0194, wallet/docs/modules/connectors.md (status, "Decisions taken here"), wallet/notes/w1-06.md. `wallet/backend/modules/configuration` is read only.
DO all, one commit each:
1. Calendar: business days, weekend and holidays come from the calendar of the country and the institution (configuration, `CFG-100`; `calendar::next_business_day`) through a port; no weekday is written in code. A date without a calendar stops the file times that need it, with an item, and is never guessed. Tests with a weekend on Friday and Saturday and with a holiday that moves.
2. Targets (`CNX-070..077`): a delivery names its target (field in `connector.StoreCall`), the caller must own it; own queue, breaker and slots for each target, so that a slow one stops no other; approval, test delivery, end. A changed line of a file comes with its earlier value.
3. Reports and lists: `StartConformance`, `GetReport`, `ListReports`, `ImportReport`, `ListConnectors`, `ListCalls`; `AddFile` as the samples say. The run itself stands behind a port (the suite is a program of its own, next order); the module checks the signed report itself.
4. Registration for `live` (`CNX-092`, `CNX-100`, `CNX-101`, `CNX-104`, `VER-110`): every check of §15.2; signatures and digest checked by the module itself; a report for exactly these types, version, build and behaviour settings that is not too old; never a simulator in `live`; events `connector.activated` and `connector.retired`.
5. `suite::run` against the real module with a bench, for all operations.
6. The small points of the note: `code_unmapped` closes by itself when a translation arrives, trace ID on every attempt, deadline of the caller on a stored call.
ATTACK in the tests: a report for another build, with another setting, too old, signed by an unknown key or with one failed case; a simulator that calls itself a program in `live`; a target of another module, or one changed after its approval; a taken program that sends money through an operation registered without money; a calendar that calls every day a business day; a slow target that keeps the slots of the others.
@pack modules/connectors.md --sec 2.1,2.7,3.1,3.8,4.4,4.6,9,15 --req CNX-006,CNX-070..077,CNX-092,CNX-100,CNX-101,CNX-104 --ops connector.StoreCall,connector.StartConformance,connector.GetReport,connector.ListReports,connector.ImportReport,connector.ListConnectors,connector.ListCalls,connector.AddFile,connector.PutTarget,connector.TestTarget,connector.RemoveTarget,connector.GetTarget,connector.Deliver
@pack contracts/connectors.md --sec 7,12.1,12.4,12.5
@pack modules/configuration.md --req CFG-100,CFG-101
@note wallet/notes/w1-06.md
@lines wallet/backend/modules/configuration/src/calendar.rs 1,80
