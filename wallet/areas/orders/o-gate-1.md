@w /home/user/wt/w1-09
# ORDER: the gate of an external system, and the open findings of the guard (W1-09.6, GRD-062). Side W
Worktree /home/user/wt/w1-09, workspace folder wallet/guard (its own workspace). You work from guard.md and proofs.md alone (GRD-040): do not read the code of movement, ledger or connectors.
OWNS: wallet/guard/gate (new crate and program `wallet-gate`, member of the workspace), wallet/guard/guard (only part 1), wallet/guard/migrations of the guard, wallet/docs/modules/guard.md (status, "Decisions taken here"), wallet/notes/w1-09.md.
The program `guard` must stay below 8,000 lines without tests (GRD-044, now about 7,830): part 1 may not make it larger than that, so replace code, do not add.
DO all, one commit each:
1. GRD-062: names, phone and account numbers stand only as keyed hashes in the registers and records (mandates and destinations store their proofs in clear today); of a payout account the last four characters for display; what is needed to check a signature again is kept sealed with a key of the key service; clear values are wiped after the decision. Records written before are not migrated in place: nothing is in use yet, so the table is changed by a new migration.
2. The gate, registration as data (GRD-073, GRD-076): address, method, operations, places of amount, currency, destination, reference and status, with money or without, recorded in full or as hash; read strictly, signed by two staff; whatever is not registered is refused. No code for a single system.
3. Reading the finished message (GRD-071): JSON pointer, XML path, fixed field, column of a file. Missing, twice, hidden in another encoding, another number form, an amount with other decimals: refused. The bytes that were checked are the bytes that are sent.
4. Permit (GRD-070, 072, PRF-009): signature, release, target, digest, time, once only, number and amount for each minute, also with two instances and after a crash between the check and the sending (then the outcome is unknown and never sent again by itself).
5. Records (GRD-074), stop orders (GRD-075), texts with a sender name for cash (GRD-077). The credential is reached through a trait and never appears in an answer, log or error; outside connections stand behind a trait, the tests use a local simulator without encryption.
ATTACK in the tests: a permit for another amount, destination, system, cell or time; the same permit twice, at once and after a restart; duplicate keys in JSON, entities and comments in XML, a second message in one body, headers that change the address, a redirect; an operation with money that is registered as one without; the connector program lies about what was sent; a stop order that arrives during the sending.
@note wallet/notes/w1-09.md
@pack modules/guard.md --sec 4.6,4.7,4.8,6 --req GRD-040..044,GRD-062,GRD-070..078
@pack contracts/proofs.md --req PRF-009,PRF-010
@api wallet/proofs
