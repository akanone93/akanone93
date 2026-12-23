# W-0018 Every change has a cause, evidence leaves at once, recovery plays the genuine payments again

**Status:** Accepted, 2026-12-22

## Context

After a break-in three questions decide how long a bank stands still: what did the attacker touch, which records can still be believed, and how does work go on without losing real payments. Attackers delete logs and hide inside backups. A restore to an old state loses the payments since then, and customers have already received goods for them.

## Decision

1. Every transaction that changes data writes a **cause**: which program, instance and build, for which request, for which person, with which proof. The database refuses a change without one.
2. The database's change stream leaves the cell and is compared with the causes in the watch. A change without a fitting cause is the trace of an intruder, even if the intruder has the rights of the database.
3. Every part tells what it does while it does it, in a numbered, linked chain of records. The chain is kept by somebody else and can only grow. Silence and gaps are alarms.
4. Once a minute the last hash of every chain is joined, signed and countersigned by a second place under other administration.
5. The proofs of every movement are kept in the archive outside the cell.
6. Recovery builds a new cell from approved sources, goes back to the last point that all roots confirm, and then **plays the movements again from their proofs**. A movement with a valid proof is applied again. A movement without one is left out. What cannot be decided goes to staff.
7. The engine is deterministic, so that the same proofs give the same ledger ([architecture](../architecture.md) §10).

## Consequences

- An intruder can add traces, not remove them.
- The list of what was touched is a query, not an investigation: the watch writes the damage report within minutes ([recovery](../recovery.md) §3).
- Genuine payments survive a restore to an earlier point, also those made during the break-in.
- About 700 bytes more are stored for each change, and the watch needs about a third of the storage of the ledger.
- Fields that must be known for replay are recorded as inputs: times, IDs, versions of rules, answers of external systems.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Central collection of logs only | Logs tell what a program says, not what was done; a taken program says nothing |
| Restore to a point in time only | Loses genuine payments or keeps false ones |
| A public blockchain for the roots | Not needed for two known parties; depends on a foreign network |
| Correcting false movements by hand | Works for ten movements, not for ten thousand |
