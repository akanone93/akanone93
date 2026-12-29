@w /home/user/wt/w6-02
# ORDER: cross-1: rows that lie between the modules. Side A
Branch work/cross-1. No survey. 120 calls; use them. Commit each row on its own. Compile one crate at a time. A row becomes `WIP` only when a test that names it proves the whole row; if one row does not fit into 12 calls, commit what works, write one line and take the next.
OWNS: modules operations, configuration (small), reach (none), wallet/watch (reading and pages only, never a rule that stops), parts/api, tools/reqcheck, wallet/registers, wallet/portal pages of operations and safety console, tests named below, status columns, wallet/notes/cross-1.md. NOT kit/*, parts/{identity,people,service,connector,connector-sample,engine,staff,staffing,risk}, modules identity, messages, connectors, movement, ledger, wallets, pricing-limits (tests may be added in pricing-limits). Who may call, with which approval, stays as the documents say.
DO, in this order (the most valuable first):
1. QLT-053: one test adds a new fee, limit, tax, country, biller type and card brand (whatever of these a signed release carries today) through configuration alone and shows its effect in `pricing-limits` or the module that reads it; a movement type if its table is configuration, else name the one thing that is code.
2. SCR-133 and SCR-130: record of an incident in `operations` (or the watch, as security.md §8 says who holds it): class, leader, times, every receiver with its deadline, alert at half of each period until the notice is recorded, evidence noted before a change.
3. SCR-071 and SCR-070: what `parts/api` and the portal server do today; a request of a browser with a cookie alone or a foreign origin is refused with `WLT-0005`; the content policy, trusted types, no framing, HTTPS only, fonts and scripts from the own origin, for each portal built today.
4. ARC-097: the declaration of an operation names its steps; reqcheck fails when it names two movements that only make sense together.
5. ARC-080: reqcheck and the registers of the parts: a part of the edge with a database, a queue of personal data or a key that the table does not name fails; ARC-096: the crates used in both forms are listed, compiled for `wasm32-unknown-unknown` and their tests run in both forms, if the target is installed (else name it).
6. BRC-010 and BRC-011: the amounts of breach-analysis.md computed for an institution from its own limits and caps, on the page of the safety console beside the present traffic; the balance of the settlement account above supply plus reserve is reported each day.
7. SCR-162: the residency table as data; a part asks it before it writes, copies or sends; no row = refused and a signal (one shared check, used first where data leaves: files of reporting).
8. SCR-123: `attack.json` names for each technique of the list the signal or property and its test; reqcheck fails for a missing one.
@pack security.md --req SCR-070,SCR-071,SCR-123,SCR-130,SCR-133,SCR-162
@pack quality.md --req QLT-053
@pack breach-analysis.md --req BRC-010,BRC-011
@pack architecture.md --req ARC-080,ARC-096,ARC-097
@api wallet/backend/modules/operations
