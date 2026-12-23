# W-0005 Native or connected mode behind one interface

**Status:** Accepted, 2026-12-22

## Context

Some banks have a wallet system and will keep it. Others have none. The services on top must be the same in both cases.

## Decision

1. Each institution runs wallets in `native` mode (own ledger) or in `connected` mode (the bank's system through a connector). The same choice exists for savings and for lending.
2. Modules use one internal interface, `WalletProvider`. One test suite runs against both implementations.
3. In connected mode the movement engine treats each posting as a step in another system: unique key, enquiry, unknown outcome.
4. Bank accounts, cards, insurance and investments are always connected.
5. The mode is chosen when the institution is created. A later change is a migration.

## Consequences

- A bank can start with its own wallet system and move to the native ledger later, or the other way round.
- In connected mode speed and availability depend on the bank's system. Targets are measured without that time.
- Fees, commission and technical accounts are kept in the own ledger in both modes, so that income and settlement work the same.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Only an own ledger | Excludes banks with an existing wallet |
| Only connection | Excludes banks without one, and makes the product depend on the quality of other systems |
