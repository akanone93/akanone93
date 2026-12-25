@w /home/user/wt/w0-06
# ORDER: frame of every program, part 2: start, configuration, health, stop, connections, giving up abilities, `worker` (W0-06.1, .2 the open side, .7, .8). Side A
Worktree /home/user/wt/w0-06, branch work/w0-06, workspace folder wallet/backend. HALF-FINISHED: read the notes first; call table, declarations, passes, records and telemetry exist in the kit.
OWNS: wallet/backend/kit/program (new), wallet/backend/kit/sandbox (new), wallet/backend/parts/{sample,worker,staff} (new), wallet/registers/parts* (new, if the list of crates and rights of each part needs a file), wallet/docs/architecture.md (status), status rows of the listed requirements elsewhere, wallet/notes/w0-06.md. parts/api, the modules, wallet/guard and wallet/watch are read only.
DO all, one commit each:
1. `kit/program`: configuration of the installation read once from a file and the environment, strictly validated, unknown or invalid refused with a clear message without the value of a secret (`ARC-042`); start in one order: configuration, abilities, keys, database, check of queries and migrations, then serve; `livez` and `readyz` only on the machine itself, per dependency (`ARC-043`); a stop refuses new work, ends or hands back what runs within `server.shutdownGrace`; a kill at any moment loses nothing (`ARC-041`).
2. Connections between parts (`ARC-084`, `SCR-041`): TLS 1.3 with certificates on both sides, life of at most 1 h, exchange while running without a pause, the name of the caller from its certificate checked against the generated call table for every operation; the source of certificates behind a trait, a test authority in the tests. ConnectRPC over it with `Door` of the contract kit, so that a module is served without code of its own for transport.
3. `kit/sandbox` (`ARC-002`, `ARC-080`, `ARC-081`): before the first request: no new rights, no capabilities, list of system calls, landlock for files and for connections; a kernel that lacks one of them ends the start, with no switch to go on without it. Tests ask from inside a real child process for each forbidden thing.
4. The first real program: `staff` with one module (configuration) end to end: start, certificate, call by another part, refusal of a part that the table does not name, record, trace, stop. Dependency graph compared with the list of the part (`ARC-001`).
5. `worker` (`ARC-089`, `SCR-060`): one process for one file, without network and database, limits of time, memory and size; formats as far as an approved library exists, everything else refused; quarantine and release as states behind a trait.
ATTACK in the tests: a certificate that ended a second ago, of another cell, of a part with another name, or with a chain of another authority; a caller that names itself differently in the request; TLS 1.2; a part that keeps its connection after its certificate was withdrawn; a process that starts a program, opens a file outside its folder, connects elsewhere, loads code or gains a right; a stop during a transaction; a configuration with a doubled key, a secret in the error or a path upwards; a file that grows to 10 GB when unpacked, never ends, or crashes its reader; two files that see each other.
Libraries only from wallet/supply-chain/approved.toml, as it names their features.
@pack architecture.md --sec 4,4.1,5 --req ARC-001,ARC-002,ARC-004,ARC-041,ARC-042,ARC-043,ARC-080,ARC-081,ARC-084,ARC-089
@pack security.md --req SCR-041,SCR-060
@note wallet/notes/w0-06.md
@note wallet/notes/w0-07.md
@api wallet/backend/kit/request
@api wallet/backend/kit/contract
@lines wallet/supply-chain/approved.toml 1,95
