# W-0004 An own double-entry ledger on PostgreSQL

**Status:** Accepted, 2026-12-22

## Context

Institutions without a wallet system need one. The ledger must never lose or invent money, must explain every balance, and must be provable to an auditor. The targets are 10,000 journals per second on the reference installation and 2,000 credits per second to one account (`QLT-016`).

## Decision

1. The ledger is a module of the wallet system and uses the `core` database.
2. Double entry, whole minor units, append-only journals and lines. The database rights forbid changing or deleting them.
3. Balances are stored with a version and changed in the transaction of the journal, with row locks in ascending account order.
4. Accounts with very many credits are marked as busy: their credits are added up in short intervals, so that postings do not wait for one row.
5. Journals are sealed afterwards in signed, linked blocks.
6. A separate proof recalculates everything daily and continuously in part.

## Consequences

- Movement state, limits, events and journal change in one transaction. There is no moment at which they disagree.
- Speed is bounded by one primary database per institution. The measured target covers the largest expected institution; a larger one can run on stronger hardware.
- The proof and the seal are part of the ledger from the first version, not a later addition.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| TigerBeetle | Very fast, but a second system of record: the movement and the posting could no longer be one transaction; few banks have experience operating it |
| Open-source ledger services | Another service with its own interface, licence and life cycle; the needed parts (busy accounts, seal, day closing, chart per institution) would have to be added |
| Ledger in the bank core | Many cores close at night, have no holds, and answer too slowly for payments at a till |
