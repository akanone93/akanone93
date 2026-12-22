# W-0010 The audit log of the wallet system stays in the wallet system

**Status:** Accepted, 2026-12-22. Point 3 (joint view with the platform) is replaced by [W-0017](w-0017-neutral-platform.md); sealing is extended by [W-0018](w-0018-causes-witnesses-replay.md)

## Context

The platform has an audit log with a hash chain. The platform must hold no customer data. Actions of bank staff on customers refer to persons and accounts.

## Decision

1. The wallet system keeps its own audit log in the `core` database of each institution, with references to persons only by party ID. It uses the same form and the same method of linking entries as the platform.
2. Entries are written in the transaction of the action. Nobody can change or delete them; the chain is sealed and copied to a second place like the ledger blocks.
3. The portal shows both logs in one view for staff who may see both. The data is joined in the browser session, not copied.

## Consequences

- An audit question about a customer is answered from one database of one institution.
- The platform stays free of customer data.
- The staff identity in both logs is the same user ID, so that a person's work can be followed across both.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Writing into the platform's log | Would store customer references in the platform |
| Log files or an external collector only | Not in the same transaction; an action could exist without its record |
